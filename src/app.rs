use crate::entertrained::{BookInfo, CatalogBook, Library};
use crate::state::AppState;
use crate::typing::{ParagraphTyper, TypeAction};
use anyhow::{Result, anyhow};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Typing,
    BookPicker,
    ChapterPicker,
    BookFinished,
}

#[derive(Debug, Clone)]
pub struct PickerItem {
    pub id: String,
    pub title: String,
    pub author: String,
    pub progress_pct: Option<u8>,
    pub cached: bool,
    pub last_opened: u64,
}

pub struct App {
    pub data_dir: PathBuf,
    pub library: Library,
    pub state: AppState,
    pub mode: Mode,
    pub should_quit: bool,

    // Active book session
    pub book: BookInfo,
    pub chapter_id: String,
    pub paragraphs: Vec<String>,
    pub paragraph_idx: usize,
    pub typer: ParagraphTyper,
    pub keystrokes_since_save: usize,

    // Book picker state
    pub catalog: Vec<CatalogBook>,
    pub filtered_books: Vec<PickerItem>,
    pub book_query: String,
    pub book_cursor: usize,

    // Chapter picker state
    pub chapter_cursor: usize,

    // Transient status/error (only shown in pickers or if an error happens)
    pub status_msg: Option<String>,
}

impl App {
    pub fn new(data_dir: PathBuf, override_book: Option<String>) -> Result<Self> {
        let mut library = Library::new(data_dir.clone())?;
        let mut state = AppState::load(&data_dir);
        if let Some(book_id) = override_book {
            state.current_book_id = book_id;
        }

        let book_id = state.current_book_id.clone();
        let book = library.get_book_info(&book_id)?;

        let (chapter_id, paragraph_idx, char_idx) = resolve_starting_position(&book, &state);
        let paragraphs = library.get_chapter_paragraphs(&book.id, &chapter_id)?;
        let safe_para_idx = paragraph_idx.min(paragraphs.len().saturating_sub(1));
        let para_text = paragraphs.get(safe_para_idx).map(String::as_str).unwrap_or("");
        let typer = ParagraphTyper::new(para_text, char_idx);

        let mut app = Self {
            data_dir,
            library,
            state,
            mode: Mode::Typing,
            should_quit: false,
            book,
            chapter_id,
            paragraphs,
            paragraph_idx: safe_para_idx,
            typer,
            keystrokes_since_save: 0,
            catalog: Vec::new(),
            filtered_books: Vec::new(),
            book_query: String::new(),
            book_cursor: 0,
            chapter_cursor: 0,
            status_msg: None,
        };

        app.persist_progress(None)?;
        Ok(app)
    }

    pub fn current_chapter_title(&self) -> String {
        self.book.chapter_title(&self.chapter_id)
    }

    pub fn next_paragraph_preview(&self) -> Option<&str> {
        self.paragraphs.get(self.paragraph_idx + 1).map(String::as_str)
    }

    pub fn compute_chars_done(&self) -> u64 {
        let typeable = self.book.typeable_chapters();
        let mut total = 0u64;
        for ch in &typeable {
            if ch.id == self.chapter_id {
                break;
            }
            total += ch.length;
        }
        let para_chars_before: u64 = self
            .paragraphs
            .iter()
            .take(self.paragraph_idx)
            .map(|p| p.chars().count() as u64 + 1)
            .sum();
        total + para_chars_before + self.typer.cursor as u64
    }

    pub fn persist_progress(&mut self, mark_completed: Option<&str>) -> Result<()> {
        let chars_done = self.compute_chars_done();
        self.state.current_book_id = self.book.id.clone();
        self.state.update_bookmark(
            &self.book.id,
            &self.chapter_id,
            self.paragraph_idx,
            self.typer.cursor,
            chars_done,
            mark_completed,
        );
        self.state.save(&self.data_dir)?;
        self.keystrokes_since_save = 0;
        Ok(())
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        self.status_msg = None;

        // Global emergency quit
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            let _ = self.persist_progress(None);
            self.should_quit = true;
            return;
        }

        match self.mode {
            Mode::Typing => self.handle_typing_key(key),
            Mode::BookFinished => self.handle_finished_key(key),
            Mode::BookPicker => self.handle_book_picker_key(key),
            Mode::ChapterPicker => self.handle_chapter_picker_key(key),
        }
    }

    fn handle_typing_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);

        if ctrl {
            match key.code {
                KeyCode::Char('q') => {
                    let _ = self.persist_progress(None);
                    self.should_quit = true;
                    return;
                }
                KeyCode::Char('b') | KeyCode::Char('o') | KeyCode::Char('k') => {
                    self.open_book_picker(false);
                    return;
                }
                KeyCode::Char('g') => {
                    self.open_chapter_picker();
                    return;
                }
                KeyCode::Char('t') => {
                    self.state.show_header = !self.state.show_header;
                    let _ = self.persist_progress(None);
                    return;
                }
                KeyCode::Char('w') | KeyCode::Backspace | KeyCode::Char('h') => {
                    if self.typer.delete_word() == TypeAction::Updated {
                        self.bump_autosave();
                    }
                    return;
                }
                KeyCode::Char('u') => {
                    if self.typer.reset() == TypeAction::Updated {
                        let _ = self.persist_progress(None);
                    }
                    return;
                }
                _ => return,
            }
        }

        if alt && key.code == KeyCode::Backspace {
            if self.typer.delete_word() == TypeAction::Updated {
                self.bump_autosave();
            }
            return;
        }

        match key.code {
            KeyCode::Esc => {
                let _ = self.persist_progress(None);
                self.should_quit = true;
            }
            KeyCode::Backspace => {
                if self.typer.backspace() == TypeAction::Updated {
                    self.bump_autosave();
                }
            }
            KeyCode::Enter => {
                if self.typer.press_enter() == TypeAction::AdvanceParagraph {
                    self.advance_paragraph();
                }
            }
            KeyCode::Char(c) => {
                if self.typer.type_char(c) == TypeAction::Updated {
                    self.bump_autosave();
                }
            }
            _ => {}
        }
    }

    fn handle_finished_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl {
            match key.code {
                KeyCode::Char('q') => {
                    let _ = self.persist_progress(None);
                    self.should_quit = true;
                }
                KeyCode::Char('b') | KeyCode::Char('o') | KeyCode::Char('k') => {
                    self.open_book_picker(false);
                }
                KeyCode::Char('g') => {
                    self.open_chapter_picker();
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Esc => {
                let _ = self.persist_progress(None);
                self.should_quit = true;
            }
            KeyCode::Enter => {
                self.open_book_picker(false);
            }
            _ => {}
        }
    }

    fn bump_autosave(&mut self) {
        self.keystrokes_since_save += 1;
        if self.keystrokes_since_save >= 12 {
            let _ = self.persist_progress(None);
        }
    }

    fn advance_paragraph(&mut self) {
        if self.paragraph_idx + 1 < self.paragraphs.len() {
            self.paragraph_idx += 1;
            let text = self.paragraphs[self.paragraph_idx].clone();
            self.typer = ParagraphTyper::new(&text, 0);
            let _ = self.persist_progress(None);
            return;
        }

        // End of chapter -> move to next typeable chapter
        let completed_ch = self.chapter_id.clone();
        let next_chapter_id = {
            let chapters = self.book.typeable_chapters();
            let pos = chapters.iter().position(|c| c.id == completed_ch);
            pos.and_then(|i| chapters.get(i + 1)).map(|c| c.id.clone())
        };

        if let Some(next_id) = next_chapter_id {
            match self.library.get_chapter_paragraphs(&self.book.id, &next_id) {
                Ok(paras) if !paras.is_empty() => {
                    self.chapter_id = next_id;
                    self.paragraphs = paras;
                    self.paragraph_idx = 0;
                    self.typer = ParagraphTyper::new(&self.paragraphs[0], 0);
                    let _ = self.persist_progress(Some(&completed_ch));
                }
                Ok(_) => {
                    let _ = self.persist_progress(Some(&completed_ch));
                    self.mode = Mode::BookFinished;
                }
                Err(e) => {
                    self.status_msg = Some(format!("could not load next chapter: {}", e));
                }
            }
        } else {
            let _ = self.persist_progress(Some(&completed_ch));
            self.mode = Mode::BookFinished;
        }
    }

    fn open_book_picker(&mut self, force_refresh: bool) {
        let _ = self.persist_progress(None);
        if self.catalog.is_empty() || force_refresh {
            match self.library.get_catalog(force_refresh) {
                Ok(books) => self.catalog = books,
                Err(e) => {
                    self.status_msg = Some(format!("catalog error: {}", e));
                }
            }
        }
        self.book_query.clear();
        self.rebuild_filtered_books();
        // Position cursor on current book if present
        self.book_cursor = self
            .filtered_books
            .iter()
            .position(|b| b.id == self.book.id)
            .unwrap_or(0);
        self.mode = Mode::BookPicker;
    }

    fn rebuild_filtered_books(&mut self) {
        let q = self.book_query.trim().to_lowercase();
        let terms: Vec<&str> = q.split_whitespace().collect();

        let mut items: Vec<PickerItem> = self
            .catalog
            .iter()
            .filter(|b| {
                if terms.is_empty() {
                    return true;
                }
                let hay = format!("{} {}", b.title.to_lowercase(), b.author.to_lowercase());
                terms.iter().all(|t| hay.contains(t))
            })
            .map(|b| {
                let bm = self.state.get_bookmark(&b.id);
                let progress_pct = bm.map(|m| {
                    if b.length == 0 {
                        0
                    } else {
                        ((m.chars_done.saturating_mul(100)) / b.length).min(100) as u8
                    }
                });
                let last_opened = bm.map(|m| m.last_opened).unwrap_or(0);
                PickerItem {
                    id: b.id.clone(),
                    title: b.title.clone(),
                    author: b.author.clone(),
                    progress_pct,
                    cached: self.library.is_book_cached(&b.id),
                    last_opened,
                }
            })
            .collect();

        if terms.is_empty() {
            // Started/recently opened books float to top; rest sorted alphabetically by title
            items.sort_by(|a, b| {
                b.last_opened
                    .cmp(&a.last_opened)
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            });
        } else {
            // Exact/prefix title matches first, then recently opened, then title
            items.sort_by(|a, b| {
                let a_starts = a.title.to_lowercase().starts_with(&q);
                let b_starts = b.title.to_lowercase().starts_with(&q);
                b_starts
                    .cmp(&a_starts)
                    .then_with(|| b.last_opened.cmp(&a.last_opened))
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            });
        }

        self.filtered_books = items;
        if self.book_cursor >= self.filtered_books.len() {
            self.book_cursor = self.filtered_books.len().saturating_sub(1);
        }
    }

    fn handle_book_picker_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        if ctrl {
            match key.code {
                KeyCode::Char('n') => {
                    self.move_book_cursor(1);
                    return;
                }
                KeyCode::Char('p') => {
                    self.move_book_cursor(-1);
                    return;
                }
                KeyCode::Char('r') => {
                    self.open_book_picker(true);
                    self.status_msg = Some("catalog refreshed".to_string());
                    return;
                }
                KeyCode::Char('u') => {
                    self.book_query.clear();
                    self.book_cursor = 0;
                    self.rebuild_filtered_books();
                    return;
                }
                KeyCode::Char('b') | KeyCode::Char('o') | KeyCode::Char('k') => {
                    self.mode = Mode::Typing;
                    return;
                }
                _ => return,
            }
        }

        match key.code {
            KeyCode::Esc => {
                self.mode = Mode::Typing;
            }
            KeyCode::Up => self.move_book_cursor(-1),
            KeyCode::Down => self.move_book_cursor(1),
            KeyCode::PageUp => self.move_book_cursor(-8),
            KeyCode::PageDown => self.move_book_cursor(8),
            KeyCode::Backspace => {
                self.book_query.pop();
                self.book_cursor = 0;
                self.rebuild_filtered_books();
            }
            KeyCode::Enter => {
                if let Some(item) = self.filtered_books.get(self.book_cursor).cloned() {
                    if let Err(e) = self.switch_book(&item.id) {
                        self.status_msg = Some(format!("failed to open {}: {}", item.title, e));
                    }
                }
            }
            KeyCode::Char(c) => {
                self.book_query.push(c);
                self.book_cursor = 0;
                self.rebuild_filtered_books();
            }
            _ => {}
        }
    }

    fn move_book_cursor(&mut self, delta: isize) {
        if self.filtered_books.is_empty() {
            self.book_cursor = 0;
            return;
        }
        let max_idx = (self.filtered_books.len() - 1) as isize;
        self.book_cursor = (self.book_cursor as isize + delta).clamp(0, max_idx) as usize;
    }

    pub fn switch_book(&mut self, book_id: &str) -> Result<()> {
        // Save spot in current book first
        let _ = self.persist_progress(None);

        let info = self.library.get_book_info(book_id)?;
        let (chapter_id, paragraph_idx, char_idx) = resolve_starting_position(&info, &self.state);
        let paragraphs = self.library.get_chapter_paragraphs(&info.id, &chapter_id)?;
        if paragraphs.is_empty() {
            return Err(anyhow!("chapter {} is empty", chapter_id));
        }

        let safe_para = paragraph_idx.min(paragraphs.len() - 1);
        let typer = ParagraphTyper::new(&paragraphs[safe_para], char_idx);

        self.book = info;
        self.chapter_id = chapter_id;
        self.paragraphs = paragraphs;
        self.paragraph_idx = safe_para;
        self.typer = typer;
        self.mode = Mode::Typing;
        self.persist_progress(None)?;
        Ok(())
    }

    fn open_chapter_picker(&mut self) {
        let _ = self.persist_progress(None);
        let chapters = self.book.typeable_chapters();
        self.chapter_cursor = chapters
            .iter()
            .position(|c| c.id == self.chapter_id)
            .unwrap_or(0);
        self.mode = Mode::ChapterPicker;
    }

    fn handle_chapter_picker_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let count = self.book.typeable_chapters().len();
        if count == 0 {
            self.mode = Mode::Typing;
            return;
        }

        if ctrl {
            match key.code {
                KeyCode::Char('n') => {
                    self.chapter_cursor = (self.chapter_cursor + 1).min(count - 1);
                    return;
                }
                KeyCode::Char('p') => {
                    self.chapter_cursor = self.chapter_cursor.saturating_sub(1);
                    return;
                }
                KeyCode::Char('g') => {
                    self.mode = Mode::Typing;
                    return;
                }
                _ => return,
            }
        }

        match key.code {
            KeyCode::Esc => self.mode = Mode::Typing,
            KeyCode::Up | KeyCode::Char('k') => {
                self.chapter_cursor = self.chapter_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.chapter_cursor = (self.chapter_cursor + 1).min(count - 1);
            }
            KeyCode::Enter => {
                let target_id = self
                    .book
                    .typeable_chapters()
                    .get(self.chapter_cursor)
                    .map(|c| c.id.clone());
                if let Some(ch_id) = target_id {
                    match self.library.get_chapter_paragraphs(&self.book.id, &ch_id) {
                        Ok(paras) if !paras.is_empty() => {
                            self.chapter_id = ch_id;
                            self.paragraphs = paras;
                            self.paragraph_idx = 0;
                            self.typer = ParagraphTyper::new(&self.paragraphs[0], 0);
                            self.mode = Mode::Typing;
                            let _ = self.persist_progress(None);
                        }
                        Ok(_) => {
                            self.status_msg = Some("chapter is empty".to_string());
                        }
                        Err(e) => {
                            self.status_msg = Some(format!("failed to load chapter: {}", e));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn resolve_starting_position(book: &BookInfo, state: &AppState) -> (String, usize, usize) {
    let typeable = book.typeable_chapters();
    if let Some(bm) = state.get_bookmark(&book.id) {
        if book.chapters.iter().any(|c| c.id == bm.chapter_id) {
            return (bm.chapter_id.clone(), bm.paragraph_idx, bm.char_idx);
        }
    }
    let first_id = typeable
        .first()
        .map(|c| c.id.clone())
        .unwrap_or_else(|| "001".to_string());
    (first_id, 0, 0)
}
