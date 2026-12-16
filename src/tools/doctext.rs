//! Text out of DOCX, ODT and EPUB packages, without Office: the files are
//! zip archives of XML; paragraphs are joined into plain text.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use flate2::read::DeflateDecoder;

/// The most text one part may unpack to, against zip bombs.
const MOST: u64 = 32 << 20;

/// Extensions whose text can be pulled out here.
pub const ENDINGS: [&str; 5] = ["docx", "docm", "dotx", "odt", "epub"];

/// Whether `path`'s text can be extracted without Office.
pub fn can(path: &str) -> bool {
    let ext = Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ENDINGS.contains(&ext.as_str())
}

/// Plain text of the document, paragraphs separated by blank lines.
pub fn extract(file: &Path) -> Result<String, String> {
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let text = match ext.as_str() {
        "docx" | "docm" | "dotx" => {
            let xml = zip_part(file, "word/document.xml")?;
            xml_text(&xml, &["p"])
        }
        "odt" => {
            let xml = zip_part(file, "content.xml")?;
            xml_text(&xml, &["p", "h"])
        }
        "epub" => epub(file)?,
        _ => return Err(format!("unsupported document .{ext}")),
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("no text".into());
    }
    Ok(text + "\n")
}

fn epub(file: &Path) -> Result<String, String> {
    let mut archive = Zip::open(file)?;
    let names: Vec<String> = archive.entries.iter().map(|e| e.name.clone()).collect();
    let mut text = Vec::new();
    for name in names {
        let lower = name.to_lowercase();
        if lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm") {
            let xml = archive.read(&name)?;
            let part = xml_text(&xml, &["p", "h1", "h2", "h3", "h4", "blockquote", "li"]);
            if !part.trim().is_empty() {
                text.push(part.trim().to_string());
            }
        }
    }
    if text.is_empty() {
        return Err("EPUB without text pages".into());
    }
    Ok(text.join("\n\n"))
}

#[derive(Debug)]
struct Entry {
    name: String,
    method: u16,
    packed: u32,
    local: u32,
}

/// The archive's central directory, read from the end of the file.
struct Zip {
    file: File,
    entries: Vec<Entry>,
}

impl Zip {
    fn open(path: &Path) -> Result<Zip, String> {
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        if len < 22 {
            return Err("not a zip archive".into());
        }
        let tail = len.min(22 + 65_535) as usize;
        let mut end = vec![0u8; tail];
        file.seek(SeekFrom::Start(len - tail as u64)).map_err(|e| e.to_string())?;
        file.read_exact(&mut end).map_err(|e| e.to_string())?;
        let at = end
            .windows(4)
            .rposition(|w| w == b"PK\x05\x06")
            .ok_or_else(|| "not a zip archive".to_string())?;
        if at + 22 > end.len() {
            return Err("bad zip directory".into());
        }
        let u16_at = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let u32_at = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let count = u16_at(&end, at + 10);
        let size = u32_at(&end, at + 12);
        let start = u32_at(&end, at + 16);
        if count == 0xFFFF || start == 0xFFFF_FFFF || size == 0xFFFF_FFFF {
            return Err("ZIP64 archives aren't read here".into());
        }
        if start as u64 + size as u64 > len {
            return Err("bad zip directory".into());
        }
        file.seek(SeekFrom::Start(u64::from(start))).map_err(|e| e.to_string())?;
        let mut dir = vec![0u8; size as usize];
        file.read_exact(&mut dir).map_err(|e| e.to_string())?;
        let mut entries = Vec::with_capacity(count as usize);
        let mut p = 0usize;
        for _ in 0..count {
            if p + 46 > dir.len() || &dir[p..p + 4] != b"PK\x01\x02" {
                return Err("bad zip directory".into());
            }
            let method = u16_at(&dir, p + 10);
            let packed = u32_at(&dir, p + 20);
            let name_len = u16_at(&dir, p + 28) as usize;
            let extra_len = u16_at(&dir, p + 30) as usize;
            let comment_len = u16_at(&dir, p + 32) as usize;
            let local = u32_at(&dir, p + 42);
            let name_at = p + 46;
            if name_at + name_len > dir.len() {
                return Err("bad zip directory".into());
            }
            let name = String::from_utf8_lossy(&dir[name_at..name_at + name_len]).replace('\\', "/");
            entries.push(Entry { name, method, packed, local });
            p = name_at + name_len + extra_len + comment_len;
        }
        Ok(Zip { file, entries })
    }

    fn read(&mut self, name: &str) -> Result<String, String> {
        let entry = self.entries.iter().find(|e| e.name == name).ok_or_else(|| format!("missing {name}"))?;
        let (method, packed, local) = (entry.method, entry.packed, entry.local);
        self.file.seek(SeekFrom::Start(u64::from(local))).map_err(|e| e.to_string())?;
        let mut head = [0u8; 30];
        self.file.read_exact(&mut head).map_err(|e| e.to_string())?;
        if &head[..4] != b"PK\x03\x04" {
            return Err(format!("bad local header for {name}"));
        }
        let name_len = u16::from_le_bytes([head[26], head[27]]) as i64;
        let extra_len = u16::from_le_bytes([head[28], head[29]]) as i64;
        self.file.seek(SeekFrom::Current(name_len + extra_len)).map_err(|e| e.to_string())?;
        let mut packed_bytes = vec![0u8; packed as usize];
        self.file.read_exact(&mut packed_bytes).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        match method {
            0 => out = packed_bytes,
            8 => {
                let mut reader = DeflateDecoder::new(&packed_bytes[..]);
                reader.by_ref().take(MOST + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
                if out.len() as u64 > MOST {
                    return Err("part too large".into());
                }
            }
            other => return Err(format!("zip method {other} isn't supported")),
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}

fn zip_part(file: &Path, part: &str) -> Result<String, String> {
    Zip::open(file)?.read(part)
}

/// Paragraph text of `blocks` (local tag names) in an XML/HTML document.
fn xml_text(xml: &str, blocks: &[&str]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_block = false;
    let mut depth = 0usize;
    let mut i = 0usize;
    let bytes = xml.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let Some(rel) = xml[i..].find('>') else { break };
            let end = i + rel;
            let tag = &xml[i + 1..end];
            let closing = tag.starts_with('/');
            let body = tag.trim_start_matches('/').trim();
            let self_closing = body.ends_with('/');
            let name = body.trim_end_matches('/').trim().split_whitespace().next().unwrap_or("");
            let local = name.rsplit(':').next().unwrap_or(name);
            if blocks.contains(&local) {
                if closing {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && in_block {
                        in_block = false;
                        let line = current.split_whitespace().collect::<Vec<_>>().join(" ");
                        if !line.is_empty() {
                            out.push(line);
                        }
                        current.clear();
                    }
                } else if !self_closing {
                    depth += 1;
                    in_block = true;
                }
            }
            i = end + 1;
        } else {
            let end = xml[i..].find('<').map(|r| i + r).unwrap_or(xml.len());
            if in_block {
                let raw = &xml[i..end];
                let text = unescape(raw);
                let piece = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !piece.is_empty() {
                    if !current.is_empty() {
                        current.push(' ');
                    }
                    current.push_str(&piece);
                }
            }
            i = end;
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out.join("\n\n")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let Some(end) = after.find(';') else {
            out.push_str(&rest[at..]);
            return out;
        };
        let name = &after[..end];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => name.strip_prefix('#').and_then(|n| match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok().and_then(char::from_u32),
                None => n.parse().ok().and_then(char::from_u32),
            }),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::DeflateEncoder;
    use std::io::Write;

    /// A small zip file with the given entries; `deflate` picks method 8.
    fn zip(entries: &[(&str, &str)], deflate: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut dir = Vec::new();
        for (name, text) in entries {
            let local = out.len() as u32;
            let packed = if deflate {
                let mut e = DeflateEncoder::new(Vec::new(), Compression::default());
                e.write_all(text.as_bytes()).unwrap();
                e.finish().unwrap()
            } else {
                text.as_bytes().to_vec()
            };
            let method: u16 = if deflate { 8 } else { 0 };
            let mut head = Vec::new();
            head.extend_from_slice(b"PK\x03\x04");
            head.extend_from_slice(&[20, 0, 0, 0]);
            head.extend_from_slice(&method.to_le_bytes());
            head.extend_from_slice(&[0; 4]); // time, date
            head.extend_from_slice(&[0; 4]); // crc
            head.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            head.extend_from_slice(&(text.len() as u32).to_le_bytes());
            head.extend_from_slice(&(name.len() as u16).to_le_bytes());
            head.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&head);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&packed);

            let mut c = Vec::new();
            c.extend_from_slice(b"PK\x01\x02");
            c.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            c.extend_from_slice(&method.to_le_bytes());
            c.extend_from_slice(&[0; 4]);
            c.extend_from_slice(&[0; 4]);
            c.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            c.extend_from_slice(&(text.len() as u32).to_le_bytes());
            c.extend_from_slice(&(name.len() as u16).to_le_bytes());
            c.extend_from_slice(&[0; 12]); // extra, comment, disk, internal, external attrs
            c.extend_from_slice(&local.to_le_bytes());
            c.extend_from_slice(name.as_bytes());
            dir.extend_from_slice(&c);
        }
        let cd_at = out.len() as u32;
        out.extend_from_slice(&dir);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("settpixel-doc-{}-{name}", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn docx_paragraphs_come_out_as_plain_text() {
        let xml = r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:r><w:t>Ola</w:t></w:r><w:r><w:t>mundo</w:t></w:r></w:p><w:p><w:t>Segunda linha &amp; mais</w:t></w:p></w:body></w:document>"#;
        for deflate in [false, true] {
            let p = temp("a.docx", &zip(&[("word/document.xml", xml), ("[Content_Types].xml", "<x/>")], deflate));
            assert_eq!(extract(&p).unwrap(), "Ola mundo\n\nSegunda linha & mais\n");
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn odt_headings_and_paragraphs_are_read() {
        let xml = r#"<office:document><office:body><text:h>Title</text:h><text:p>Body <text:s/>text</text:p></office:body></office:document>"#;
        let p = temp("a.odt", &zip(&[("content.xml", xml)], true));
        assert_eq!(extract(&p).unwrap(), "Title\n\nBody text\n");
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn epub_pages_are_joined_in_order() {
        let a = "<html><body><p>One</p></body></html>";
        let b = "<html><body><p>Two &lt;3</p></body></html>";
        let p = temp("a.epub", &zip(&[("OEBPS/a.xhtml", a), ("OEBPS/b.html", b), ("mimetype", "application/epub+zip")], true));
        assert_eq!(extract(&p).unwrap(), "One\n\nTwo <3\n");
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn broken_and_empty_files_are_errors() {
        let p = temp("bad.docx", b"not a zip");
        assert!(extract(&p).is_err());
        let _ = std::fs::remove_file(&p);
        let p = temp("empty.docx", &zip(&[("word/document.xml", "<w:document><w:body/></w:document>")], false));
        assert!(extract(&p).is_err());
        let _ = std::fs::remove_file(&p);
        assert!(!can("a.pdf") && can("D:\\a.DOCX") && can("b.epub"));
    }

    #[test]
    fn entities_decode() {
        assert_eq!(unescape("a &amp; b &#65; &#x42; &nope; x"), "a & b A B &nope; x");
    }

    /// Real files from `NP_DOCS`: every `.docx`, `.docm`, `.dotx`, `.odt`
    /// and `.epub` in it must give non-empty text.
    #[test]
    #[ignore = "needs real documents in NP_DOCS"]
    fn real_documents_extract_text() {
        let dir = std::path::PathBuf::from(std::env::var("NP_DOCS").expect("NP_DOCS"));
        let mut seen = 0;
        for entry in std::fs::read_dir(&dir).expect("NP_DOCS folder").flatten() {
            let path = entry.path();
            if !can(&path.to_string_lossy()) {
                continue;
            }
            let text = extract(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(!text.trim().is_empty(), "{}", path.display());
            println!("{}: {} chars", path.file_name().unwrap().to_string_lossy(), text.chars().count());
            seen += 1;
        }
        assert!(seen > 0, "no real document in {}", dir.display());
    }

    #[test]
    fn docx_converts_to_txt_and_md_without_office() {
        use crate::tools::convert::{Kind, To, convert};
        use std::sync::atomic::AtomicBool;
        let xml = r#"<w:document><w:body><w:p><w:t>Ola mundo</w:t></w:p><w:p><w:t>Second</w:t></w:p></w:body></w:document>"#;
        let p = temp("conv.docx", &zip(&[("word/document.xml", xml)], true));
        let files = vec![p.to_string_lossy().into_owned()];
        let go = AtomicBool::new(false);
        for (to, ending) in [(To::Txt, "txt"), (To::Md, "md")] {
            let o = convert(&files, Kind::Document, to, &go, &|_| {});
            assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{to:?}");
            assert!(o.made[0].ends_with(ending));
            assert_eq!(std::fs::read_to_string(&o.made[0]).unwrap(), "Ola mundo\n\nSecond\n");
            let _ = std::fs::remove_file(&o.made[0]);
        }
        let _ = std::fs::remove_file(p);
    }
}
