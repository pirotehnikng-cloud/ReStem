use eframe::egui;
use image::imageops::FilterType;
use image::ImageFormat;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

#[derive(Clone, Debug)]
pub struct SimilarPhotoGroup {
    pub paths: Vec<PathBuf>,
    pub min_similarity_pct: u8,
}

pub enum SimScanMsg {
    Progress { done: usize, total: usize },
    Done(Vec<SimilarPhotoGroup>),
}

pub struct SimScanJob {
    pub rx: mpsc::Receiver<SimScanMsg>,
    pub cancel: Arc<AtomicBool>,
    pub done: usize,
    pub total: usize,
}

pub fn compute_dhash(path: &Path) -> Option<u64> {
    let img = image::open(path).ok()?;
    let gray = img.resize_exact(9, 8, FilterType::Triangle).to_luma8();
    let mut hash = 0u64;
    let mut bit = 0u32;
    for y in 0..8u32 {
        for x in 0..8u32 {
            let left = gray.get_pixel(x, y)[0];
            let right = gray.get_pixel(x + 1, y)[0];
            if left > right {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    Some(hash)
}

pub fn hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

pub fn similarity_pct(a: u64, b: u64) -> u8 {
    let dist = hamming_distance(a, b);
    (((64 - dist) as f32 / 64.0) * 100.0).round() as u8
}

pub fn find_similar_photos_bg(
    paths: Vec<PathBuf>,
    min_similarity_pct: u8,
    cancel: Arc<AtomicBool>,
    mut on_progress: impl FnMut(usize, usize),
) -> Vec<SimilarPhotoGroup> {
    let total = paths.len();
    let mut hashes: Vec<(PathBuf, u64)> = Vec::with_capacity(total);
    for (idx, p) in paths.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        on_progress(idx + 1, total);
        if let Some(h) = compute_dhash(&p) {
            hashes.push((p, h));
        }
    }

    let n = hashes.len();
    if n < 2 {
        return Vec::new();
    }

    let mut parent: Vec<usize> = (0..n).collect();
    fn find_root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }

    let mut min_sim_map: HashMap<usize, u8> = HashMap::new();
    for i in 0..n {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        for j in (i + 1)..n {
            let sim = similarity_pct(hashes[i].1, hashes[j].1);
            if sim >= min_similarity_pct {
                let ri = find_root(&mut parent, i);
                let rj = find_root(&mut parent, j);
                if ri != rj {
                    parent[rj] = ri;
                }
                let root = find_root(&mut parent, i);
                let prev = min_sim_map.get(&root).copied().unwrap_or(100);
                min_sim_map.insert(root, prev.min(sim));
            }
        }
    }

    let mut clusters: HashMap<usize, Vec<PathBuf>> = HashMap::new();
    for i in 0..n {
        let r = find_root(&mut parent, i);
        clusters.entry(r).or_default().push(hashes[i].0.clone());
    }

    let mut groups: Vec<SimilarPhotoGroup> = clusters
        .into_iter()
        .filter(|(_, list)| list.len() >= 2)
        .map(|(r, mut list)| {
            list.sort();
            SimilarPhotoGroup {
                paths: list,
                min_similarity_pct: min_sim_map.get(&r).copied().unwrap_or(min_similarity_pct),
            }
        })
        .collect();

    groups.sort_by(|a, b| b.paths.len().cmp(&a.paths.len()));
    groups
}

pub fn start_sim_photo_scan(
    paths: Vec<PathBuf>,
    min_similarity_pct: u8,
    ctx: egui::Context,
) -> SimScanJob {
    let total = paths.len();
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    std::thread::spawn(move || {
        let groups =
            find_similar_photos_bg(paths, min_similarity_pct, cancel_worker, |done, tot| {
                if done == 1 || done == tot || done % 3 == 0 {
                    let _ = tx.send(SimScanMsg::Progress { done, total: tot });
                    ctx.request_repaint();
                }
            });
        let _ = tx.send(SimScanMsg::Done(groups));
        ctx.request_repaint();
    });

    SimScanJob {
        rx,
        cancel,
        done: 0,
        total,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImgConvertFormat {
    Keep,
    Jpg,
    Png,
    Webp,
    Bmp,
}

impl ImgConvertFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ImgConvertFormat::Keep => "",
            ImgConvertFormat::Jpg => "jpg",
            ImgConvertFormat::Png => "png",
            ImgConvertFormat::Webp => "webp",
            ImgConvertFormat::Bmp => "bmp",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImgConvertOptions {
    pub format: ImgConvertFormat,
    pub max_dim: u32,
    pub jpeg_quality: u8,
    pub auto_orient: bool,
    pub out_subfolder: String,
}

impl Default for ImgConvertOptions {
    fn default() -> Self {
        Self {
            format: ImgConvertFormat::Jpg,
            max_dim: 0,
            jpeg_quality: 88,
            auto_orient: true,
            out_subfolder: "converted".to_string(),
        }
    }
}

pub enum ImgConvertMsg {
    Progress {
        done: usize,
        total: usize,
        current: String,
    },
    Done {
        succeeded: usize,
        errors: Vec<String>,
        cancelled: bool,
    },
}

pub struct ImgConvertJob {
    pub rx: mpsc::Receiver<ImgConvertMsg>,
    pub cancel: Arc<AtomicBool>,
    pub done: usize,
    pub total: usize,
    pub current: String,
}

pub fn read_jpeg_exif_orientation(path: &Path) -> Option<u16> {
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; 64 * 1024];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    if buf.len() < 4 || buf[0] != 0xFF || buf[1] != 0xD8 {
        return None;
    }
    let mut pos = 2usize;
    while pos + 4 <= buf.len() {
        if buf[pos] != 0xFF {
            break;
        }
        let marker = buf[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let seg_len = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]) as usize;
        if seg_len < 2 || pos + 2 + seg_len > buf.len() {
            break;
        }
        if marker == 0xE1 && seg_len >= 14 {
            let seg = &buf[pos + 4..pos + 2 + seg_len];
            if seg.starts_with(b"Exif\0\0") {
                let tiff = &seg[6..];
                if tiff.len() < 8 {
                    return None;
                }
                let le = match &tiff[0..2] {
                    b"II" => true,
                    b"MM" => false,
                    _ => return None,
                };
                let r16 = |o: usize| -> Option<u16> {
                    let b = tiff.get(o..o + 2)?;
                    Some(if le {
                        u16::from_le_bytes([b[0], b[1]])
                    } else {
                        u16::from_be_bytes([b[0], b[1]])
                    })
                };
                let r32 = |o: usize| -> Option<u32> {
                    let b = tiff.get(o..o + 4)?;
                    Some(if le {
                        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
                    } else {
                        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
                    })
                };
                let ifd0 = r32(4)? as usize;
                let entries = r16(ifd0)? as usize;
                for i in 0..entries.min(128) {
                    let eo = ifd0 + 2 + i * 12;
                    if r16(eo) == Some(0x0112) {
                        return r16(eo + 8);
                    }
                }
            }
        }
        pos += 2 + seg_len;
    }
    None
}

pub fn convert_image_file(src: &Path, opts: &ImgConvertOptions) -> Result<PathBuf, String> {
    let mut img = image::open(src).map_err(|e| format!("{}: {}", src.display(), e))?;

    if opts.auto_orient {
        if let Some(orient) = read_jpeg_exif_orientation(src) {
            img = match orient {
                2 => img.fliph(),
                3 => img.rotate180(),
                4 => img.flipv(),
                5 => img.rotate90().fliph(),
                6 => img.rotate90(),
                7 => img.rotate270().fliph(),
                8 => img.rotate270(),
                _ => img,
            };
        }
    }

    if opts.max_dim > 0 && (img.width() > opts.max_dim || img.height() > opts.max_dim) {
        img = img.resize(opts.max_dim, opts.max_dim, FilterType::Lanczos3);
    }

    let src_ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let target_ext = match opts.format {
        ImgConvertFormat::Keep => {
            if src_ext.is_empty() { "png" } else { src_ext.as_str() }
        }
        other => other.ext(),
    };

    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let out_dir = if opts.out_subfolder.trim().is_empty() {
        parent.to_path_buf()
    } else {
        parent.join(opts.out_subfolder.trim())
    };
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;

    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".to_string());
    let mut out_path = out_dir.join(format!("{}.{}", stem, target_ext));
    if out_path == src {
        out_path = out_dir.join(format!("{}_conv.{}", stem, target_ext));
    }

    match target_ext {
        "jpg" | "jpeg" => {
            let f = File::create(&out_path).map_err(|e| e.to_string())?;
            let mut bw = BufWriter::new(f);
            let rgb = img.to_rgb8();
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut bw,
                opts.jpeg_quality.clamp(10, 100),
            );
            image::DynamicImage::ImageRgb8(rgb)
                .write_with_encoder(enc)
                .map_err(|e| e.to_string())?;
        }
        "png" => img.save_with_format(&out_path, ImageFormat::Png).map_err(|e| e.to_string())?,
        "webp" => img.save_with_format(&out_path, ImageFormat::WebP).map_err(|e| e.to_string())?,
        "bmp" => img.save_with_format(&out_path, ImageFormat::Bmp).map_err(|e| e.to_string())?,
        _ => img.save(&out_path).map_err(|e| e.to_string())?,
    }

    Ok(out_path)
}

pub fn start_img_convert_job(
    files: Vec<PathBuf>,
    opts: ImgConvertOptions,
    ctx: egui::Context,
) -> ImgConvertJob {
    let total = files.len();
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    std::thread::spawn(move || {
        let mut succeeded = 0usize;
        let mut errors = Vec::new();
        let mut cancelled = false;
        for (idx, p) in files.into_iter().enumerate() {
            if cancel_worker.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let _ = tx.send(ImgConvertMsg::Progress {
                done: idx + 1,
                total,
                current: name,
            });
            ctx.request_repaint();
            match convert_image_file(&p, &opts) {
                Ok(_) => succeeded += 1,
                Err(e) => errors.push(e),
            }
        }
        let _ = tx.send(ImgConvertMsg::Done {
            succeeded,
            errors,
            cancelled,
        });
        ctx.request_repaint();
    });

    ImgConvertJob {
        rx,
        cancel,
        done: 0,
        total,
        current: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn test_dhash_similarity_and_convert() {
        let dir = std::env::temp_dir().join(format!("restem_imgops_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut img = RgbImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                img.put_pixel(x, y, Rgb([(x * 4) as u8, (y * 4) as u8, 120]));
            }
        }
        let p1 = dir.join("a.png");
        let p2 = dir.join("b.png");
        img.save(&p1).unwrap();
        let resized = image::DynamicImage::ImageRgb8(img).resize_exact(32, 32, FilterType::Triangle);
        resized.save(&p2).unwrap();

        let h1 = compute_dhash(&p1).unwrap();
        let h2 = compute_dhash(&p2).unwrap();
        assert!(similarity_pct(h1, h2) >= 90);

        let opts = ImgConvertOptions {
            format: ImgConvertFormat::Jpg,
            max_dim: 32,
            jpeg_quality: 85,
            auto_orient: false,
            out_subfolder: "out".to_string(),
        };
        let out_jpg = convert_image_file(&p1, &opts).unwrap();
        assert!(out_jpg.exists());
        assert_eq!(image::image_dimensions(&out_jpg).unwrap(), (32, 32));

        let _ = fs::remove_dir_all(&dir);
    }
}
