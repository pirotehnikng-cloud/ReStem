use crate::rename_engine::FsEntry;
use crate::scanner;
use eframe::egui;
use regex::{Regex, RegexBuilder};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

#[derive(Clone, Debug)]
pub struct SearchQuery {
    pub root_dir: PathBuf,
    pub name_pattern: String,
    pub use_regex: bool,
    pub content_query: String,
    pub min_size_kb: Option<u64>,
    pub max_size_kb: Option<u64>,
    pub hide_system_hidden: bool,
    pub use_external_mediainfo: bool,
}

pub enum SearchMsg {
    Progress {
        scanned: usize,
        found: usize,
        current: String,
    },
    Done {
        results: Vec<FsEntry>,
        cancelled: bool,
    },
}

pub struct SearchJob {
    pub rx: mpsc::Receiver<SearchMsg>,
    pub cancel: Arc<AtomicBool>,
    pub scanned: usize,
    pub found: usize,
    pub current: String,
}

fn wildcard_match_single(name_chars: &[char], pat_chars: &[char]) -> bool {
    let mut ni = 0usize;
    let mut pi = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_ni = 0usize;

    while ni < name_chars.len() {
        if pi < pat_chars.len() && (pat_chars[pi] == '?' || pat_chars[pi] == name_chars[ni]) {
            ni += 1;
            pi += 1;
        } else if pi < pat_chars.len() && pat_chars[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_ni = ni;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ni += 1;
            ni = star_ni;
        } else {
            return false;
        }
    }

    while pi < pat_chars.len() && pat_chars[pi] == '*' {
        pi += 1;
    }

    pi == pat_chars.len()
}

pub fn wildcard_matches(name: &str, pattern: &str) -> bool {
    let trimmed = pattern.trim();
    if trimmed.is_empty() || trimmed == "*" || trimmed == "*.*" {
        return true;
    }
    let name_lower: Vec<char> = name.to_lowercase().chars().collect();
    for raw_part in trimmed.split([';', ',']) {
        let p = raw_part.trim().to_lowercase();
        if p.is_empty() {
            continue;
        }
        let pat_chars: Vec<char> = if p.contains('*') || p.contains('?') {
            p.chars().collect()
        } else {
            format!("*{}*", p).chars().collect()
        };
        if wildcard_match_single(&name_lower, &pat_chars) {
            return true;
        }
    }
    false
}

fn file_contains_text(path: &Path, needle_lower: &str) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut buf = Vec::with_capacity(262_144);
    if file.take(262_144).read_to_end(&mut buf).is_err() {
        return false;
    }
    let text = String::from_utf8_lossy(&buf).to_lowercase();
    text.contains(needle_lower)
}

fn walk_search(
    root: &Path,
    dir: &Path,
    depth: usize,
    query: &SearchQuery,
    regex_opt: Option<&Regex>,
    content_lower: Option<&str>,
    cancel: &AtomicBool,
    scanned: &mut usize,
    results: &mut Vec<FsEntry>,
    on_progress: &mut dyn FnMut(usize, usize, &str),
) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };

    for entry in rd.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return true;
        }
        let path = entry.path();
        let meta = entry.metadata().ok();
        if query.hide_system_hidden && scanner::is_entry_hidden(&path, meta.as_ref()) {
            continue;
        }

        let is_dir = meta
            .as_ref()
            .map(|m| m.is_dir())
            .unwrap_or_else(|| path.is_dir());
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        *scanned += 1;
        on_progress(*scanned, results.len(), &name);

        let name_ok = if let Some(re) = regex_opt {
            re.is_match(&name)
        } else {
            wildcard_matches(&name, &query.name_pattern)
        };

        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let size_ok = if is_dir {
            query.min_size_kb.is_none()
                && query.max_size_kb.is_none()
                && content_lower.is_none()
        } else {
            let kb = size / 1024;
            let min_ok = query.min_size_kb.map_or(true, |mn| kb >= mn);
            let max_ok = query.max_size_kb.map_or(true, |mx| kb <= mx);
            min_ok && max_ok
        };

        if name_ok && size_ok {
            let content_ok = if let Some(cl) = content_lower {
                !is_dir && file_contains_text(&path, cl)
            } else {
                true
            };
            if content_ok {
                if let Some(fs_entry) = scanner::build_fs_entry(
                    root,
                    &path,
                    depth,
                    meta.as_ref(),
                    query.use_external_mediainfo,
                ) {
                    results.push(fs_entry);
                }
            }
        }

        if is_dir {
            if walk_search(
                root,
                &path,
                depth + 1,
                query,
                regex_opt,
                content_lower,
                cancel,
                scanned,
                results,
                on_progress,
            ) {
                return true;
            }
        }
    }

    false
}

pub fn search_sync(
    query: &SearchQuery,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(usize, usize, &str),
) -> (Vec<FsEntry>, bool) {
    let regex_opt = if query.use_regex && !query.name_pattern.trim().is_empty() {
        RegexBuilder::new(query.name_pattern.trim())
            .case_insensitive(true)
            .build()
            .ok()
    } else {
        None
    };

    let content_clean = query.content_query.trim().to_lowercase();
    let content_opt = if content_clean.is_empty() {
        None
    } else {
        Some(content_clean.as_str())
    };

    let mut scanned = 0usize;
    let mut results = Vec::new();
    let cancelled = walk_search(
        &query.root_dir,
        &query.root_dir,
        0,
        query,
        regex_opt.as_ref(),
        content_opt,
        cancel,
        &mut scanned,
        &mut results,
        &mut on_progress,
    );

    (results, cancelled)
}

pub fn start_search_job(query: SearchQuery, ctx: egui::Context) -> SearchJob {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    std::thread::spawn(move || {
        let (results, cancelled) = search_sync(&query, &cancel_worker, |scanned, found, cur| {
            if scanned <= 10 || scanned % 16 == 0 {
                let _ = tx.send(SearchMsg::Progress {
                    scanned,
                    found,
                    current: cur.to_string(),
                });
                ctx.request_repaint();
            }
        });
        let _ = tx.send(SearchMsg::Done { results, cancelled });
        ctx.request_repaint();
    });

    SearchJob {
        rx,
        cancel,
        scanned: 0,
        found: 0,
        current: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wildcard_matches() {
        assert!(wildcard_matches("photo_2026.JPG", "*.jpg"));
        assert!(wildcard_matches("report.pdf", "*.doc; *.pdf"));
        assert!(wildcard_matches("clip_01.mkv", "clip_??.*"));
        assert!(!wildcard_matches("notes.txt", "*.jpg;*.png"));
    }

    #[test]
    fn test_search_sync() {
        let dir = std::env::temp_dir().join(format!("restem_search_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let sub = dir.join("nested");
        fs::create_dir_all(&sub).unwrap();
        fs::write(dir.join("a.txt"), b"alpha beta").unwrap();
        fs::write(sub.join("b.log"), b"nothing here").unwrap();
        fs::write(sub.join("target.txt"), b"needle inside text").unwrap();

        let q = SearchQuery {
            root_dir: dir.clone(),
            name_pattern: "*.txt".to_string(),
            use_regex: false,
            content_query: "needle".to_string(),
            min_size_kb: None,
            max_size_kb: None,
            hide_system_hidden: true,
            use_external_mediainfo: false,
        };
        let cancel = AtomicBool::new(false);
        let (res, canc) = search_sync(&q, &cancel, |_, _, _| {});
        assert!(!canc);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].name, "target.txt");

        let _ = fs::remove_dir_all(&dir);
    }
}
