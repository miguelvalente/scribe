mod app;
mod entertrained;
mod state;
mod typing;
mod ui;

use anyhow::{Context, Result};
use app::App;
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, SetTitle, disable_raw_mode, enable_raw_mode,
};
use entertrained::{DEFAULT_BOOK_ID, Library};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::env;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("tapioca")
}

fn print_help() {
    println!(
        "tapioca — cozy terminal book typer (Entertrained library, typioca style)

USAGE:
  tapioca                     Open straight into your current book & exact spot
  tapioca --book <book-id>    Switch to a book by Entertrained ID and start typing
  tapioca --prefetch [id]     Download & cache a book offline (default: Meditations)
  tapioca --list              List available Entertrained books
  tapioca --help              Show this help

HIDDEN SHORTCUTS (no visible menu while typing):
  Esc / Ctrl+Q / Ctrl+C       Save your exact spot and quit
  Ctrl+B (or Ctrl+O / Ctrl+K) Open book picker (type to search Entertrained)
  Ctrl+G                      Open chapter picker for current book
  Ctrl+T                      Toggle subtle Book · Chapter title line
  Ctrl+W / Alt+Backspace      Delete previous word
  Ctrl+U                      Restart current paragraph
  Enter                       Advance to next paragraph at ↵"
    );
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let dir = data_dir();

    let mut override_book: Option<String> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "--list" | "books" => {
                let mut lib = Library::new(dir)?;
                let books = lib.get_catalog(false)?;
                for b in books {
                    println!("{:<45} {} — {}", b.id, b.title, b.author);
                }
                return Ok(());
            }
            "--prefetch" => {
                let target = args
                    .get(idx + 1)
                    .map(String::as_str)
                    .unwrap_or(DEFAULT_BOOK_ID);
                let mut lib = Library::new(dir)?;
                let info = lib.prefetch_book(target)?;
                println!(
                    "Cached {} by {} ({} chapters)",
                    info.title,
                    info.author,
                    info.typeable_chapters().len()
                );
                return Ok(());
            }
            "--book" | "-b" => {
                if let Some(id) = args.get(idx + 1) {
                    override_book = Some(id.clone());
                    idx += 1;
                }
            }
            other if !other.starts_with('-') && override_book.is_none() => {
                override_book = Some(other.to_string());
            }
            _ => {}
        }
        idx += 1;
    }

    let mut app = App::new(dir, override_book).context("failed to initialize tapioca")?;
    run_tui(&mut app)
}

fn run_tui(app: &mut App) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, SetTitle("tapioca"))?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let res = event_loop(&mut terminal, app);

    // Always restore terminal and save bookmark
    let _ = app.persist_progress(None);
    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();

    res
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;

        if app.should_quit {
            break;
        }

        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
                    app.handle_key(key);
                }
            }
        }
    }
    Ok(())
}
