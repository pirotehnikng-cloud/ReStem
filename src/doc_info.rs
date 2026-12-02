use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocMeta {
    pub title: Option<String>,
    pub author: Option<String>,
    pub pages: Option<u32>,
}

pub fn is_doc_ext(ext_lower: &str) -> bool {
    matches!(ext_lower, "pdf" | "docx" | "txt" | "md")
}

pub fn stable_id_hex(path: &Path, size: u64, modified_ts: u64) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    let prime: u64 = 0x100000001b3;
    for b in path.to_string_lossy().as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(prime);
    }
    for b in size.to_le_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(prime);
    }
    for b in modified_ts.to_le_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(prime);
    }
    format!("{:016x}", hash)
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .trim()
        .to_string()
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open_exact = format!("<{}>", tag);
    let open_prefix = format!("<{} ", tag);
    let close = format!("</{}>", tag);

    let start_pos = if let Some(p) = xml.find(&open_exact) {
        p + open_exact.len()
    } else if let Some(p) = xml.find(&open_prefix) {
        let rest = &xml[p..];
        let gt = rest.find('>')?;
        p + gt + 1
    } else {
        return None;
    };

    let end_rel = xml[start_pos..].find(&close)?;
    let val = unescape_xml(&xml[start_pos..start_pos + end_rel]);
    if val.is_empty() {
        None
    } else {
        Some(val)
    }
}

fn extract_docx_meta(path: &Path) -> Option<DocMeta> {
    let file = File::open(path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let mut meta = DocMeta::default();

    if let Ok(mut core) = archive.by_name("docProps/core.xml") {
        let mut xml = String::new();
        if core.read_to_string(&mut xml).is_ok() {
            meta.title = extract_xml_tag(&xml, "dc:title");
            meta.author = extract_xml_tag(&xml, "dc:creator");
        }
    }

    if let Ok(mut app) = archive.by_name("docProps/app.xml") {
        let mut xml = String::new();
        if app.read_to_string(&mut xml).is_ok() {
            if let Some(p) = extract_xml_tag(&xml, "Pages") {
                meta.pages = p.parse::<u32>().ok();
            }
        }
    }

    Some(meta)
}

fn decode_pdf_hex_string(hex_bytes: &[u8]) -> Option<String> {
    let clean: Vec<u8> = hex_bytes
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.len() < 2 {
        return None;
    }
    let mut bytes = Vec::with_capacity(clean.len() / 2);
    for pair in clean.chunks(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = if pair.len() == 2 {
            (pair[1] as char).to_digit(16)?
        } else {
            0
        };
        bytes.push(((hi << 4) | lo) as u8);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&u16s).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    } else {
        let s = String::from_utf8_lossy(&bytes).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

fn decode_pdf_paren_string(raw: &[u8]) -> Option<String> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    let mut depth = 1usize;
    while i < raw.len() {
        let b = raw[i];
        if b == b'\\' && i + 1 < raw.len() {
            i += 1;
            match raw[i] {
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'(' => out.push(b'('),
                b')' => out.push(b')'),
                b'\\' => out.push(b'\\'),
                c if (b'0'..=b'7').contains(&c) => {
                    let mut val = (c - b'0') as u8;
                    for _ in 0..2 {
                        if i + 1 < raw.len() && (b'0'..=b'7').contains(&raw[i + 1]) {
                            i += 1;
                            val = val.wrapping_mul(8).wrapping_add(raw[i] - b'0');
                        } else {
                            break;
                        }
                    }
                    out.push(val);
                }
                other => out.push(other),
            }
        } else if b == b'(' {
            depth += 1;
            out.push(b);
        } else if b == b')' {
            depth -= 1;
            if depth == 0 {
                break;
            }
            out.push(b);
        } else {
            out.push(b);
        }
        i += 1;
    }

    if out.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = out[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&u16s).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    } else {
        let s = String::from_utf8_lossy(&out).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

fn find_pdf_key_value(data: &[u8], key: &[u8]) -> Option<String> {
    let mut pos = 0;
    while let Some(rel) = data[pos..].windows(key.len()).position(|w| w == key) {
        let after = pos + rel + key.len();
        pos = after;
        let mut idx = after;
        while idx < data.len() && data[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= data.len() {
            break;
        }
        if data[idx] == b'(' {
            if let Some(val) = decode_pdf_paren_string(&data[idx + 1..]) {
                return Some(val);
            }
        } else if data[idx] == b'<' && (idx + 1 >= data.len() || data[idx + 1] != b'<') {
            if let Some(end_rel) = data[idx + 1..].iter().position(|&b| b == b'>') {
                if let Some(val) = decode_pdf_hex_string(&data[idx + 1..idx + 1 + end_rel]) {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn find_pdf_page_count(data: &[u8]) -> Option<u32> {
    let mut max_count: Option<u32> = None;
    let needle = b"/Count";
    let mut pos = 0;
    while let Some(rel) = data[pos..].windows(needle.len()).position(|w| w == needle) {
        let mut idx = pos + rel + needle.len();
        pos = idx;
        while idx < data.len() && data[idx].is_ascii_whitespace() {
            idx += 1;
        }
        let start = idx;
        while idx < data.len() && data[idx].is_ascii_digit() {
            idx += 1;
        }
        if idx > start {
            if let Ok(s) = std::str::from_utf8(&data[start..idx]) {
                if let Ok(n) = s.parse::<u32>() {
                    if n > 0 {
                        max_count = Some(max_count.map_or(n, |m| m.max(n)));
                    }
                }
            }
        }
    }
    max_count
}

fn extract_pdf_meta(path: &Path) -> Option<DocMeta> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let chunk_size = 131_072u64;

    let mut buf = Vec::new();
    if len <= chunk_size * 2 {
        file.read_to_end(&mut buf).ok()?;
    } else {
        let mut head = vec![0u8; chunk_size as usize];
        file.read_exact(&mut head).ok()?;
        let mut tail = vec![0u8; chunk_size as usize];
        file.seek(SeekFrom::End(-(chunk_size as i64))).ok()?;
        file.read_exact(&mut tail).ok()?;
        buf.extend_from_slice(&head);
        buf.extend_from_slice(&tail);
    }

    let title = find_pdf_key_value(&buf, b"/Title");
    let author = find_pdf_key_value(&buf, b"/Author");
    let pages = find_pdf_page_count(&buf);

    Some(DocMeta {
        title,
        author,
        pages,
    })
}

fn extract_text_meta(path: &Path) -> Option<DocMeta> {
    let file = File::open(path).ok()?;
    let mut buf = Vec::with_capacity(2048);
    file.take(2048).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let first_line = text
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(60).collect::<String>());
    Some(DocMeta {
        title: first_line,
        author: None,
        pages: None,
    })
}

pub fn extract_doc_meta(path: &Path, ext_lower: &str) -> Option<DocMeta> {
    match ext_lower {
        "pdf" => extract_pdf_meta(path),
        "docx" => extract_docx_meta(path),
        "txt" | "md" => extract_text_meta(path),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_stable_id_and_txt_meta() {
        let dir = std::env::temp_dir().join(format!("restem_doc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let md = dir.join("note.md");
        fs::write(&md, "# Meeting Notes\nAction items...\n").unwrap();
        let meta = extract_doc_meta(&md, "md").unwrap();
        assert_eq!(meta.title.as_deref(), Some("Meeting Notes"));

        let id1 = stable_id_hex(&md, 32, 1_700_000_000);
        let id2 = stable_id_hex(&md, 32, 1_700_000_000);
        assert_eq!(id1.len(), 16);
        assert_eq!(id1, id2);

        // Synthetic PDF
        let pdf = dir.join("sample.pdf");
        fs::write(
            &pdf,
            b"%PDF-1.4\n1 0 obj\n<< /Type /Pages /Count 12 >>\nendobj\n2 0 obj\n<< /Title (Quarterly Report) /Author (Alice) >>\nendobj\n",
        )
        .unwrap();
        let pdf_meta = extract_doc_meta(&pdf, "pdf").unwrap();
        assert_eq!(pdf_meta.title.as_deref(), Some("Quarterly Report"));
        assert_eq!(pdf_meta.author.as_deref(), Some("Alice"));
        assert_eq!(pdf_meta.pages, Some(12));

        // Synthetic DOCX
        let docx = dir.join("doc.docx");
        {
            let f = File::create(&docx).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("docProps/core.xml", opts).unwrap();
            zw.write_all(b"<cp:coreProperties><dc:title>Contract</dc:title><dc:creator>Bob</dc:creator></cp:coreProperties>").unwrap();
            zw.start_file("docProps/app.xml", opts).unwrap();
            zw.write_all(b"<Properties><Pages>5</Pages></Properties>").unwrap();
            zw.finish().unwrap();
        }
        let docx_meta = extract_doc_meta(&docx, "docx").unwrap();
        assert_eq!(docx_meta.title.as_deref(), Some("Contract"));
        assert_eq!(docx_meta.author.as_deref(), Some("Bob"));
        assert_eq!(docx_meta.pages, Some(5));

        let _ = fs::remove_dir_all(&dir);
    }
}
