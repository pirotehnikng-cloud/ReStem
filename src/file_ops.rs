use crate::rename_engine::{FsEntry, PreviewRow};
use eframe::egui;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferMode {
    Copy,
    Move,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    AutoSuffix,
    Skip,
    Overwrite,
}

#[derive(Clone, Debug)]
pub struct TransferItem {
    pub src: PathBuf,
    pub dst: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

pub enum TransferMsg {
    Progress {
        done_items: usize,
        total_items: usize,
        done_bytes: u64,
        total_bytes: u64,
        current_name: String,
    },
    Done {
        mode: TransferMode,
        succeeded: usize,
        skipped: usize,
        errors: Vec<String>,
        cancelled: bool,
    },
}

pub struct TransferJob {
    pub mode: TransferMode,
    pub rx: mpsc::Receiver<TransferMsg>,
    pub cancel: Arc<AtomicBool>,
    pub done_items: usize,
    pub total_items: usize,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub current_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareStatus {
    Unique,
    Newer,
    Older,
    DiffSize,
    Same,
}

pub fn list_available_drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        for ch in b'A'..=b'Z' {
            let p = PathBuf::from(format!("{}:\\", ch as char));
            if p.exists() {
                drives.push(p);
            }
        }
        drives
    }
    #[cfg(not(windows))]
    {
        let mut roots = vec![PathBuf::from("/")];
        if let Ok(home) = std::env::var("HOME") {
            let hp = PathBuf::from(home);
            if hp.is_dir() {
                roots.push(hp);
            }
        }
        roots
    }
}

pub fn disk_space_info(path: &Path) -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lpDirectoryName: *const u16,
                lpFreeBytesAvailableToCaller: *mut u64,
                lpTotalNumberOfBytes: *mut u64,
                lpTotalNumberOfFreeBytes: *mut u64,
            ) -> i32;
        }
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);
        let mut avail: u64 = 0;
        let mut total: u64 = 0;
        let mut free: u64 = 0;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
        if ok != 0 && total > 0 {
            return Some((avail, total));
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

pub fn build_sync_items(
    src_entries: &[FsEntry],
    src_marks: &HashMap<PathBuf, CompareStatus>,
    dst_dir: &Path,
) -> Vec<TransferItem> {
    let mut items = Vec::new();
    for e in src_entries {
        if e.is_dir {
            continue;
        }
        if matches!(
            src_marks.get(&e.path),
            Some(CompareStatus::Unique) | Some(CompareStatus::Newer)
        ) {
            items.push(TransferItem {
                src: e.path.clone(),
                dst: dst_dir.join(&e.name),
                is_dir: false,
                size: e.size,
            });
        }
    }
    items
}

fn append_suffix_to_path(dst: &Path, is_dir: bool, n: usize) -> PathBuf {
    let parent = dst.parent().unwrap_or_else(|| Path::new(""));
    let name = dst
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let new_name = if is_dir {
        format!("{}_{}", name, n)
    } else if let Some(dot) = name.rfind('.') {
        if dot > 0 {
            format!("{}_{}{}", &name[..dot], n, &name[dot..])
        } else {
            format!("{}_{}", name, n)
        }
    } else {
        format!("{}_{}", name, n)
    };
    parent.join(new_name)
}

pub fn resolve_dst_with_policy(
    dst: &Path,
    is_dir: bool,
    policy: ConflictPolicy,
) -> Option<PathBuf> {
    if !dst.exists() {
        return Some(dst.to_path_buf());
    }
    match policy {
        ConflictPolicy::Skip => None,
        ConflictPolicy::Overwrite => Some(dst.to_path_buf()),
        ConflictPolicy::AutoSuffix => {
            let mut n = 1usize;
            loop {
                let cand = append_suffix_to_path(dst, is_dir, n);
                if !cand.exists() {
                    return Some(cand);
                }
                n += 1;
            }
        }
    }
}

pub fn build_transfer_items(
    rows: &[PreviewRow],
    dst_dir: &Path,
    apply_rename_rules: bool,
    organize_enabled: bool,
) -> Vec<TransferItem> {
    let mut items = Vec::new();
    for row in rows {
        if !row.included {
            continue;
        }
        let dst = if apply_rename_rules {
            let base = if organize_enabled
                && !row.is_dir
                && row.target_rel_dir != "."
                && row.target_rel_dir != row.rel_parent
            {
                dst_dir.join(&row.target_rel_dir)
            } else {
                dst_dir.to_path_buf()
            };
            base.join(&row.new_name)
        } else {
            dst_dir.join(&row.old_name)
        };
        items.push(TransferItem {
            src: row.old_path.clone(),
            dst,
            is_dir: row.is_dir,
            size: row.size,
        });
    }
    items
}

fn copy_file_streaming(
    src: &Path,
    dst: &Path,
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<bool, String> {
    if let Some(par) = dst.parent() {
        fs::create_dir_all(par).map_err(|e| format!("{}: {}", par.display(), e))?;
    }
    let mut infile = fs::File::open(src).map_err(|e| format!("{}: {}", src.display(), e))?;
    let mut outfile = fs::File::create(dst).map_err(|e| format!("{}: {}", dst.display(), e))?;
    let mut buf = vec![0u8; 256 * 1024];

    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(outfile);
            let _ = fs::remove_file(dst);
            return Ok(true);
        }
        let n = infile
            .read(&mut buf)
            .map_err(|e| format!("{}: {}", src.display(), e))?;
        if n == 0 {
            break;
        }
        outfile
            .write_all(&buf[..n])
            .map_err(|e| format!("{}: {}", dst.display(), e))?;
        on_bytes(n as u64);
    }
    Ok(false)
}

fn copy_dir_recursive(
    src: &Path,
    dst: &Path,
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<bool, String> {
    fs::create_dir_all(dst).map_err(|e| format!("{}: {}", dst.display(), e))?;
    let entries = fs::read_dir(src).map_err(|e| format!("{}: {}", src.display(), e))?;
    for entry in entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(true);
        }
        let child_src = entry.path();
        let child_dst = dst.join(entry.file_name());
        if child_src.is_dir() {
            if copy_dir_recursive(&child_src, &child_dst, cancel, on_bytes)? {
                return Ok(true);
            }
        } else if copy_file_streaming(&child_src, &child_dst, cancel, on_bytes)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Debug, Default)]
pub struct TransferResult {
    pub succeeded: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

pub fn execute_transfer_sync(
    items: &[TransferItem],
    mode: TransferMode,
    policy: ConflictPolicy,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(usize, usize, u64, u64, &str),
) -> TransferResult {
    let total_items = items.len();
    let total_bytes: u64 = items.iter().map(|i| i.size).sum();
    let mut done_bytes: u64 = 0;
    let mut res = TransferResult::default();

    for (idx, item) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            res.cancelled = true;
            break;
        }
        let name = item
            .src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        on_progress(idx, total_items, done_bytes, total_bytes, &name);

        if item.is_dir && item.dst.starts_with(&item.src) {
            res.errors.push(format!(
                "Cannot copy/move directory into itself: {}",
                item.src.display()
            ));
            continue;
        }

        if item.src == item.dst && (mode == TransferMode::Move || policy == ConflictPolicy::Overwrite)
        {
            res.skipped += 1;
            continue;
        }

        let Some(final_dst) = resolve_dst_with_policy(&item.dst, item.is_dir, policy) else {
            res.skipped += 1;
            done_bytes = done_bytes.saturating_add(item.size);
            continue;
        };

        if final_dst == item.src {
            res.skipped += 1;
            continue;
        }

        match mode {
            TransferMode::Copy => {
                let mut progress_bytes = |chunk: u64| {
                    done_bytes = done_bytes.saturating_add(chunk);
                };
                let copy_res = if item.is_dir {
                    copy_dir_recursive(&item.src, &final_dst, cancel, &mut progress_bytes)
                } else {
                    copy_file_streaming(&item.src, &final_dst, cancel, &mut progress_bytes)
                };
                match copy_res {
                    Ok(true) => {
                        res.cancelled = true;
                        break;
                    }
                    Ok(false) => res.succeeded += 1,
                    Err(e) => res.errors.push(e),
                }
            }
            TransferMode::Move => {
                if let Some(par) = final_dst.parent() {
                    if let Err(e) = fs::create_dir_all(par) {
                        res.errors.push(format!("{}: {}", par.display(), e));
                        continue;
                    }
                }
                if policy == ConflictPolicy::Overwrite && final_dst.exists() {
                    let rm_res = if final_dst.is_dir() {
                        fs::remove_dir_all(&final_dst)
                    } else {
                        fs::remove_file(&final_dst)
                    };
                    if let Err(e) = rm_res {
                        res.errors.push(format!("{}: {}", final_dst.display(), e));
                        continue;
                    }
                }

                if fs::rename(&item.src, &final_dst).is_ok() {
                    done_bytes = done_bytes.saturating_add(item.size);
                    res.succeeded += 1;
                } else {
                    let mut progress_bytes = |chunk: u64| {
                        done_bytes = done_bytes.saturating_add(chunk);
                    };
                    let copy_res = if item.is_dir {
                        copy_dir_recursive(&item.src, &final_dst, cancel, &mut progress_bytes)
                    } else {
                        copy_file_streaming(&item.src, &final_dst, cancel, &mut progress_bytes)
                    };
                    match copy_res {
                        Ok(true) => {
                            res.cancelled = true;
                            break;
                        }
                        Ok(false) => {
                            let rm_src = if item.is_dir {
                                fs::remove_dir_all(&item.src)
                            } else {
                                fs::remove_file(&item.src)
                            };
                            if let Err(e) = rm_src {
                                res.errors.push(format!("{}: {}", item.src.display(), e));
                            } else {
                                res.succeeded += 1;
                            }
                        }
                        Err(e) => res.errors.push(e),
                    }
                }
            }
        }
        on_progress(idx + 1, total_items, done_bytes, total_bytes, &name);
    }

    res
}

pub fn start_transfer_job(
    items: Vec<TransferItem>,
    mode: TransferMode,
    policy: ConflictPolicy,
    ctx: egui::Context,
) -> TransferJob {
    let total_items = items.len();
    let total_bytes: u64 = items.iter().map(|i| i.size).sum();
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    std::thread::spawn(move || {
        let mut last_sent = 0usize;
        let res = execute_transfer_sync(&items, mode, policy, &cancel_worker, |done_i, tot_i, done_b, tot_b, name| {
            if done_i != last_sent || done_i == tot_i {
                last_sent = done_i;
                let _ = tx.send(TransferMsg::Progress {
                    done_items: done_i,
                    total_items: tot_i,
                    done_bytes: done_b,
                    total_bytes: tot_b,
                    current_name: name.to_string(),
                });
                ctx.request_repaint();
            }
        });
        let _ = tx.send(TransferMsg::Done {
            mode,
            succeeded: res.succeeded,
            skipped: res.skipped,
            errors: res.errors,
            cancelled: res.cancelled,
        });
        ctx.request_repaint();
    });

    TransferJob {
        mode,
        rx,
        cancel,
        done_items: 0,
        total_items,
        done_bytes: 0,
        total_bytes,
        current_name: String::new(),
    }
}

pub fn compute_pane_comparison(
    left: &[FsEntry],
    right: &[FsEntry],
) -> (HashMap<PathBuf, CompareStatus>, HashMap<PathBuf, CompareStatus>) {
    let mut right_map: HashMap<String, (u64, u64)> = HashMap::new();
    for e in right {
        if !e.is_dir {
            right_map.insert(e.name.to_lowercase(), (e.size, e.modified_ts));
        }
    }

    let mut left_map: HashMap<String, (u64, u64)> = HashMap::new();
    for e in left {
        if !e.is_dir {
            left_map.insert(e.name.to_lowercase(), (e.size, e.modified_ts));
        }
    }

    let classify = |mine: &FsEntry, other: Option<&(u64, u64)>| -> CompareStatus {
        let Some(&(o_size, o_ts)) = other else {
            return CompareStatus::Unique;
        };
        if mine.size == o_size && mine.modified_ts.abs_diff(o_ts) <= 2 {
            CompareStatus::Same
        } else if mine.modified_ts > o_ts.saturating_add(2) {
            CompareStatus::Newer
        } else if o_ts > mine.modified_ts.saturating_add(2) {
            CompareStatus::Older
        } else {
            CompareStatus::DiffSize
        }
    };

    let mut left_marks = HashMap::new();
    for e in left {
        if !e.is_dir {
            left_marks.insert(
                e.path.clone(),
                classify(e, right_map.get(&e.name.to_lowercase())),
            );
        }
    }

    let mut right_marks = HashMap::new();
    for e in right {
        if !e.is_dir {
            right_marks.insert(
                e.path.clone(),
                classify(e, left_map.get(&e.name.to_lowercase())),
            );
        }
    }

    (left_marks, right_marks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rename_engine::RowIssue;

    fn dummy_entry(path: PathBuf, name: &str, size: u64, ts: u64) -> FsEntry {
        FsEntry {
            path,
            parent_dir: PathBuf::from("."),
            parent_name: ".".to_string(),
            rel_parent: ".".to_string(),
            name: name.to_string(),
            ext_lower: "txt".to_string(),
            is_dir: false,
            is_image: false,
            is_video: false,
            is_audio: false,
            is_hidden: false,
            depth: 0,
            size,
            modified_ts: ts,
            photo_meta: None,
            video_info: None,
            audio_info: None,
            doc_meta: None,
        }
    }

    #[test]
    fn test_conflict_policy_and_build_items() {
        let dir = std::env::temp_dir().join(format!("restem_fops_pol_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let existing = dir.join("photo.jpg");
        fs::write(&existing, b"123").unwrap();

        assert_eq!(
            resolve_dst_with_policy(&existing, false, ConflictPolicy::Skip),
            None
        );
        assert_eq!(
            resolve_dst_with_policy(&existing, false, ConflictPolicy::Overwrite),
            Some(existing.clone())
        );
        assert_eq!(
            resolve_dst_with_policy(&existing, false, ConflictPolicy::AutoSuffix),
            Some(dir.join("photo_1.jpg"))
        );

        let row = PreviewRow {
            old_path: existing.clone(),
            parent_dir: dir.clone(),
            rel_parent: ".".to_string(),
            is_dir: false,
            is_video: false,
            is_audio: false,
            is_sidecar: false,
            depth: 0,
            size: 3,
            modified_ts: 0,
            old_name: "photo.jpg".to_string(),
            new_name: "2026_photo.jpg".to_string(),
            target_rel_dir: "2026/12".to_string(),
            target_path: dir.join("2026_photo.jpg"),
            included: true,
            changed: true,
            issue: RowIssue::None,
            has_manual_override: false,
        };

        let dst_root = dir.join("Dest");
        let plain = build_transfer_items(&[row.clone()], &dst_root, false, false);
        assert_eq!(plain[0].dst, dst_root.join("photo.jpg"));

        let renamed = build_transfer_items(&[row], &dst_root, true, true);
        assert_eq!(renamed[0].dst, dst_root.join("2026/12").join("2026_photo.jpg"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_copy_move_and_self_guard() {
        let dir = std::env::temp_dir().join(format!("restem_fops_xfer_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let src_dir = dir.join("src");
        let dst_dir = dir.join("dst");
        fs::create_dir_all(src_dir.join("nested")).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let f1 = src_dir.join("a.txt");
        let nested = src_dir.join("nested");
        let f2 = nested.join("b.txt");
        fs::write(&f1, b"HELLO").unwrap();
        fs::write(&f2, b"WORLD").unwrap();

        let cancel = AtomicBool::new(false);
        let items = vec![
            TransferItem {
                src: f1.clone(),
                dst: dst_dir.join("a_new.txt"),
                is_dir: false,
                size: 5,
            },
            TransferItem {
                src: nested.clone(),
                dst: dst_dir.join("nested"),
                is_dir: true,
                size: 0,
            },
        ];

        let r_copy = execute_transfer_sync(
            &items,
            TransferMode::Copy,
            ConflictPolicy::AutoSuffix,
            &cancel,
            |_, _, _, _, _| {},
        );
        assert_eq!(r_copy.succeeded, 2);
        assert!(r_copy.errors.is_empty());
        assert_eq!(fs::read(dst_dir.join("a_new.txt")).unwrap(), b"HELLO");
        assert_eq!(fs::read(dst_dir.join("nested").join("b.txt")).unwrap(), b"WORLD");
        assert!(f1.exists());

        // Self-copy guard
        let self_item = vec![TransferItem {
            src: src_dir.clone(),
            dst: src_dir.join("sub"),
            is_dir: true,
            size: 0,
        }];
        let r_self = execute_transfer_sync(
            &self_item,
            TransferMode::Copy,
            ConflictPolicy::Skip,
            &cancel,
            |_, _, _, _, _| {},
        );
        assert_eq!(r_self.errors.len(), 1);

        // Move
        let move_items = vec![TransferItem {
            src: f1.clone(),
            dst: dst_dir.join("moved.txt"),
            is_dir: false,
            size: 5,
        }];
        let r_move = execute_transfer_sync(
            &move_items,
            TransferMode::Move,
            ConflictPolicy::Overwrite,
            &cancel,
            |_, _, _, _, _| {},
        );
        assert_eq!(r_move.succeeded, 1);
        assert!(!f1.exists());
        assert_eq!(fs::read(dst_dir.join("moved.txt")).unwrap(), b"HELLO");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_pane_comparison() {
        let l = vec![
            dummy_entry(PathBuf::from("L/same.txt"), "same.txt", 100, 1000),
            dummy_entry(PathBuf::from("L/newer.txt"), "newer.txt", 100, 2000),
            dummy_entry(PathBuf::from("L/diff.txt"), "diff.txt", 120, 1000),
            dummy_entry(PathBuf::from("L/only_l.txt"), "only_l.txt", 50, 1000),
        ];
        let r = vec![
            dummy_entry(PathBuf::from("R/same.txt"), "same.txt", 100, 1001),
            dummy_entry(PathBuf::from("R/newer.txt"), "newer.txt", 100, 1000),
            dummy_entry(PathBuf::from("R/diff.txt"), "diff.txt", 90, 1000),
            dummy_entry(PathBuf::from("R/only_r.txt"), "only_r.txt", 50, 1000),
        ];

        let (lm, rm) = compute_pane_comparison(&l, &r);
        assert_eq!(lm.get(&PathBuf::from("L/same.txt")), Some(&CompareStatus::Same));
        assert_eq!(lm.get(&PathBuf::from("L/newer.txt")), Some(&CompareStatus::Newer));
        assert_eq!(rm.get(&PathBuf::from("R/newer.txt")), Some(&CompareStatus::Older));
        assert_eq!(lm.get(&PathBuf::from("L/diff.txt")), Some(&CompareStatus::DiffSize));
        assert_eq!(lm.get(&PathBuf::from("L/only_l.txt")), Some(&CompareStatus::Unique));
        assert_eq!(rm.get(&PathBuf::from("R/only_r.txt")), Some(&CompareStatus::Unique));

        let sync = build_sync_items(&l, &lm, Path::new("R"));
        assert_eq!(sync.len(), 2);
        assert!(sync.iter().any(|i| i.dst == Path::new("R").join("newer.txt")));
        assert!(sync.iter().any(|i| i.dst == Path::new("R").join("only_l.txt")));
    }
}
