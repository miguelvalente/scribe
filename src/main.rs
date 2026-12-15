mod app;
mod entertrained;
mod state;
mod typing;
mod ui;

use anyhow::{Context, Result};
use app::{App, Mode};
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseEventKind,
};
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

fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("scribe")
}

fn print_help() {
    println!(
        "scribe — cozy terminal book typer (Entertrained library, typioca style)

USAGE:
  scribe                      Open straight into your current book & exact spot
  scribe --book <book-id>     Switch to a book by Entertrained ID and start typing
  scribe --prefetch [id]      Download & cache a book offline (default: Meditations)
  scribe --list               List available Entertrained books
  scribe --help               Show this help

HIDDEN SHORTCUTS (no visible menu while typing):
  Esc / Ctrl+Q / Ctrl+C       Save your exact spot and quit
  Ctrl+B (or Ctrl+O / Ctrl+K) Open book picker (type to search Entertrained)
  Ctrl+G                      Open chapter picker for current book
  Ctrl+T                      Toggle subtle Book · Chapter title line
  ↑ / ↓ or mouse wheel        Scroll within the chapter. Type to return to your spot.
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

    let mut app = App::new(dir, override_book).context("failed to initialize scribe")?;
    run_tui(&mut app)
}

fn run_tui(app: &mut App) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, SetTitle("scribe"))?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let res = event_loop(&mut terminal, app);

    // Always restore terminal and save bookmark
    let _ = app.persist_progress(None);
    let _ = disable_raw_mode();
    let _ = execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    );
    let _ = terminal.show_cursor();

    res
}

fn event_loop(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App) -> Result<()> {
    execute!(terminal.backend_mut(), EnableMouseCapture)?;
    let mut view = ui::ReadingView::default();
    let mut redraw = true;
    while !app.should_quit {
        if redraw {
            terminal.draw(|frame| ui::draw(frame, app, &mut view))?;
        }
        redraw = handle_event(event::read()?, app, &mut view);
    }
    Ok(())
}

// Mouse capture also reports pointer motion. Only redraw for useful input.
fn handle_event(event: Event, app: &mut App, view: &mut ui::ReadingView) -> bool {
    match event {
        Event::Resize(..) => {}
        Event::Mouse(mouse) if app.mode == Mode::Typing => match mouse.kind {
            MouseEventKind::ScrollUp => view.scroll(-3),
            MouseEventKind::ScrollDown => view.scroll(3),
            _ => return false,
        },
        Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
            match (&app.mode, key.code) {
                (Mode::Typing, KeyCode::Up) => view.scroll(-1),
                (Mode::Typing, KeyCode::Down) => view.scroll(1),
                _ => {
                    view.follow_cursor();
                    app.handle_key(key);
                }
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, KeyModifiers, MouseEvent};
    use ratatui::backend::TestBackend;
    use std::fs;

    #[test]
    fn scrolling_only_moves_the_view_and_typing_resumes_immediately() {
        let dir = env::temp_dir().join(format!("scribe-scroll-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let book = dir.join("books/test");
        fs::create_dir_all(book.join("chapters")).unwrap();
        fs::write(
            book.join("info.json"),
            r#"{"id":"test","chapters":[{"id":"one"}]}"#,
        )
        .unwrap();
        fs::write(
            book.join("chapters/one.txt"),
            "First paragraph\nSecond paragraph\nThird paragraph\nFourth paragraph\nLast paragraph",
        )
        .unwrap();
        let mut app = App::new(dir.clone(), Some("test".into())).unwrap();
        app.paragraph_idx = 2;
        app.typer = typing::ParagraphTyper::new(&app.paragraphs[2], 2);
        let mut terminal = Terminal::new(TestBackend::new(60, 9)).unwrap();
        let mut view = ui::ReadingView::default();
        let mut center = |app: &App, view: &mut ui::ReadingView| {
            terminal.draw(|f| ui::draw(f, app, view)).unwrap();
            let buffer = terminal.backend().buffer();
            (0..60)
                .map(|x| buffer[(x, 4)].symbol())
                .collect::<String>()
                .trim()
                .to_owned()
        };
        let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        let wheel = |kind| {
            Event::Mouse(MouseEvent {
                kind,
                column: 1,
                row: 1,
                modifiers: KeyModifiers::NONE,
            })
        };
        assert_eq!(center(&app, &mut view), "Third paragraph ↵");
        handle_event(key(KeyCode::Up), &mut app, &mut view);
        handle_event(wheel(MouseEventKind::ScrollUp), &mut app, &mut view);
        assert_eq!(center(&app, &mut view), "First paragraph ↵");
        handle_event(key(KeyCode::Up), &mut app, &mut view);
        handle_event(key(KeyCode::Down), &mut app, &mut view);
        assert_eq!(center(&app, &mut view), "");
        handle_event(wheel(MouseEventKind::ScrollDown), &mut app, &mut view);
        assert_eq!(center(&app, &mut view), "Third paragraph ↵");
        for _ in 0..3 {
            handle_event(wheel(MouseEventKind::ScrollDown), &mut app, &mut view);
        }
        assert_eq!(center(&app, &mut view), "Last paragraph ↵");
        assert_eq!(
            (
                app.paragraph_idx,
                app.typer.cursor,
                app.keystrokes_since_save
            ),
            (2, 2, 0)
        );
        handle_event(key(KeyCode::Char('i')), &mut app, &mut view);
        assert_eq!(center(&app, &mut view), "Third paragraph ↵");
        assert_eq!(app.typer.cursor, 3);
        assert!(app.typer.mistakes.is_empty());
        handle_event(wheel(MouseEventKind::ScrollUp), &mut app, &mut view);
        handle_event(key(KeyCode::Esc), &mut app, &mut view);
        let reopened = App::new(dir.clone(), None).unwrap();
        assert_eq!((reopened.paragraph_idx, reopened.typer.cursor), (2, 3));
        fs::remove_dir_all(dir).unwrap();
    }
}
