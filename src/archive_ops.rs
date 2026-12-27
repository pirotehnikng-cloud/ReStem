use eframe::egui;
use flate2::read::GzDecoder;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

#[derive(Clone, Debug)]
pub struct ArchiveEntryInfo {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

pub enum ArchiveOp {
    Pack {
        items: Vec<PathBuf>,
        zip_path: PathBuf,
    },
    Unpack {
        zip_path: PathBuf,
        dst_dir: PathBuf,
        selected: Option<HashSet<String>>,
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

fn write_tar_header(
    out: &mut dyn io::Write,
    tar_name: &str,
    size: u64,
    mtime: u64,
    is_dir: bool,
) -> io::Result<()> {
    let mut hdr = [0u8; 512];
    let clean = tar_name.replace('\\', "/");
    let clean = if is_dir && !clean.ends_with('/') {
        format!("{}/", clean)
    } else {
        clean
    };
    let name_bytes = clean.as_bytes();
    if name_bytes.len() <= 100 {
        hdr[..name_bytes.len()].copy_from_slice(name_bytes);
    } else if let Some(split_pos) = name_bytes[..name_bytes.len().min(155)]
        .iter()
        .rposition(|&b| b == b'/')
    {
        let prefix_b = &name_bytes[..split_pos];
        let tail_b = &name_bytes[split_pos + 1..];
        if prefix_b.len() <= 155 && tail_b.len() <= 100 {
            hdr[..tail_b.len()].copy_from_slice(tail_b);
            hdr[345..345 + prefix_b.len()].copy_from_slice(prefix_b);
        } else {
            let cut = &name_bytes[name_bytes.len() - 100..];
            hdr[..100].copy_from_slice(cut);
        }
    } else {
        let cut = &name_bytes[name_bytes.len() - 100..];
        hdr[..100].copy_from_slice(cut);
    }

    let mode = if is_dir { b"0000755\0" } else { b"0000644\0" };
    hdr[100..108].copy_from_slice(mode);
    hdr[108..116].copy_from_slice(b"0000000\0");
    hdr[116..124].copy_from_slice(b"0000000\0");
    let sz_oct = format!("{:011o}\0", if is_dir { 0 } else { size.min(0o77777777777) });
    hdr[124..136].copy_from_slice(sz_oct.as_bytes());
    let mt_oct = format!("{:011o}\0", mtime.min(0o77777777777));
    hdr[136..148].copy_from_slice(mt_oct.as_bytes());
    hdr[148..156].copy_from_slice(b"        ");
    hdr[156] = if is_dir { b'5' } else { b'0' };
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");

    let sum: u32 = hdr.iter().map(|&b| b as u32).sum();
    let cksum = format!("{:06o}\0 ", sum);
    hdr[148..156].copy_from_slice(cksum.as_bytes());
    out.write_all(&hdr)
}

fn add_path_to_tar(
    out: &mut dyn io::Write,
    tar_name: &str,
    src_path: &Path,
    cancel: &AtomicBool,
    done_count: &mut usize,
    on_progress: &mut dyn FnMut(usize, &str),
) -> Result<bool, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(true);
    }
    let meta = fs::metadata(src_path).map_err(|e| format!("{}: {}", src_path.display(), e))?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    if meta.is_dir() {
        write_tar_header(out, tar_name, 0, mtime, true)
            .map_err(|e| format!("{}: {}", src_path.display(), e))?;
        let rd = fs::read_dir(src_path).map_err(|e| format!("{}: {}", src_path.display(), e))?;
        for entry in rd.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return Ok(true);
            }
            let child_path = entry.path();
            let child_name = entry.file_name().to_string_lossy().to_string();
            let child_tar = format!("{}/{}", tar_name.trim_end_matches('/'), child_name);
            if add_path_to_tar(out, &child_tar, &child_path, cancel, done_count, on_progress)? {
                return Ok(true);
            }
        }
    } else {
        let size = meta.len();
        write_tar_header(out, tar_name, size, mtime, false)
            .map_err(|e| format!("{}: {}", src_path.display(), e))?;
        let mut infile =
            File::open(src_path).map_err(|e| format!("{}: {}", src_path.display(), e))?;
        let copied = io::copy(&mut infile, out)
            .map_err(|e| format!("{}: {}", src_path.display(), e))?;
        let rem = (copied % 512) as usize;
        if rem > 0 {
            let pad = vec![0u8; 512 - rem];
            out.write_all(&pad)
                .map_err(|e| format!("{}: {}", src_path.display(), e))?;
        }
        *done_count += 1;
        on_progress(*done_count, tar_name);
    }
    Ok(false)
}

pub fn pack_to_targz_sync(
    items: &[PathBuf],
    tgz_path: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(usize, usize, &str),
) -> (usize, Vec<String>, bool) {
    use flate2::write::GzEncoder;
    use flate2::Compression;

    if let Some(parent) = tgz_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = match File::create(tgz_path) {
        Ok(f) => f,
        Err(e) => return (0, vec![format!("{}: {}", tgz_path.display(), e)], false),
    };
    let mut gz = GzEncoder::new(file, Compression::default());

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
        match add_path_to_tar(
            &mut gz,
            &name,
            item,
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

    if let Err(e) = io::Write::write_all(&mut gz, &[0u8; 1024]) {
        errors.push(format!("{}: {}", tgz_path.display(), e));
    }
    if let Err(e) = gz.finish() {
        errors.push(format!("{}: {}", tgz_path.display(), e));
    }
    if cancelled {
        let _ = fs::remove_file(tgz_path);
    }
    (done_files, errors, cancelled)
}

pub fn is_supported_archive_path(path: &Path) -> bool {
    let low = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    low.ends_with(".zip")
        || low.ends_with(".tar")
        || low.ends_with(".tar.gz")
        || low.ends_with(".tgz")
}

fn is_tar_gz_path(path: &Path) -> bool {
    let low = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    low.ends_with(".tar.gz") || low.ends_with(".tgz")
}

fn is_tar_path(path: &Path) -> bool {
    let low = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    low.ends_with(".tar")
}

fn sanitize_rel_archive_path(raw: &str) -> Option<PathBuf> {
    let norm = raw.replace('\\', "/");
    let mut out = PathBuf::new();
    for comp in Path::new(&norm).components() {
        match comp {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn parse_tar_octal(slice: &[u8]) -> u64 {
    let s = String::from_utf8_lossy(slice);
    let trimmed = s.trim_matches(|c: char| c == '\0' || c == ' ');
    u64::from_str_radix(trimmed, 8).unwrap_or(0)
}

fn parse_tar_name(header: &[u8; 512]) -> String {
    let raw_name = &header[0..100];
    let name_end = raw_name.iter().position(|&b| b == 0).unwrap_or(raw_name.len());
    let name = String::from_utf8_lossy(&raw_name[..name_end]).to_string();
    if &header[257..262] == b"ustar" {
        let raw_pref = &header[345..500];
        let pref_end = raw_pref.iter().position(|&b| b == 0).unwrap_or(raw_pref.len());
        let pref = String::from_utf8_lossy(&raw_pref[..pref_end]).to_string();
        if !pref.is_empty() {
            return format!("{}/{}", pref.trim_end_matches('/'), name);
        }
    }
    name
}

fn list_tar_reader<R: Read>(mut reader: R) -> Result<Vec<ArchiveEntryInfo>, String> {
    let mut out = Vec::new();
    let mut header = [0u8; 512];
    let mut pax_long_name: Option<String> = None;

    loop {
        match reader.read_exact(&mut header) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        }
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let size = parse_tar_octal(&header[124..136]);
        let typeflag = header[156];
        let mut name = pax_long_name.take().unwrap_or_else(|| parse_tar_name(&header));
        let is_dir = typeflag == b'5' || name.ends_with('/');

        let padded = ((size + 511) / 512) * 512;
        if typeflag == b'L' && size > 0 && size <= 65536 {
            let mut buf = vec![0u8; size as usize];
            reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            pax_long_name = Some(String::from_utf8_lossy(&buf[..end]).to_string());
            let rem = padded - size;
            if rem > 0 {
                io::copy(&mut (&mut reader).take(rem), &mut io::sink()).map_err(|e| e.to_string())?;
            }
            continue;
        }

        if !name.is_empty() && (typeflag == b'0' || typeflag == 0 || typeflag == b'5') {
            if is_dir && !name.ends_with('/') {
                name.push('/');
            }
            out.push(ArchiveEntryInfo { name, size, is_dir });
        }
        if padded > 0 {
            io::copy(&mut (&mut reader).take(padded), &mut io::sink()).map_err(|e| e.to_string())?;
        }
    }
    Ok(out)
}

fn unpack_tar_reader<R: Read>(
    mut reader: R,
    dst_dir: &Path,
    selected: Option<&HashSet<String>>,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(usize, usize, &str),
) -> (usize, Vec<String>, bool) {
    if let Err(e) = fs::create_dir_all(dst_dir) {
        return (0, vec![format!("{}: {}", dst_dir.display(), e)], false);
    }

    let mut header = [0u8; 512];
    let mut pax_long_name: Option<String> = None;
    let mut extracted = 0usize;
    let mut idx = 0usize;
    let mut errors = Vec::new();
    let mut cancelled = false;

    loop {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        match reader.read_exact(&mut header) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => {
                errors.push(e.to_string());
                break;
            }
        }
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let size = parse_tar_octal(&header[124..136]);
        let typeflag = header[156];
        let name = pax_long_name.take().unwrap_or_else(|| parse_tar_name(&header));
        let padded = ((size + 511) / 512) * 512;

        if typeflag == b'L' && size > 0 && size <= 65536 {
            let mut buf = vec![0u8; size as usize];
            if let Err(e) = reader.read_exact(&mut buf) {
                errors.push(e.to_string());
                break;
            }
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            pax_long_name = Some(String::from_utf8_lossy(&buf[..end]).to_string());
            let rem = padded - size;
            if rem > 0 {
                let _ = io::copy(&mut (&mut reader).take(rem), &mut io::sink());
            }
            continue;
        }

        let is_selected = selected
            .map(|sel| sel.contains(&name) || sel.contains(name.trim_end_matches('/')))
            .unwrap_or(true);
        let is_dir = typeflag == b'5' || name.ends_with('/');
        idx += 1;

        if is_selected && (typeflag == b'0' || typeflag == 0 || typeflag == b'5') {
            if let Some(rel) = sanitize_rel_archive_path(&name) {
                let out_path = dst_dir.join(&rel);
                on_progress(idx, idx, &name);
                if is_dir {
                    if let Err(e) = fs::create_dir_all(&out_path) {
                        errors.push(format!("{}: {}", out_path.display(), e));
                    }
                } else {
                    if let Some(p) = out_path.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    match File::create(&out_path) {
                        Ok(mut out) => {
                            if let Err(e) = io::copy(&mut (&mut reader).take(size), &mut out) {
                                errors.push(format!("{}: {}", out_path.display(), e));
                            } else {
                                extracted += 1;
                            }
                        }
                        Err(e) => {
                            errors.push(format!("{}: {}", out_path.display(), e));
                            let _ = io::copy(&mut (&mut reader).take(size), &mut io::sink());
                        }
                    }
                    let rem = padded - size;
                    if rem > 0 {
                        let _ = io::copy(&mut (&mut reader).take(rem), &mut io::sink());
                    }
                    continue;
                }
            }
        }

        if padded > 0 {
            let _ = io::copy(&mut (&mut reader).take(padded), &mut io::sink());
        }
    }

    (extracted, errors, cancelled)
}

pub fn list_archive_detailed(path: &Path) -> Result<Vec<ArchiveEntryInfo>, String> {
    if is_tar_gz_path(path) {
        let file = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        return list_tar_reader(GzDecoder::new(file));
    }
    if is_tar_path(path) {
        let file = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        return list_tar_reader(file);
    }

    let file = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("{}: {}", path.display(), e))?;
    let mut out = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            out.push(ArchiveEntryInfo {
                name: entry.name().to_string(),
                size: entry.size(),
                is_dir: entry.is_dir(),
            });
        }
    }
    Ok(out)
}

pub fn unpack_zip_sync(
    zip_path: &Path,
    dst_dir: &Path,
    cancel: &AtomicBool,
    on_progress: impl FnMut(usize, usize, &str),
) -> (usize, Vec<String>, bool) {
    unpack_archive_sync(zip_path, dst_dir, None, cancel, on_progress)
}

pub fn unpack_archive_sync(
    archive_path: &Path,
    dst_dir: &Path,
    selected: Option<&HashSet<String>>,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(usize, usize, &str),
) -> (usize, Vec<String>, bool) {
    if is_tar_gz_path(archive_path) {
        let file = match File::open(archive_path) {
            Ok(f) => f,
            Err(e) => return (0, vec![format!("{}: {}", archive_path.display(), e)], false),
        };
        return unpack_tar_reader(GzDecoder::new(file), dst_dir, selected, cancel, on_progress);
    }
    if is_tar_path(archive_path) {
        let file = match File::open(archive_path) {
            Ok(f) => f,
            Err(e) => return (0, vec![format!("{}: {}", archive_path.display(), e)], false),
        };
        return unpack_tar_reader(file, dst_dir, selected, cancel, on_progress);
    }

    let file = match File::open(archive_path) {
        Ok(f) => f,
        Err(e) => return (0, vec![format!("{}: {}", archive_path.display(), e)], false),
    };
    let mut archive = match zip::ZipArchive::new(file) {
        Ok(a) => a,
        Err(e) => return (0, vec![format!("{}: {}", archive_path.display(), e)], false),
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
        let entry_name = entry.name().to_string();
        if let Some(sel) = selected {
            if !sel.contains(&entry_name) && !sel.contains(entry_name.trim_end_matches('/')) {
                continue;
            }
        }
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
    let entries = list_archive_detailed(zip_path)?;
    let total = entries.len();
    let list = entries
        .into_iter()
        .take(max_items)
        .map(|e| e.name)
        .collect();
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
                let (count, errors, cancelled) = if is_tar_gz_path(&zip_path) {
                    pack_to_targz_sync(&items, &zip_path, &cancel_worker, |done, total, cur| {
                        let _ = tx.send(ArchiveMsg::Progress {
                            done,
                            total,
                            current: cur.to_string(),
                        });
                        ctx.request_repaint();
                    })
                } else {
                    pack_to_zip_sync(&items, &zip_path, &cancel_worker, |done, total, cur| {
                        let _ = tx.send(ArchiveMsg::Progress {
                            done,
                            total,
                            current: cur.to_string(),
                        });
                        ctx.request_repaint();
                    })
                };
                let _ = tx.send(ArchiveMsg::Done {
                    is_pack: true,
                    count,
                    errors,
                    cancelled,
                });
            }
            ArchiveOp::Unpack {
                zip_path,
                dst_dir,
                selected,
            } => {
                let (count, errors, cancelled) = unpack_archive_sync(
                    &zip_path,
                    &dst_dir,
                    selected.as_ref(),
                    &cancel_worker,
                    |done, total, cur| {
                        let _ = tx.send(ArchiveMsg::Progress {
                            done,
                            total,
                            current: cur.to_string(),
                        });
                        ctx.request_repaint();
                    },
                );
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

        // Selective unpack test
        let dst_sel = dir.join("out_sel");
        let mut sel = HashSet::new();
        sel.insert("a.txt".to_string());
        let (sel_cnt, sel_errs, _) =
            unpack_archive_sync(&zip_path, &dst_sel, Some(&sel), &cancel, |_, _, _| {});
        assert!(sel_errs.is_empty());
        assert_eq!(sel_cnt, 1);
        assert!(dst_sel.join("a.txt").exists());
        assert!(!dst_sel.join("sub").join("b.txt").exists());

        // TAR.GZ roundtrip test
        let tgz_path = dir.join("sample.tar.gz");
        {
            use flate2::write::GzEncoder;
            use flate2::Compression;
            let mut tar_bytes = Vec::new();
            let mut hdr = [0u8; 512];
            let name = b"hello.txt";
            hdr[..name.len()].copy_from_slice(name);
            let payload = b"TAR_GZ_OK";
            let sz_oct = format!("{:011o}\0", payload.len());
            hdr[124..136].copy_from_slice(sz_oct.as_bytes());
            hdr[156] = b'0';
            hdr[148..156].copy_from_slice(b"        ");
            let sum: u32 = hdr.iter().map(|&b| b as u32).sum();
            hdr[148..156].copy_from_slice(format!("{:06o}\0 ", sum).as_bytes());
            tar_bytes.extend_from_slice(&hdr);
            tar_bytes.extend_from_slice(payload);
            tar_bytes.resize(512 + 512, 0);
            tar_bytes.extend_from_slice(&[0u8; 1024]);
            let f = File::create(&tgz_path).unwrap();
            let mut gz = GzEncoder::new(f, Compression::default());
            io::Write::write_all(&mut gz, &tar_bytes).unwrap();
            gz.finish().unwrap();
        }
        let entries = list_archive_detailed(&tgz_path).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "hello.txt");
        let dst_tar = dir.join("out_tar");
        let (tc, te, _) = unpack_archive_sync(&tgz_path, &dst_tar, None, &cancel, |_, _, _| {});
        assert!(te.is_empty());
        assert_eq!(tc, 1);
        assert_eq!(fs::read(dst_tar.join("hello.txt")).unwrap(), b"TAR_GZ_OK");

        // pack_to_targz_sync roundtrip test
        let tgz_pack = dir.join("packed.tar.gz");
        let pf1 = src.join("a.txt");
        let psub = src.join("sub");
        let (pc, pe, pcanc) = pack_to_targz_sync(&[pf1, psub], &tgz_pack, &cancel, |_, _, _| {});
        assert!(!pcanc);
        assert!(pe.is_empty());
        assert_eq!(pc, 2);
        let entries2 = list_archive_detailed(&tgz_pack).unwrap();
        assert!(entries2.iter().any(|e| e.name.ends_with("a.txt")));
        assert!(entries2.iter().any(|e| e.name.ends_with("sub/b.txt")));

        let _ = fs::remove_dir_all(&dir);
    }
}
