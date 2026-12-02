use crate::rename_engine::FsEntry;
use std::fs::OpenOptions;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimestampMode {
    FromMetadata,
    ShiftOffset,
    SetFixed,
}

pub fn parse_ymd_hms_to_unix(date: &str, time: Option<&str>) -> Option<u64> {
    let d_parts: Vec<&str> = date.trim().split(['-', ':', '.', '/']).collect();
    if d_parts.len() < 3 {
        return None;
    }
    let y: i64 = d_parts[0].parse().ok()?;
    let m: i64 = d_parts[1].parse().ok()?;
    let d: i64 = d_parts[2].parse().ok()?;
    if !(1970..=2200).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }

    let (hh, mm, ss) = if let Some(t) = time {
        let t_parts: Vec<&str> = t.trim().split([':', '-', '.']).collect();
        let h: i64 = t_parts.first().and_then(|s| s.parse().ok()).unwrap_or(12);
        let mi: i64 = t_parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        let se: i64 = t_parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
        (h.clamp(0, 23), mi.clamp(0, 59), se.clamp(0, 59))
    } else {
        (12, 0, 0)
    };

    // Howard Hinnant's civil-from-days inverse
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + (doe as i64) - 719468;

    let secs = days * 86_400 + hh * 3_600 + mm * 60 + ss;
    if secs >= 0 {
        Some(secs as u64)
    } else {
        None
    }
}

pub fn extract_entry_media_unix(entry: &FsEntry) -> Option<u64> {
    if let Some(pm) = &entry.photo_meta {
        if let Some(d) = &pm.exif_date {
            if let Some(ts) = parse_ymd_hms_to_unix(d, pm.exif_time.as_deref()) {
                return Some(ts);
            }
        }
    }
    if let Some(vi) = &entry.video_info {
        if let Some(d) = &vi.recorded_date {
            if let Some(ts) = parse_ymd_hms_to_unix(d, None) {
                return Some(ts);
            }
        }
    }
    None
}

pub fn apply_timestamp_batch(
    entries: &[&FsEntry],
    mode: TimestampMode,
    shift_minutes: i64,
    fixed_date: &str,
    fixed_time: &str,
) -> (usize, usize, Vec<String>) {
    let mut updated = 0usize;
    let mut skipped = 0usize;
    let mut errors = Vec::new();

    let fixed_unix = if mode == TimestampMode::SetFixed {
        parse_ymd_hms_to_unix(fixed_date, Some(fixed_time))
    } else {
        None
    };

    if mode == TimestampMode::SetFixed && fixed_unix.is_none() {
        return (
            0,
            entries.len(),
            vec!["Invalid date/time format (expected YYYY-MM-DD HH:MM:SS)".to_string()],
        );
    }

    for e in entries {
        if e.is_dir {
            skipped += 1;
            continue;
        }
        let target_ts = match mode {
            TimestampMode::FromMetadata => match extract_entry_media_unix(e) {
                Some(ts) => ts,
                None => {
                    skipped += 1;
                    continue;
                }
            },
            TimestampMode::ShiftOffset => {
                let shifted = (e.modified_ts as i64).saturating_add(shift_minutes * 60);
                if shifted < 0 {
                    0
                } else {
                    shifted as u64
                }
            }
            TimestampMode::SetFixed => fixed_unix.unwrap(),
        };

        let target_time: SystemTime = UNIX_EPOCH + Duration::from_secs(target_ts);
        match OpenOptions::new().write(true).open(&e.path) {
            Ok(f) => {
                if let Err(err) = f.set_modified(target_time) {
                    errors.push(format!("{}: {}", e.name, err));
                } else {
                    updated += 1;
                }
            }
            Err(err) => errors.push(format!("{}: {}", e.name, err)),
        }
    }

    (updated, skipped, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decompose_timestamp;
    use crate::photo_meta::PhotoMeta;
    use std::fs;

    #[test]
    fn test_parse_ymd_hms_roundtrip() {
        let ts = parse_ymd_hms_to_unix("2026-11-23", Some("14:25:36")).unwrap();
        let (y, m, d, hh, mm) = decompose_timestamp(ts);
        assert_eq!((y, m, d, hh, mm), (2026, 11, 23, 14, 25));
        assert_eq!(ts % 60, 36);
    }

    #[test]
    fn test_apply_timestamp_batch_file() {
        let dir = std::env::temp_dir().join(format!("restem_time_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let fp = dir.join("img.jpg");
        fs::write(&fp, b"data").unwrap();

        let entry = FsEntry {
            path: fp.clone(),
            parent_dir: dir.clone(),
            parent_name: "tmp".to_string(),
            rel_parent: ".".to_string(),
            name: "img.jpg".to_string(),
            ext_lower: "jpg".to_string(),
            is_dir: false,
            is_image: true,
            is_video: false,
            is_audio: false,
            is_hidden: false,
            depth: 0,
            size: 4,
            modified_ts: 1_700_000_000,
            photo_meta: Some(PhotoMeta {
                width: None,
                height: None,
                exif_date: Some("2025-05-01".to_string()),
                exif_time: Some("08-30-00".to_string()),
                camera: None,
                lens: None,
                iso: None,
                aperture: None,
                shutter: None,
            }),
            video_info: None,
            audio_info: None,
            doc_meta: None,
        };

        let (upd, skip, errs) =
            apply_timestamp_batch(&[&entry], TimestampMode::FromMetadata, 0, "", "");
        assert_eq!(upd, 1);
        assert_eq!(skip, 0);
        assert!(errs.is_empty());

        let mtime = fs::metadata(&fp)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert_eq!(decompose_timestamp(mtime), (2025, 5, 1, 8, 30));
        assert_eq!(mtime % 60, 0);

        let _ = fs::remove_dir_all(&dir);
    }
}
