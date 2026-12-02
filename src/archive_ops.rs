use eframe::egui;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

pub enum ArchiveOp {
    Pack {
        items: Vec<PathBuf>,
        zip_path: PathBuf,
    },
    Unpack {
        zip_path: PathBuf,
        dst_dir: PathBuf,
    },
}

pub enum ArchiveMsg {
    Progress {
        done: usize,
        total: usize,
        current: String,
    },
    Done {
        is_pack: bool,
        count: usize,
        errors: Vec<String>,
        cancelled: bool,
    },
}

pub struct ArchiveJob {
    pub rx: mpsc::Receiver<ArchiveMsg>,
    pub cancel: Arc<AtomicBool>,
    pub done: usize,
    pub total: usize,
    pub current: String,
}

fn add_path_to_zip(
    writer: &mut zip::ZipWriter<File>,
    root_name: &str,
    src_path: &Path,
    options: zip::write::SimpleFileOptions,
    cancel: &AtomicBool,
    done_count: &mut usize,
    on_progress: &mut dyn FnMut(usize, &str),
) -> Result<bool, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(true);
    }
    let zip_entry_name = root_name.replace('\\', "/");
    if src_path.is_dir() {
        let dir_name = if zip_entry_name.ends_with('/') {
            zip_entry_name.clone()
        } else {
            format!("{}/", zip_entry_name)
        };
        writer
            .add_directory(dir_name.as_str(), options)
            .map_err(|e| format!("{}: {}", src_path.display(), e))?;
        let entries = fs::read_dir(src_path).map_err(|e| format!("{}: {}", src_path.display(), e))?;
        for entry in entries.flatten() {
            let child = entry.path();
            let child_name = format!(
                "{}/{}",
                zip_entry_name.trim_end_matches('/'),
                entry.file_name().to_string_lossy()
            );
            if add_path_to_zip(
                writer,
                &child_name,
                &child,
                options,
                cancel,
                done_count,
                on_progress,
            )? {
                return Ok(true);
            }
        }
    } else {
        writer
            .start_file(zip_entry_name.as_str(), options)
            .map_err(|e| format!("{}: {}", src_path.display(), e))?;
        let mut infile =
            File::open(src_path).map_err(|e| format!("{}: {}", src_path.display(), e))?;
        io::copy(&mut infile, writer).map_err(|e| format!("{}: {}", src_path.display(), e))?;
        *done_count += 1;
        on_progress(*done_count, &zip_entry_name);
    }
    Ok(false)
}

pub fn pack_to_zip_sync(
    items: &[PathBuf],
    zip_path: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(usize, usize, &str),
) -> (usize, Vec<String>, bool) {
    if let Some(parent) = zip_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = match File::create(zip_path) {
        Ok(f) => f,
        Err(e) => return (0, vec![format!("{}: {}", zip_path.display(), e)], false),
    };
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let total = items.len();
    let mut done_files = 0usize;
    let mut errors = Vec::new();
    let mut cancelled = false;

    for (idx, item) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let name = item
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        on_progress(idx, total, &name);

        let mut progress_inner = |_count: usize, cur_name: &str| {
            on_progress(idx, total, cur_name);
        };
        match add_path_to_zip(
            &mut writer,
            &name,
            item,
            options,
            cancel,
            &mut done_files,
            &mut progress_inner,
        ) {
            Ok(true) => {
                cancelled = true;
                break;
            }
            Ok(false) => {}
            Err(e) => errors.push(e),
        }
    }

    if let Err(e) = writer.finish() {
        errors.push(format!("{}: {}", zip_path.display(), e));
    }
    if cancelled {
        let _ = fs::remove_file(zip_path);
    }
    (done_files, errors, cancelled)
}

pub fn unpack_zip_sync(
    zip_path: &Path,
    dst_dir: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(usize, usize, &str),
) -> (usize, Vec<String>, bool) {
    let file = match File::open(zip_path) {
        Ok(f) => f,
        Err(e) => return (0, vec![format!("{}: {}", zip_path.display(), e)], false),
    };
    let mut archive = match zip::ZipArchive::new(file) {
        Ok(a) => a,
        Err(e) => return (0, vec![format!("{}: {}", zip_path.display(), e)], false),
    };
    if let Err(e) = fs::create_dir_all(dst_dir) {
        return (0, vec![format!("{}: {}", dst_dir.display(), e)], false);
    }

    let total = archive.len();
    let mut extracted = 0usize;
    let mut errors = Vec::new();
    let mut cancelled = false;

    for i in 0..total {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(e) => {
                errors.push(format!("ZIP entry #{}: {}", i, e));
                continue;
            }
        };
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let out_path = dst_dir.join(&rel_path);
        let name = rel_path.display().to_string();
        on_progress(i + 1, total, &name);

        if entry.is_dir() {
            if let Err(e) = fs::create_dir_all(&out_path) {
                errors.push(format!("{}: {}", out_path.display(), e));
            }
        } else {
            if let Some(p) = out_path.parent() {
                let _ = fs::create_dir_all(p);
            }
            match File::create(&out_path) {
                Ok(mut outfile) => {
                    if let Err(e) = io::copy(&mut entry, &mut outfile) {
                        errors.push(format!("{}: {}", out_path.display(), e));
                    } else {
                        extracted += 1;
                    }
                }
                Err(e) => errors.push(format!("{}: {}", out_path.display(), e)),
            }
        }
    }

    (extracted, errors, cancelled)
}

pub fn list_zip_entries(zip_path: &Path, max_items: usize) -> Result<(usize, Vec<String>), String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {}", zip_path.display(), e))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("{}: {}", zip_path.display(), e))?;
    let total = archive.len();
    let mut list = Vec::new();
    for i in 0..total.min(max_items) {
        if let Ok(entry) = archive.by_index(i) {
            list.push(entry.name().to_string());
        }
    }
    Ok((total, list))
}

pub fn start_archive_job(op: ArchiveOp, ctx: egui::Context) -> ArchiveJob {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    let initial_total = match &op {
        ArchiveOp::Pack { items, .. } => items.len(),
        ArchiveOp::Unpack { .. } => 0,
    };

    std::thread::spawn(move || {
        match op {
            ArchiveOp::Pack { items, zip_path } => {
                let (count, errors, cancelled) =
                    pack_to_zip_sync(&items, &zip_path, &cancel_worker, |done, total, cur| {
                        let _ = tx.send(ArchiveMsg::Progress {
                            done,
                            total,
                            current: cur.to_string(),
                        });
                        ctx.request_repaint();
                    });
                let _ = tx.send(ArchiveMsg::Done {
                    is_pack: true,
                    count,
                    errors,
                    cancelled,
                });
            }
            ArchiveOp::Unpack { zip_path, dst_dir } => {
                let (count, errors, cancelled) =
                    unpack_zip_sync(&zip_path, &dst_dir, &cancel_worker, |done, total, cur| {
                        let _ = tx.send(ArchiveMsg::Progress {
                            done,
                            total,
                            current: cur.to_string(),
                        });
                        ctx.request_repaint();
                    });
                let _ = tx.send(ArchiveMsg::Done {
                    is_pack: false,
                    count,
                    errors,
                    cancelled,
                });
            }
        }
        ctx.request_repaint();
    });

    ArchiveJob {
        rx,
        cancel,
        done: 0,
        total: initial_total,
        current: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pack_list_and_unpack_zip() {
        let dir = std::env::temp_dir().join(format!("restem_zip_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let src = dir.join("src");
        let sub = src.join("sub");
        let dst = dir.join("out");
        fs::create_dir_all(&sub).unwrap();
        let f1 = src.join("a.txt");
        let f2 = sub.join("b.txt");
        fs::write(&f1, b"hello zip").unwrap();
        fs::write(&f2, b"nested content").unwrap();

        let zip_path = dir.join("archive.zip");
        let cancel = AtomicBool::new(false);
        let (cnt, errs, cancelled) =
            pack_to_zip_sync(&[f1, sub], &zip_path, &cancel, |_, _, _| {});
        assert!(!cancelled);
        assert!(errs.is_empty());
        assert_eq!(cnt, 2);

        let (total, names) = list_zip_entries(&zip_path, 20).unwrap();
        assert!(total >= 2);
        assert!(names.iter().any(|n| n.contains("a.txt")));
        assert!(names.iter().any(|n| n.contains("sub/b.txt")));

        let (ext_cnt, ext_errs, ext_canc) =
            unpack_zip_sync(&zip_path, &dst, &cancel, |_, _, _| {});
        assert!(!ext_canc);
        assert!(ext_errs.is_empty());
        assert_eq!(ext_cnt, 2);
        assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"hello zip");
        assert_eq!(fs::read(dst.join("sub").join("b.txt")).unwrap(), b"nested content");

        let _ = fs::remove_dir_all(&dir);
    }
}
