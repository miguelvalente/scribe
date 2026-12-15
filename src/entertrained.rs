use anyhow::{Context, Result, anyhow};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_BOOK_ID: &str = "marcus-aurelius--meditations";
const DEFAULT_STATIC_ORIGIN: &str = "https://dn5plg055skpb.cloudfront.net";
const DEFAULT_INDEX_UPDATE: &str = "1766294044872";
const ENTERTRAINED_BASE: &str = "https://entertrained.app";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogIndex {
    #[serde(rename = "lastUpdate", default)]
    pub last_update: u64,
    #[serde(default)]
    pub books: Vec<CatalogBook>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogBook {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_true")]
    pub free: bool,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default)]
    pub length: u64,
    #[serde(default)]
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookInfo {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub chapters: Vec<ChapterMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterMeta {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub length: u64,
    #[serde(default = "default_mode")]
    pub mode: String,
}

fn default_true() -> bool {
    true
}

fn default_mode() -> String {
    "type".to_string()
}

impl BookInfo {
    pub fn typeable_chapters(&self) -> Vec<&ChapterMeta> {
        let filtered: Vec<&ChapterMeta> = self
            .chapters
            .iter()
            .filter(|c| c.mode != "hide")
            .collect();
        if filtered.is_empty() {
            self.chapters.iter().collect()
        } else {
            filtered
        }
    }

    pub fn chapter_title(&self, chapter_id: &str) -> String {
        self.chapters
            .iter()
            .find(|c| c.id == chapter_id)
            .map(|c| c.title.clone())
            .unwrap_or_else(|| format!("Chapter {}", chapter_id))
    }
}

pub struct Library {
    data_dir: PathBuf,
    agent: ureq::Agent,
    static_origin: String,
    index_version: String,
}

impl Library {
    pub fn new(data_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&data_dir)
            .with_context(|| format!("failed to create data dir {}", data_dir.display()))?;
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(25))
            .user_agent("tapioca/0.1 (terminal book typer)")
            .build();
        Ok(Self {
            data_dir,
            agent,
            static_origin: DEFAULT_STATIC_ORIGIN.to_string(),
            index_version: DEFAULT_INDEX_UPDATE.to_string(),
        })
    }

    fn index_path(&self) -> PathBuf {
        self.data_dir.join("index.json")
    }

    fn book_dir(&self, book_id: &str) -> PathBuf {
        self.data_dir.join("books").join(sanitize_id(book_id))
    }

    fn book_info_path(&self, book_id: &str) -> PathBuf {
        self.book_dir(book_id).join("info.json")
    }

    fn chapter_path(&self, book_id: &str, chapter_id: &str) -> PathBuf {
        self.book_dir(book_id)
            .join("chapters")
            .join(format!("{}.txt", sanitize_id(chapter_id)))
    }

    pub fn get_catalog(&mut self, force_refresh: bool) -> Result<Vec<CatalogBook>> {
        let path = self.index_path();
        if !force_refresh && path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(idx) = serde_json::from_str::<CatalogIndex>(&raw) {
                    return Ok(filter_catalog(idx.books));
                }
            }
        }

        let index = self.fetch_catalog_online()?;
        write_atomic(&path, &serde_json::to_vec(&index)?)?;
        Ok(filter_catalog(index.books))
    }

    fn fetch_catalog_online(&mut self) -> Result<CatalogIndex> {
        let url = format!(
            "{}/books/_meta_/index_{}.json",
            self.static_origin, self.index_version
        );
        if let Ok(resp) = self.agent.get(&url).call() {
            if let Ok(idx) = resp.into_json::<CatalogIndex>() {
                return Ok(idx);
            }
        }

        // Dynamic fallback: discover latest STATIC_ORIGIN and LAST_INDEX_UPDATE from entertrained.app
        self.discover_latest_origin()?;
        let refreshed_url = format!(
            "{}/books/_meta_/index_{}.json",
            self.static_origin, self.index_version
        );
        let resp = self
            .agent
            .get(&refreshed_url)
            .call()
            .with_context(|| format!("failed to fetch Entertrained catalog from {}", refreshed_url))?;
        let idx = resp
            .into_json::<CatalogIndex>()
            .context("failed to parse Entertrained catalog JSON")?;
        Ok(idx)
    }

    fn discover_latest_origin(&mut self) -> Result<()> {
        let html = self
            .agent
            .get(ENTERTRAINED_BASE)
            .call()
            .context("failed to fetch entertrained.app")?
            .into_string()?;

        let asset_marker = "/assets/index-";
        let start = html
            .find(asset_marker)
            .ok_or_else(|| anyhow!("could not find JS bundle on entertrained.app"))?;
        let rest = &html[start..];
        let end = rest
            .find(".js")
            .ok_or_else(|| anyhow!("could not find JS bundle end on entertrained.app"))?
            + 3;
        let bundle_url = format!("{}{}", ENTERTRAINED_BASE, &rest[..end]);

        let js = self
            .agent
            .get(&bundle_url)
            .call()
            .with_context(|| format!("failed to fetch bundle {}", bundle_url))?
            .into_string()?;

        if let Some(origin) = extract_between(&js, "STATIC_ORIGIN:", ",") {
            if let Some(https_pos) = origin.find("https://") {
                let tail = &origin[https_pos..];
                if let Some(q) = tail.find('"') {
                    self.static_origin = tail[..q].to_string();
                }
            }
        }
        if let Some(ts_chunk) = extract_between(&js, "LAST_INDEX_UPDATE:", ",") {
            let digits: String = ts_chunk.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 10 {
                self.index_version = digits;
            }
        }
        Ok(())
    }

    pub fn get_book_info(&mut self, book_id: &str) -> Result<BookInfo> {
        let path = self.book_info_path(book_id);
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(info) = serde_json::from_str::<BookInfo>(&raw) {
                    return Ok(info);
                }
            }
        }

        let urls = [
            format!(
                "{}/books/{}/info.json?{}",
                self.static_origin, book_id, self.index_version
            ),
            format!("{}/books/{}/info.json", ENTERTRAINED_BASE, book_id),
        ];

        let mut last_err = None;
        for url in &urls {
            match self.agent.get(url).call() {
                Ok(resp) => {
                    let info: BookInfo = resp
                        .into_json()
                        .with_context(|| format!("failed to parse info.json for {}", book_id))?;
                    write_atomic(&path, &serde_json::to_vec_pretty(&info)?)?;
                    return Ok(info);
                }
                Err(e) => last_err = Some(e),
            }
        }

        Err(anyhow!(
            "failed to fetch book info for {}: {:?}",
            book_id,
            last_err
        ))
    }

    pub fn get_chapter_paragraphs(&mut self, book_id: &str, chapter_id: &str) -> Result<Vec<String>> {
        let path = self.chapter_path(book_id, chapter_id);
        if path.exists() {
            let raw = fs::read_to_string(&path)
                .with_context(|| format!("failed to read cached chapter {}", path.display()))?;
            let paras = parse_paragraphs(&raw);
            if !paras.is_empty() {
                return Ok(paras);
            }
        }

        let urls = [
            format!(
                "{}/books/{}/chapters/{}.gz",
                self.static_origin, book_id, chapter_id
            ),
            format!(
                "{}/books/{}/chapters/{}.gz",
                ENTERTRAINED_BASE, book_id, chapter_id
            ),
        ];

        let mut last_err = None;
        for url in &urls {
            match self.agent.get(url).call() {
                Ok(resp) => {
                    let mut bytes = Vec::new();
                    resp.into_reader()
                        .read_to_end(&mut bytes)
                        .context("failed to read chapter response body")?;

                    let text = if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
                        let mut decoder = GzDecoder::new(&bytes[..]);
                        let mut out = String::new();
                        decoder
                            .read_to_string(&mut out)
                            .context("failed to gunzip chapter")?;
                        out
                    } else {
                        String::from_utf8(bytes).context("chapter text is not valid UTF-8")?
                    };

                    write_atomic(&path, text.as_bytes())?;
                    return Ok(parse_paragraphs(&text));
                }
                Err(e) => last_err = Some(e),
            }
        }

        Err(anyhow!(
            "failed to fetch chapter {} of {}: {:?}",
            chapter_id,
            book_id,
            last_err
        ))
    }

    pub fn prefetch_book(&mut self, book_id: &str) -> Result<BookInfo> {
        let _ = self.get_catalog(false);
        let info = self.get_book_info(book_id)?;
        let chapter_ids: Vec<String> = info
            .typeable_chapters()
            .into_iter()
            .map(|c| c.id.clone())
            .collect();
        for ch_id in chapter_ids {
            let _ = self.get_chapter_paragraphs(book_id, &ch_id)?;
        }
        Ok(info)
    }

    pub fn is_book_cached(&self, book_id: &str) -> bool {
        self.book_info_path(book_id).exists()
    }
}

fn filter_catalog(books: Vec<CatalogBook>) -> Vec<CatalogBook> {
    books
        .into_iter()
        .filter(|b| b.active && b.free)
        .collect()
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn extract_between<'a>(haystack: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let pos = haystack.find(start)? + start.len();
    let tail = &haystack[pos..];
    let end_pos = tail.find(end)?;
    Some(&tail[..end_pos])
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn parse_paragraphs(raw: &str) -> Vec<String> {
    raw.lines()
        .map(normalize_line)
        .filter(|l| !l.is_empty())
        .collect()
}

fn normalize_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut prev_space = false;
    for ch in line.trim().chars() {
        match ch {
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{2032}' => {
                out.push('\'');
                prev_space = false;
            }
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{2033}' => {
                out.push('"');
                prev_space = false;
            }
            '\u{2013}' | '\u{2014}' | '\u{2212}' => {
                out.push('-');
                prev_space = false;
            }
            '\u{2026}' => {
                out.push_str("...");
                prev_space = false;
            }
            '\u{00A0}' | '\t' | ' ' => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
            c if c.is_control() => {}
            c => {
                out.push(c);
                prev_space = false;
            }
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_typography_and_skips_blanks() {
        let raw = "  “Hello”—world…\n\nIt’s\ta\u{00A0}test.  \n";
        let paras = parse_paragraphs(raw);
        assert_eq!(paras, vec!["\"Hello\"-world...", "It's a test."]);
    }
}
