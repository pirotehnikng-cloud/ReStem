use crate::hash_utils;
use eframe::egui;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

pub enum SplitOpMsg {
    Progress { done_bytes: u64, total_bytes: u64, current: String },
    Done { message: String, err: Option<String>, cancelled: bool },
}

pub struct SplitOpJob {
    pub rx: mpsc::Receiver<SplitOpMsg>,
    pub cancel: Arc<AtomicBool>,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub current: String,
}

pub fn split_file_sync(
    src: &Path,
    out_dir: &Path,
    part_bytes: u64,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u64, u64, &str),
) -> Result<(Vec<PathBuf>, PathBuf), String> {
    if part_bytes < 1024 {
        return Err("Part size must be at least 1 KB".to_string());
    }
    let mut infile = File::open(src).map_err(|e| format!("{}: {}", src.display(), e))?;
    let total_size = infile.metadata().map(|m| m.len()).unwrap_or(0);
    if total_size == 0 {
        return Err("Cannot split empty file".to_string());
    }
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    let base_name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "Invalid filename".to_string())?;

    let mut parts = Vec::new();
    let mut buf = vec![0u8; 65536];
    let mut crc = 0u32;
    let mut written_total = 0u64;
    let mut part_idx = 1usize;

    loop {
        if cancel.load(Ordering::Relaxed) {
            for p in &parts {
                let _ = fs::remove_file(p);
            }
            return Err("Cancelled".to_string());
        }
        let part_name = format!("{}.{:03}", base_name, part_idx);
        let part_path = out_dir.join(&part_name);
        let mut outfile = File::create(&part_path).map_err(|e| e.to_string())?;
        let mut part_written = 0u64;

        while part_written < part_bytes {
            let max_take = ((part_bytes - part_written) as usize).min(buf.len());
            let n = infile.read(&mut buf[..max_take]).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            outfile.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            crc = hash_utils::crc32_update(crc, &buf[..n]);
            part_written += n as u64;
            written_total += n as u64;
            on_progress(written_total, total_size, &part_name);
        }

        if part_written == 0 {
            let _ = fs::remove_file(&part_path);
            break;
        }
        parts.push(part_path);
        part_idx += 1;
        if written_total >= total_size {
            break;
        }
    }

    let crc_path = out_dir.join(format!("{}.crc", base_name));
    let crc_content = format!(
        "filename={}\r\nsize={}\r\ncrc32={:08X}\r\n",
        base_name, total_size, crc
    );
    fs::write(&crc_path, crc_content).map_err(|e| e.to_string())?;

    Ok((parts, crc_path))
}

pub fn combine_parts_sync(
    first_part_or_crc: &Path,
    out_dir: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u64, u64, &str),
) -> Result<(PathBuf, Option<bool>), String> {
    let dir = first_part_or_crc.parent().unwrap_or_else(|| Path::new("."));
    let fname = first_part_or_crc
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "Invalid path".to_string())?;

    let base_name = if let Some(b) = fname.strip_suffix(".crc") {
        b.to_string()
    } else if let Some((b, ext)) = fname.rsplit_once('.') {
        if ext.chars().all(|c| c.is_ascii_digit()) && ext.len() >= 3 {
            b.to_string()
        } else {
            return Err("Select a .001 or .crc file".to_string());
        }
    } else {
        return Err("Select a .001 or .crc file".to_string());
    };

    let crc_path = dir.join(format!("{}.crc", base_name));
    let mut expected_crc: Option<u32> = None;
    let mut total_expected = 0u64;
    if let Ok(crc_txt) = fs::read_to_string(&crc_path) {
        for line in crc_txt.lines() {
            if let Some(v) = line.strip_prefix("crc32=") {
                expected_crc = u32::from_str_radix(v.trim(), 16).ok();
            } else if let Some(v) = line.strip_prefix("size=") {
                total_expected = v.trim().parse().unwrap_or(0);
            }
        }
    }

    let mut part_paths = Vec::new();
    let mut idx = 1usize;
    loop {
        let p = dir.join(format!("{}.{:03}", base_name, idx));
        if p.is_file() {
            if total_expected == 0 {
                total_expected += fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            }
            part_paths.push(p);
            idx += 1;
        } else {
            break;
        }
    }
    if part_paths.is_empty() {
        return Err(format!("No .001 parts found for {}", base_name));
    }

    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let out_file = out_dir.join(&base_name);
    let mut outfile = File::create(&out_file).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 65536];
    let mut crc = 0u32;
    let mut done_bytes = 0u64;

    for part in &part_paths {
        let pname = part
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut f = File::open(part).map_err(|e| e.to_string())?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(outfile);
                let _ = fs::remove_file(&out_file);
                return Err("Cancelled".to_string());
            }
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            outfile.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            crc = hash_utils::crc32_update(crc, &buf[..n]);
            done_bytes += n as u64;
            on_progress(done_bytes, total_expected.max(done_bytes), &pname);
        }
    }

    let crc_ok = expected_crc.map(|exp| exp == crc);
    Ok((out_file, crc_ok))
}

pub fn start_split_job(
    src: PathBuf,
    out_dir: PathBuf,
    part_bytes: u64,
    ctx: egui::Context,
) -> SplitOpJob {
    let total_bytes = fs::metadata(&src).map(|m| m.len()).unwrap_or(0);
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    std::thread::spawn(move || {
        match split_file_sync(&src, &out_dir, part_bytes, &cancel_worker, |d, t, cur| {
            let _ = tx.send(SplitOpMsg::Progress {
                done_bytes: d,
                total_bytes: t,
                current: cur.to_string(),
            });
            ctx.request_repaint();
        }) {
            Ok((parts, crc_p)) => {
                let _ = tx.send(SplitOpMsg::Done {
                    message: format!("Split into {} parts + {}", parts.len(), crc_p.file_name().unwrap_or_default().to_string_lossy()),
                    err: None,
                    cancelled: false,
                });
            }
            Err(e) => {
                let canc = e == "Cancelled";
                let _ = tx.send(SplitOpMsg::Done {
                    message: String::new(),
                    err: if canc { None } else { Some(e) },
                    cancelled: canc,
                });
            }
        }
        ctx.request_repaint();
    });

    SplitOpJob {
        rx,
        cancel,
        done_bytes: 0,
        total_bytes,
        current: String::new(),
    }
}

pub fn start_combine_job(
    first_part_or_crc: PathBuf,
    out_dir: PathBuf,
    ctx: egui::Context,
) -> SplitOpJob {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    std::thread::spawn(move || {
        match combine_parts_sync(&first_part_or_crc, &out_dir, &cancel_worker, |d, t, cur| {
            let _ = tx.send(SplitOpMsg::Progress {
                done_bytes: d,
                total_bytes: t,
                current: cur.to_string(),
            });
            ctx.request_repaint();
        }) {
            Ok((out_file, crc_ok)) => {
                let crc_note = match crc_ok {
                    Some(true) => " (CRC32 OK)",
                    Some(false) => " (CRC32 MISMATCH!)",
                    None => "",
                };
                let _ = tx.send(SplitOpMsg::Done {
                    message: format!("Combined: {}{}", out_file.display(), crc_note),
                    err: None,
                    cancelled: false,
                });
            }
            Err(e) => {
                let canc = e == "Cancelled";
                let _ = tx.send(SplitOpMsg::Done {
                    message: String::new(),
                    err: if canc { None } else { Some(e) },
                    cancelled: canc,
                });
            }
        }
        ctx.request_repaint();
    });

    SplitOpJob {
        rx,
        cancel,
        done_bytes: 0,
        total_bytes: 0,
        current: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_and_combine_crc() {
        let dir = std::env::temp_dir().join(format!("restem_split_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let parts_dir = dir.join("parts");
        let out_dir = dir.join("rebuilt");
        fs::create_dir_all(&dir).unwrap();

        let src = dir.join("big.bin");
        let payload: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        fs::write(&src, &payload).unwrap();

        let cancel = AtomicBool::new(false);
        let (parts, crc_file) =
            split_file_sync(&src, &parts_dir, 1500, &cancel, |_, _, _| {}).unwrap();
        assert_eq!(parts.len(), 4);
        assert!(crc_file.exists());

        let (rebuilt, crc_ok) =
            combine_parts_sync(&crc_file, &out_dir, &cancel, |_, _, _| {}).unwrap();
        assert_eq!(crc_ok, Some(true));
        assert_eq!(fs::read(rebuilt).unwrap(), payload);

        let _ = fs::remove_dir_all(&dir);
    }
}
