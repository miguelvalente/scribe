use crate::entertrained::{DEFAULT_BOOK_ID, write_atomic};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookBookmark {
    pub chapter_id: String,
    #[serde(default)]
    pub paragraph_idx: usize,
    #[serde(default)]
    pub char_idx: usize,
    #[serde(default)]
    pub completed_chapters: Vec<String>,
    #[serde(default)]
    pub chars_done: u64,
    #[serde(default)]
    pub last_opened: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppState {
    #[serde(default = "default_book_id")]
    pub current_book_id: String,
    #[serde(default = "default_true")]
    pub show_header: bool,
    #[serde(default)]
    pub bookmarks: HashMap<String, BookBookmark>,
}

fn default_book_id() -> String {
    DEFAULT_BOOK_ID.to_string()
}

fn default_true() -> bool {
    true
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            current_book_id: DEFAULT_BOOK_ID.to_string(),
            show_header: true,
            bookmarks: HashMap::new(),
        }
    }
}

impl AppState {
    pub fn state_path(data_dir: &Path) -> PathBuf {
        data_dir.join("state.json")
    }

    pub fn load(data_dir: &Path) -> Self {
        let path = Self::state_path(data_dir);
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(state) = serde_json::from_str::<Self>(&raw) {
                return state;
            }
        }
        Self::default()
    }

    pub fn save(&self, data_dir: &Path) -> Result<()> {
        let path = Self::state_path(data_dir);
        let bytes = serde_json::to_vec_pretty(self).context("failed to serialize state")?;
        write_atomic(&path, &bytes)
            .with_context(|| format!("failed to write state to {}", path.display()))
    }

    pub fn get_bookmark(&self, book_id: &str) -> Option<&BookBookmark> {
        self.bookmarks.get(book_id)
    }

    pub fn update_bookmark(
        &mut self,
        book_id: &str,
        chapter_id: &str,
        paragraph_idx: usize,
        char_idx: usize,
        chars_done: u64,
        mark_completed: Option<&str>,
    ) {
        let now = unix_now();
        let entry = self
            .bookmarks
            .entry(book_id.to_string())
            .or_insert_with(|| BookBookmark {
                chapter_id: chapter_id.to_string(),
                paragraph_idx,
                char_idx,
                completed_chapters: Vec::new(),
                chars_done,
                last_opened: now,
            });
        entry.chapter_id = chapter_id.to_string();
        entry.paragraph_idx = paragraph_idx;
        entry.char_idx = char_idx;
        entry.chars_done = chars_done;
        entry.last_opened = now;
        if let Some(done_ch) = mark_completed {
            if !entry.completed_chapters.iter().any(|c| c == done_ch) {
                entry.completed_chapters.push(done_ch.to_string());
            }
        }
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
