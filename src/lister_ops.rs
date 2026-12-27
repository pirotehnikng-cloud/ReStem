use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListerEncoding {
    Utf8,
    Win1251,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListerMode {
    Text,
    Hex,
    Diff,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Added,
    Removed,
    Changed,
}

#[derive(Clone, Debug)]
pub struct DiffRow {
    pub kind: DiffKind,
    pub left_line_no: Option<usize>,
    pub left_text: String,
    pub right_line_no: Option<usize>,
    pub right_text: String,
}

const CP1251_HIGH: [char; 128] = [
    '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}', '\u{040B}', '\u{040F}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{FFFD}', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}',
    '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}',
    '\u{0401}', '\u{00A9}', '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}',
    '\u{00B0}', '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
    '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
    '\u{0418}', '\u{0419}', '\u{041A}', '\u{041B}', '\u{041C}', '\u{041D}', '\u{041E}', '\u{041F}',
    '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
    '\u{0428}', '\u{0429}', '\u{042A}', '\u{042B}', '\u{042C}', '\u{042D}', '\u{042E}', '\u{042F}',
    '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
    '\u{0438}', '\u{0439}', '\u{043A}', '\u{043B}', '\u{043C}', '\u{043D}', '\u{043E}', '\u{043F}',
    '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
    '\u{0448}', '\u{0449}', '\u{044A}', '\u{044B}', '\u{044C}', '\u{044D}', '\u{044E}', '\u{044F}',
];

pub fn decode_windows_1251(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(CP1251_HIGH[(b - 0x80) as usize]);
        }
    }
    out
}

pub fn decode_bytes(bytes: &[u8], enc: ListerEncoding) -> String {
    match enc {
        ListerEncoding::Utf8 => String::from_utf8_lossy(bytes).to_string(),
        ListerEncoding::Win1251 => decode_windows_1251(bytes),
    }
}

pub fn load_file_head_bytes(path: &Path, max_bytes: usize) -> Result<(Vec<u8>, u64, bool), String> {
    let mut file = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let total_size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut buf = Vec::with_capacity(max_bytes.min(total_size as usize));
    let mut chunk = (&mut file).take(max_bytes as u64);
    chunk
        .read_to_end(&mut buf)
        .map_err(|e| format!("{}: {}", path.display(), e))?;
    let truncated = total_size > buf.len() as u64;
    Ok((buf, total_size, truncated))
}

pub fn format_hex_dump(bytes: &[u8], max_bytes: usize) -> String {
    let slice = &bytes[..bytes.len().min(max_bytes)];
    let mut out = String::new();
    for (row_idx, chunk) in slice.chunks(16).enumerate() {
        let offset = row_idx * 16;
        out.push_str(&format!("{:08X}  ", offset));
        for i in 0..16 {
            if i == 8 {
                out.push(' ');
            }
            if let Some(&b) = chunk.get(i) {
                out.push_str(&format!("{:02X} ", b));
            } else {
                out.push_str("   ");
            }
        }
        out.push_str(" |");
        for &b in chunk {
            if (0x20..=0x7E).contains(&b) {
                out.push(b as char);
            } else {
                out.push('.');
            }
        }
        out.push_str("|\n");
    }
    out
}

pub fn compute_line_diff(left: &str, right: &str) -> Vec<DiffRow> {
    let l_lines: Vec<&str> = left.lines().take(2500).collect();
    let r_lines: Vec<&str> = right.lines().take(2500).collect();
    let n = l_lines.len();
    let m = r_lines.len();

    // Trim common prefix and suffix for O(D) speed on large mostly-matching files
    let mut pref = 0usize;
    while pref < n && pref < m && l_lines[pref] == r_lines[pref] {
        pref += 1;
    }
    let mut suff = 0usize;
    while suff < (n - pref) && suff < (m - pref) && l_lines[n - 1 - suff] == r_lines[m - 1 - suff]
    {
        suff += 1;
    }

    let mut rows = Vec::with_capacity(n.max(m));
    for i in 0..pref {
        rows.push(DiffRow {
            kind: DiffKind::Same,
            left_line_no: Some(i + 1),
            left_text: l_lines[i].to_string(),
            right_line_no: Some(i + 1),
            right_text: r_lines[i].to_string(),
        });
    }

    let mid_l = &l_lines[pref..n - suff];
    let mid_r = &r_lines[pref..m - suff];
    let ml = mid_l.len();
    let mr = mid_r.len();

    if ml * mr <= 400_000 {
        let mut dp = vec![vec![0u32; mr + 1]; ml + 1];
        for i in (0..ml).rev() {
            for j in (0..mr).rev() {
                dp[i][j] = if mid_l[i] == mid_r[j] {
                    dp[i + 1][j + 1] + 1
                } else {
                    dp[i + 1][j].max(dp[i][j + 1])
                };
            }
        }

        let mut i = 0usize;
        let mut j = 0usize;
        while i < ml || j < mr {
            if i < ml && j < mr && mid_l[i] == mid_r[j] {
                rows.push(DiffRow {
                    kind: DiffKind::Same,
                    left_line_no: Some(pref + i + 1),
                    left_text: mid_l[i].to_string(),
                    right_line_no: Some(pref + j + 1),
                    right_text: mid_r[j].to_string(),
                });
                i += 1;
                j += 1;
            } else if i < ml && j < mr && dp[i + 1][j] == dp[i][j + 1] {
                rows.push(DiffRow {
                    kind: DiffKind::Changed,
                    left_line_no: Some(pref + i + 1),
                    left_text: mid_l[i].to_string(),
                    right_line_no: Some(pref + j + 1),
                    right_text: mid_r[j].to_string(),
                });
                i += 1;
                j += 1;
            } else if j < mr && (i == ml || dp[i][j + 1] >= dp[i + 1][j]) {
                rows.push(DiffRow {
                    kind: DiffKind::Added,
                    left_line_no: None,
                    left_text: String::new(),
                    right_line_no: Some(pref + j + 1),
                    right_text: mid_r[j].to_string(),
                });
                j += 1;
            } else {
                rows.push(DiffRow {
                    kind: DiffKind::Removed,
                    left_line_no: Some(pref + i + 1),
                    left_text: mid_l[i].to_string(),
                    right_line_no: None,
                    right_text: String::new(),
                });
                i += 1;
            }
        }
    } else {
        // Fallback linear pairing if middle diff block is huge
        let max_m = ml.max(mr);
        for k in 0..max_m {
            match (mid_l.get(k), mid_r.get(k)) {
                (Some(l), Some(r)) => rows.push(DiffRow {
                    kind: if l == r { DiffKind::Same } else { DiffKind::Changed },
                    left_line_no: Some(pref + k + 1),
                    left_text: (*l).to_string(),
                    right_line_no: Some(pref + k + 1),
                    right_text: (*r).to_string(),
                }),
                (Some(l), None) => rows.push(DiffRow {
                    kind: DiffKind::Removed,
                    left_line_no: Some(pref + k + 1),
                    left_text: (*l).to_string(),
                    right_line_no: None,
                    right_text: String::new(),
                }),
                (None, Some(r)) => rows.push(DiffRow {
                    kind: DiffKind::Added,
                    left_line_no: None,
                    left_text: String::new(),
                    right_line_no: Some(pref + k + 1),
                    right_text: (*r).to_string(),
                }),
                (None, None) => {}
            }
        }
    }

    for k in 0..suff {
        let li = n - suff + k;
        let ri = m - suff + k;
        rows.push(DiffRow {
            kind: DiffKind::Same,
            left_line_no: Some(li + 1),
            left_text: l_lines[li].to_string(),
            right_line_no: Some(ri + 1),
            right_text: r_lines[ri].to_string(),
        });
    }

    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntaxTokenKind {
    Normal,
    Keyword,
    String,
    Comment,
    Number,
    Key,
}

pub fn is_syntax_highlight_ext(ext_lower: &str) -> bool {
    matches!(
        ext_lower,
        "json"
            | "rs"
            | "py"
            | "js"
            | "ts"
            | "jsx"
            | "tsx"
            | "xml"
            | "html"
            | "htm"
            | "md"
            | "ini"
            | "toml"
            | "yml"
            | "yaml"
            | "bat"
            | "cmd"
            | "sh"
            | "ps1"
            | "css"
    )
}

fn is_keyword_for_ext(word: &str, ext_lower: &str) -> bool {
    match ext_lower {
        "json" => matches!(word, "true" | "false" | "null"),
        "toml" | "yml" | "yaml" | "ini" => {
            matches!(word, "true" | "false" | "null" | "yes" | "no" | "on" | "off")
        }
        "rs" => matches!(
            word,
            "fn" | "let"
                | "mut"
                | "pub"
                | "struct"
                | "enum"
                | "impl"
                | "trait"
                | "use"
                | "mod"
                | "match"
                | "if"
                | "else"
                | "for"
                | "while"
                | "loop"
                | "return"
                | "true"
                | "false"
                | "Some"
                | "None"
                | "Ok"
                | "Err"
                | "self"
                | "Self"
                | "where"
                | "async"
                | "await"
                | "const"
                | "static"
                | "type"
        ),
        "py" => matches!(
            word,
            "def" | "class"
                | "import"
                | "from"
                | "as"
                | "if"
                | "elif"
                | "else"
                | "for"
                | "while"
                | "return"
                | "yield"
                | "try"
                | "except"
                | "with"
                | "True"
                | "False"
                | "None"
                | "and"
                | "or"
                | "not"
                | "in"
                | "is"
                | "async"
                | "await"
        ),
        "js" | "ts" | "jsx" | "tsx" => matches!(
            word,
            "function"
                | "const"
                | "let"
                | "var"
                | "import"
                | "export"
                | "from"
                | "if"
                | "else"
                | "for"
                | "while"
                | "return"
                | "class"
                | "interface"
                | "type"
                | "async"
                | "await"
                | "true"
                | "false"
                | "null"
                | "undefined"
                | "new"
        ),
        _ => matches!(
            word,
            "if" | "else"
                | "then"
                | "fi"
                | "for"
                | "do"
                | "done"
                | "while"
                | "function"
                | "echo"
                | "set"
                | "true"
                | "false"
                | "return"
                | "exit"
        ),
    }
}

/// Lightweight per-line syntax tokenizer for Lister (`F3`) and Quick View (`Ctrl+Q`).
pub fn highlight_line(line: &str, ext_lower: &str) -> Vec<(SyntaxTokenKind, String)> {
    let trimmed = line.trim_start();
    if ext_lower == "md" && trimmed.starts_with('#') {
        return vec![(SyntaxTokenKind::Keyword, line.to_string())];
    }
    if matches!(ext_lower, "ini" | "toml") && trimmed.starts_with('[') && trimmed.ends_with(']') {
        return vec![(SyntaxTokenKind::Key, line.to_string())];
    }
    if matches!(ext_lower, "bat" | "cmd")
        && (trimmed.to_ascii_lowercase().starts_with("rem ") || trimmed.starts_with("::"))
    {
        return vec![(SyntaxTokenKind::Comment, line.to_string())];
    }
    if matches!(ext_lower, "py" | "sh" | "ps1" | "toml" | "yml" | "yaml")
        && trimmed.starts_with('#')
    {
        return vec![(SyntaxTokenKind::Comment, line.to_string())];
    }
    if ext_lower == "ini" && trimmed.starts_with(';') {
        return vec![(SyntaxTokenKind::Comment, line.to_string())];
    }

    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<(SyntaxTokenKind, String)> = Vec::new();
    let mut i = 0usize;
    let n = chars.len();

    let push_tok = |out: &mut Vec<(SyntaxTokenKind, String)>, kind: SyntaxTokenKind, text: String| {
        if text.is_empty() {
            return;
        }
        if let Some((last_k, last_s)) = out.last_mut() {
            if *last_k == kind {
                last_s.push_str(&text);
                return;
            }
        }
        out.push((kind, text));
    };

    while i < n {
        let ch = chars[i];
        // Line comments
        if ch == '/' && i + 1 < n && chars[i + 1] == '/' {
            push_tok(
                &mut out,
                SyntaxTokenKind::Comment,
                chars[i..].iter().collect(),
            );
            break;
        }
        if (ch == '#' && matches!(ext_lower, "py" | "sh" | "ps1" | "toml" | "yml" | "yaml"))
            || (ch == ';' && ext_lower == "ini")
        {
            push_tok(
                &mut out,
                SyntaxTokenKind::Comment,
                chars[i..].iter().collect(),
            );
            break;
        }
        if ch == '<' && i + 3 < n && chars[i + 1] == '!' && chars[i + 2] == '-' && chars[i + 3] == '-'
        {
            let rest_str: String = chars[i..].iter().collect();
            push_tok(&mut out, SyntaxTokenKind::Comment, rest_str);
            break;
        }

        // Strings
        if ch == '"' || ch == '\'' || ch == '`' {
            let quote = ch;
            let start = i;
            i += 1;
            let mut esc = false;
            while i < n {
                let c = chars[i];
                if esc {
                    esc = false;
                } else if c == '\\' && quote != '`' {
                    esc = true;
                } else if c == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            // Check if JSON key: `"foo":`
            let mut k = i;
            while k < n && chars[k].is_whitespace() {
                k += 1;
            }
            let kind = if quote == '"' && ext_lower == "json" && k < n && chars[k] == ':' {
                SyntaxTokenKind::Key
            } else {
                SyntaxTokenKind::String
            };
            push_tok(&mut out, kind, s);
            continue;
        }

        // Numbers
        if ch.is_ascii_digit() {
            let start = i;
            while i < n
                && (chars[i].is_ascii_alphanumeric()
                    || chars[i] == '.'
                    || chars[i] == '_'
                    || chars[i] == 'x')
            {
                i += 1;
            }
            push_tok(
                &mut out,
                SyntaxTokenKind::Number,
                chars[start..i].iter().collect(),
            );
            continue;
        }

        // Identifiers / keys / keywords
        if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < n && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '-') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let mut k = i;
            while k < n && chars[k] == ' ' {
                k += 1;
            }
            let is_kv = matches!(ext_lower, "toml" | "yml" | "yaml" | "ini")
                && k < n
                && (chars[k] == '=' || chars[k] == ':');
            let kind = if is_kv {
                SyntaxTokenKind::Key
            } else if is_keyword_for_ext(&word, ext_lower) {
                SyntaxTokenKind::Keyword
            } else {
                SyntaxTokenKind::Normal
            };
            push_tok(&mut out, kind, word);
            continue;
        }

        push_tok(&mut out, SyntaxTokenKind::Normal, ch.to_string());
        i += 1;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cp1251_and_hex() {
        let bytes = [0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]; // "Привет" in Win-1251
        assert_eq!(decode_windows_1251(&bytes), "Привет");
        let hex = format_hex_dump(b"ABC\x00", 64);
        assert!(hex.contains("41 42 43 00"));
        assert!(hex.contains("|ABC.|"));
    }

    #[test]
    fn test_line_diff() {
        let a = "line1\nline2\nline3\n";
        let b = "line1\nline2_mod\nline3\nline4\n";
        let diff = compute_line_diff(a, b);
        assert_eq!(diff.len(), 4);
        assert_eq!(diff[0].kind, DiffKind::Same);
        assert_eq!(diff[1].kind, DiffKind::Changed);
        assert_eq!(diff[2].kind, DiffKind::Same);
        assert_eq!(diff[3].kind, DiffKind::Added);
    }

    #[test]
    fn test_syntax_highlight_line() {
        let json_toks = highlight_line(r#"  "port": 8080,"#, "json");
        assert!(json_toks
            .iter()
            .any(|(k, s)| *k == SyntaxTokenKind::Key && s == "\"port\""));
        assert!(json_toks
            .iter()
            .any(|(k, s)| *k == SyntaxTokenKind::Number && s == "8080"));

        let rs_toks = highlight_line("pub fn main() { // hi", "rs");
        assert!(rs_toks
            .iter()
            .any(|(k, s)| *k == SyntaxTokenKind::Keyword && s == "fn"));
        assert!(rs_toks
            .iter()
            .any(|(k, s)| *k == SyntaxTokenKind::Comment && s.contains("// hi")));
    }
}
