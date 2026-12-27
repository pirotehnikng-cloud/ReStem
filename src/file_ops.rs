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
    DiffContent,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncDirection {
    LeftToRight,
    RightToLeft,
    Bidirectional,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncActionKind {
    CopyNew,
    UpdateNewer,
    DeleteExtra,
}

#[derive(Clone, Debug)]
pub struct SyncPlanItem {
    pub kind: SyncActionKind,
    pub src: PathBuf,
    pub dst: PathBuf,
    pub size: u64,
}

pub enum FolderSizeMsg {
    Item { dir: PathBuf, size: u64 },
    Done,
}

pub struct FolderSizeJob {
    pub rx: mpsc::Receiver<FolderSizeMsg>,
    pub cancel: Arc<AtomicBool>,
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileAttrs {
    pub readonly: bool,
    pub hidden: bool,
    pub archive: bool,
}

pub fn build_sync_plan(
    left_entries: &[FsEntry],
    right_entries: &[FsEntry],
    left_marks: &HashMap<PathBuf, CompareStatus>,
    right_marks: &HashMap<PathBuf, CompareStatus>,
    left_dir: &Path,
    right_dir: &Path,
    direction: SyncDirection,
    mirror_delete: bool,
) -> Vec<SyncPlanItem> {
    let mut plan = Vec::new();
    let add_from_side = |entries: &[FsEntry],
                         marks: &HashMap<PathBuf, CompareStatus>,
                         target_dir: &Path,
                         plan: &mut Vec<SyncPlanItem>| {
        for e in entries {
            if e.is_dir {
                continue;
            }
            match marks.get(&e.path) {
                Some(CompareStatus::Unique) => plan.push(SyncPlanItem {
                    kind: SyncActionKind::CopyNew,
                    src: e.path.clone(),
                    dst: target_dir.join(&e.name),
                    size: e.size,
                }),
                Some(CompareStatus::Newer) => plan.push(SyncPlanItem {
                    kind: SyncActionKind::UpdateNewer,
                    src: e.path.clone(),
                    dst: target_dir.join(&e.name),
                    size: e.size,
                }),
                _ => {}
            }
        }
    };

    match direction {
        SyncDirection::LeftToRight => {
            add_from_side(left_entries, left_marks, right_dir, &mut plan);
            if mirror_delete {
                for e in right_entries {
                    if !e.is_dir && right_marks.get(&e.path) == Some(&CompareStatus::Unique) {
                        plan.push(SyncPlanItem {
                            kind: SyncActionKind::DeleteExtra,
                            src: e.path.clone(),
                            dst: e.path.clone(),
                            size: e.size,
                        });
                    }
                }
            }
        }
        SyncDirection::RightToLeft => {
            add_from_side(right_entries, right_marks, left_dir, &mut plan);
            if mirror_delete {
                for e in left_entries {
                    if !e.is_dir && left_marks.get(&e.path) == Some(&CompareStatus::Unique) {
                        plan.push(SyncPlanItem {
                            kind: SyncActionKind::DeleteExtra,
                            src: e.path.clone(),
                            dst: e.path.clone(),
                            size: e.size,
                        });
                    }
                }
            }
        }
        SyncDirection::Bidirectional => {
            add_from_side(left_entries, left_marks, right_dir, &mut plan);
            add_from_side(right_entries, right_marks, left_dir, &mut plan);
        }
    }
    plan
}

pub fn start_sync_plan_job(plan: Vec<SyncPlanItem>, ctx: egui::Context) -> TransferJob {
    let mut copy_items = Vec::new();
    let mut trash_items = Vec::new();
    for item in plan {
        match item.kind {
            SyncActionKind::CopyNew | SyncActionKind::UpdateNewer => {
                copy_items.push(TransferItem {
                    src: item.src,
                    dst: item.dst,
                    is_dir: false,
                    size: item.size,
                });
            }
            SyncActionKind::DeleteExtra => {
                trash_items.push(item.src);
            }
        }
    }

    let total_items = copy_items.len() + trash_items.len();
    let total_bytes: u64 = copy_items.iter().map(|i| i.size).sum();
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    std::thread::spawn(move || {
        let mut res = execute_transfer_sync(
            &copy_items,
            TransferMode::Copy,
            ConflictPolicy::Overwrite,
            &cancel_worker,
            |done, _tot, dbytes, tbytes, name| {
                let _ = tx.send(TransferMsg::Progress {
                    done_items: done,
                    total_items,
                    done_bytes: dbytes,
                    total_bytes: tbytes,
                    current_name: name.to_string(),
                });
                ctx.request_repaint();
            },
        );
        if !res.cancelled && !trash_items.is_empty() {
            if let Err(e) = trash::delete_all(&trash_items) {
                res.errors.push(format!("Trash: {}", e));
            } else {
                res.succeeded += trash_items.len();
            }
        }
        let _ = tx.send(TransferMsg::Done {
            mode: TransferMode::Copy,
            succeeded: res.succeeded,
            skipped: res.skipped,
            errors: res.errors,
            cancelled: res.cancelled,
        });
        ctx.request_repaint();
    });

    TransferJob {
        mode: TransferMode::Copy,
        rx,
        cancel,
        done_items: 0,
        total_items,
        done_bytes: 0,
        total_bytes,
        current_name: String::new(),
    }
}

pub fn compute_dir_size_sync(dir: &Path, cancel: &AtomicBool) -> u64 {
    let mut stack = vec![dir.to_path_buf()];
    let mut total = 0u64;
    while let Some(cur) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let p = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(p);
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

pub fn start_folder_size_job(dirs: Vec<PathBuf>, ctx: egui::Context) -> FolderSizeJob {
    let total = dirs.len();
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    std::thread::spawn(move || {
        for dir in dirs {
            if cancel_worker.load(Ordering::Relaxed) {
                break;
            }
            let sz = compute_dir_size_sync(&dir, &cancel_worker);
            if !cancel_worker.load(Ordering::Relaxed) {
                let _ = tx.send(FolderSizeMsg::Item { dir, size: sz });
                ctx.request_repaint();
            }
        }
        let _ = tx.send(FolderSizeMsg::Done);
        ctx.request_repaint();
    });

    FolderSizeJob {
        rx,
        cancel,
        done: 0,
        total,
    }
}

pub fn open_terminal_in(dir: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let dir_str = dir.display().to_string().replace('\'', "''");
        let ps_cmd = format!("Set-Location -LiteralPath '{}'", dir_str);
        std::process::Command::new("cmd")
            .args([
                "/C",
                "start",
                "",
                "powershell.exe",
                "-NoExit",
                "-Command",
                &ps_cmd,
            ])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let dir_str = dir.display().to_string();
        for term in ["x-terminal-emulator", "gnome-terminal", "konsole", "xterm"] {
            if std::process::Command::new(term)
                .current_dir(&dir_str)
                .spawn()
                .is_ok()
            {
                return Ok(());
            }
        }
        Err("No terminal emulator found".to_string())
    }
}

pub fn get_file_attrs(path: &Path) -> Option<FileAttrs> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        extern "system" {
            fn GetFileAttributesW(lpFileName: *const u16) -> u32;
        }
        const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);
        let raw = unsafe { GetFileAttributesW(wide.as_ptr()) };
        if raw == INVALID_FILE_ATTRIBUTES {
            return None;
        }
        Some(FileAttrs {
            readonly: (raw & 0x1) != 0,
            hidden: (raw & 0x2) != 0,
            archive: (raw & 0x20) != 0,
        })
    }
    #[cfg(not(windows))]
    {
        let meta = fs::metadata(path).ok()?;
        let hidden = path
            .file_name()
            .map(|n| n.to_string_lossy().starts_with('.'))
            .unwrap_or(false);
        Some(FileAttrs {
            readonly: meta.permissions().readonly(),
            hidden,
            archive: false,
        })
    }
}

pub fn set_file_attrs(
    path: &Path,
    readonly: Option<bool>,
    hidden: Option<bool>,
    archive: Option<bool>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        extern "system" {
            fn GetFileAttributesW(lpFileName: *const u16) -> u32;
            fn SetFileAttributesW(lpFileName: *const u16, dwFileAttributes: u32) -> i32;
        }
        const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);
        let mut raw = unsafe { GetFileAttributesW(wide.as_ptr()) };
        if raw == INVALID_FILE_ATTRIBUTES {
            return Err(format!("Cannot read attributes: {}", path.display()));
        }
        if let Some(v) = readonly {
            if v { raw |= 0x1; } else { raw &= !0x1; }
        }
        if let Some(v) = hidden {
            if v { raw |= 0x2; } else { raw &= !0x2; }
        }
        if let Some(v) = archive {
            if v { raw |= 0x20; } else { raw &= !0x20; }
        }
        let ok = unsafe { SetFileAttributesW(wide.as_ptr(), raw) };
        if ok == 0 {
            return Err(format!("Cannot set attributes: {}", path.display()));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (hidden, archive);
        if let Some(ro) = readonly {
            let mut perms = fs::metadata(path)
                .map_err(|e| e.to_string())?
                .permissions();
            perms.set_readonly(ro);
            fs::set_permissions(path, perms).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
static FALLBACK_FILE_CLIPBOARD: std::sync::Mutex<Option<(Vec<PathBuf>, bool)>> =
    std::sync::Mutex::new(None);

pub fn clipboard_set_files(paths: &[PathBuf], cut: bool) -> Result<(), String> {
    if paths.is_empty() {
        return Err("No paths selected".to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        extern "system" {
            fn OpenClipboard(hWndNewOwner: usize) -> i32;
            fn CloseClipboard() -> i32;
            fn EmptyClipboard() -> i32;
            fn SetClipboardData(uFormat: u32, hMem: usize) -> usize;
            fn RegisterClipboardFormatW(lpszFormat: *const u16) -> u32;
            fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> usize;
            fn GlobalLock(hMem: usize) -> *mut u8;
            fn GlobalUnlock(hMem: usize) -> i32;
            fn GlobalFree(hMem: usize) -> usize;
        }
        const CF_HDROP: u32 = 15;
        const GMEM_MOVEABLE: u32 = 0x0002;
        const GMEM_ZEROINIT: u32 = 0x0040;

        let mut wide_chars: Vec<u16> = Vec::new();
        for p in paths {
            wide_chars.extend(p.as_os_str().encode_wide());
            wide_chars.push(0);
        }
        wide_chars.push(0);

        let header_size = 20usize; // sizeof(DROPFILES)
        let total_bytes = header_size + wide_chars.len() * 2;
        let h_drop = unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total_bytes) };
        if h_drop == 0 {
            return Err("GlobalAlloc failed for CF_HDROP".to_string());
        }
        unsafe {
            let ptr = GlobalLock(h_drop);
            if ptr.is_null() {
                GlobalFree(h_drop);
                return Err("GlobalLock failed".to_string());
            }
            // DROPFILES { pFiles: 20, pt: (0,0), fNC: 0, fWide: 1 }
            std::ptr::copy_nonoverlapping(20u32.to_le_bytes().as_ptr(), ptr, 4);
            std::ptr::copy_nonoverlapping(1u32.to_le_bytes().as_ptr(), ptr.add(16), 4);
            std::ptr::copy_nonoverlapping(
                wide_chars.as_ptr() as *const u8,
                ptr.add(header_size),
                wide_chars.len() * 2,
            );
            GlobalUnlock(h_drop);
        }

        let fmt_name: Vec<u16> = "Preferred DropEffect\0".encode_utf16().collect();
        let drop_effect_fmt = unsafe { RegisterClipboardFormatW(fmt_name.as_ptr()) };
        let h_eff = unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 4) };
        if h_eff != 0 {
            unsafe {
                let ptr = GlobalLock(h_eff);
                if !ptr.is_null() {
                    let eff: u32 = if cut { 2 } else { 1 };
                    std::ptr::copy_nonoverlapping(eff.to_le_bytes().as_ptr(), ptr, 4);
                    GlobalUnlock(h_eff);
                }
            }
        }

        unsafe {
            if OpenClipboard(0) == 0 {
                GlobalFree(h_drop);
                if h_eff != 0 {
                    GlobalFree(h_eff);
                }
                return Err("OpenClipboard failed".to_string());
            }
            EmptyClipboard();
            if SetClipboardData(CF_HDROP, h_drop) == 0 {
                CloseClipboard();
                GlobalFree(h_drop);
                if h_eff != 0 {
                    GlobalFree(h_eff);
                }
                return Err("SetClipboardData(CF_HDROP) failed".to_string());
            }
            if drop_effect_fmt != 0 && h_eff != 0 {
                if SetClipboardData(drop_effect_fmt, h_eff) == 0 {
                    GlobalFree(h_eff);
                }
            } else if h_eff != 0 {
                GlobalFree(h_eff);
            }
            CloseClipboard();
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        if let Ok(mut guard) = FALLBACK_FILE_CLIPBOARD.lock() {
            *guard = Some((paths.to_vec(), cut));
        }
        Ok(())
    }
}

pub fn clipboard_get_files() -> Result<(Vec<PathBuf>, bool), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        extern "system" {
            fn IsClipboardFormatAvailable(format: u32) -> i32;
            fn OpenClipboard(hWndNewOwner: usize) -> i32;
            fn CloseClipboard() -> i32;
            fn GetClipboardData(uFormat: u32) -> usize;
            fn RegisterClipboardFormatW(lpszFormat: *const u16) -> u32;
            fn GlobalLock(hMem: usize) -> *const u8;
            fn GlobalUnlock(hMem: usize) -> i32;
            fn DragQueryFileW(hDrop: usize, iFile: u32, lpszFile: *mut u16, cch: u32) -> u32;
        }
        const CF_HDROP: u32 = 15;
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP) == 0 {
                return Ok((Vec::new(), false));
            }
            if OpenClipboard(0) == 0 {
                return Err("OpenClipboard failed".to_string());
            }
            let h_drop = GetClipboardData(CF_HDROP);
            if h_drop == 0 {
                CloseClipboard();
                return Ok((Vec::new(), false));
            }
            let count = DragQueryFileW(h_drop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
            let mut paths = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = DragQueryFileW(h_drop, i, std::ptr::null_mut(), 0);
                if len > 0 {
                    let mut buf = vec![0u16; len as usize + 1];
                    let copied = DragQueryFileW(h_drop, i, buf.as_mut_ptr(), len + 1);
                    if copied > 0 {
                        let os = std::ffi::OsString::from_wide(&buf[..copied as usize]);
                        paths.push(PathBuf::from(os));
                    }
                }
            }

            let mut is_cut = false;
            let fmt_name: Vec<u16> = "Preferred DropEffect\0".encode_utf16().collect();
            let drop_effect_fmt = RegisterClipboardFormatW(fmt_name.as_ptr());
            if drop_effect_fmt != 0 {
                let h_eff = GetClipboardData(drop_effect_fmt);
                if h_eff != 0 {
                    let ptr = GlobalLock(h_eff);
                    if !ptr.is_null() {
                        let mut b = [0u8; 4];
                        std::ptr::copy_nonoverlapping(ptr, b.as_mut_ptr(), 4);
                        let eff = u32::from_le_bytes(b);
                        is_cut = (eff & 2) != 0;
                        GlobalUnlock(h_eff);
                    }
                }
            }
            CloseClipboard();
            Ok((paths, is_cut))
        }
    }
    #[cfg(not(windows))]
    {
        let guard = FALLBACK_FILE_CLIPBOARD
            .lock()
            .map_err(|_| "Clipboard lock error".to_string())?;
        Ok(guard.clone().unwrap_or_else(|| (Vec::new(), false)))
    }
}

pub fn compute_pane_comparison(
    left: &[FsEntry],
    right: &[FsEntry],
) -> (HashMap<PathBuf, CompareStatus>, HashMap<PathBuf, CompareStatus>) {
    compute_pane_comparison_with_hash(left, right, false)
}

pub fn compute_pane_comparison_with_hash(
    left: &[FsEntry],
    right: &[FsEntry],
    by_content: bool,
) -> (HashMap<PathBuf, CompareStatus>, HashMap<PathBuf, CompareStatus>) {
    let mut right_map: HashMap<String, (u64, u64, &PathBuf)> = HashMap::new();
    for e in right {
        if !e.is_dir {
            right_map.insert(e.name.to_lowercase(), (e.size, e.modified_ts, &e.path));
        }
    }

    let mut left_map: HashMap<String, (u64, u64, &PathBuf)> = HashMap::new();
    for e in left {
        if !e.is_dir {
            left_map.insert(e.name.to_lowercase(), (e.size, e.modified_ts, &e.path));
        }
    }

    let mut hash_cache: HashMap<PathBuf, Option<String>> = HashMap::new();
    let mut sha_for = |p: &PathBuf| -> Option<String> {
        if let Some(cached) = hash_cache.get(p) {
            return cached.clone();
        }
        let res = crate::hash_utils::file_sha256_hex(p);
        hash_cache.insert(p.clone(), res.clone());
        res
    };

    let mut classify = |mine: &FsEntry, other: Option<&(u64, u64, &PathBuf)>| -> CompareStatus {
        let Some(&(o_size, o_ts, o_path)) = other else {
            return CompareStatus::Unique;
        };
        if by_content {
            if mine.size != o_size {
                return CompareStatus::DiffContent;
            }
            if let (Some(h1), Some(h2)) = (sha_for(&mine.path), sha_for(o_path)) {
                return if h1 == h2 {
                    CompareStatus::Same
                } else {
                    CompareStatus::DiffContent
                };
            }
        }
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

        let plan = build_sync_plan(
            &l,
            &r,
            &lm,
            &rm,
            Path::new("L"),
            Path::new("R"),
            SyncDirection::LeftToRight,
            true,
        );
        assert_eq!(plan.len(), 3);
        assert!(plan.iter().any(|i| i.kind == SyncActionKind::DeleteExtra && i.src == Path::new("R/only_r.txt")));

        let dir = std::env::temp_dir().join(format!("restem_cmp_sha_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let dl = dir.join("L");
        let dr = dir.join("R");
        fs::create_dir_all(&dl).unwrap();
        fs::create_dir_all(&dr).unwrap();
        let pl_same = dl.join("eq.txt");
        let pr_same = dr.join("eq.txt");
        let pl_diff = dl.join("ne.txt");
        let pr_diff = dr.join("ne.txt");
        fs::write(&pl_same, b"12345").unwrap();
        fs::write(&pr_same, b"12345").unwrap();
        fs::write(&pl_diff, b"AAAAA").unwrap();
        fs::write(&pr_diff, b"BBBBB").unwrap();
        let l2 = vec![
            dummy_entry(pl_same.clone(), "eq.txt", 5, 100),
            dummy_entry(pl_diff.clone(), "ne.txt", 5, 100),
        ];
        let r2 = vec![
            dummy_entry(pr_same.clone(), "eq.txt", 5, 999),
            dummy_entry(pr_diff.clone(), "ne.txt", 5, 100),
        ];
        let (cl, _) = compute_pane_comparison_with_hash(&l2, &r2, true);
        assert_eq!(cl.get(&pl_same), Some(&CompareStatus::Same));
        assert_eq!(cl.get(&pl_diff), Some(&CompareStatus::DiffContent));
        let _ = fs::remove_dir_all(&dir);
    }
}
