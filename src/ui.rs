use crate::app::{App, Mode};
use crate::typing::{WrappedLine, find_cursor_line, wrap_paragraph};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

const MAX_TEXT_WIDTH: usize = 58;
const MIN_TEXT_WIDTH: usize = 24;

struct LayoutParagraph {
    first_row: usize,
    chars: Vec<char>,
    lines: Vec<WrappedLine>,
}

/// The center of the reading window is independent of the saved typing cursor.
#[derive(Default)]
pub struct ReadingView {
    book_id: String,
    chapter_id: String,
    width: usize,
    paragraphs: Vec<LayoutParagraph>,
    last_row: usize,
    cursor_row: usize,
    reading_row: Option<usize>,
}

impl ReadingView {
    fn layout(&mut self, app: &App, width: usize) {
        if self.width != width || self.book_id != app.book.id || self.chapter_id != app.chapter_id {
            self.width = width;
            self.book_id.clone_from(&app.book.id);
            self.chapter_id.clone_from(&app.chapter_id);
            self.follow_cursor();
            self.paragraphs.clear();
            let mut first_row = 0;
            // The typer still has an empty paragraph (↵) in an empty chapter.
            for idx in 0..app.paragraphs.len().max(1) {
                let text = app.paragraphs.get(idx).map_or("", String::as_str);
                let chars: Vec<_> = text.chars().collect();
                let lines = wrap_paragraph(&chars, width);
                self.last_row = first_row + lines.len() - 1;
                self.paragraphs.push(LayoutParagraph {
                    first_row,
                    chars,
                    lines,
                });
                first_row = self.last_row + 2; // One blank row between paragraphs.
            }
        }
        let active = &self.paragraphs[app.paragraph_idx];
        self.cursor_row = active.first_row + find_cursor_line(&active.lines, app.typer.cursor);
    }

    fn center(&self) -> usize {
        self.reading_row.unwrap_or(self.cursor_row)
    }

    pub fn scroll(&mut self, lines: isize) {
        self.reading_row = Some(
            self.center()
                .saturating_add_signed(lines)
                .min(self.last_row),
        );
    }

    pub fn follow_cursor(&mut self) {
        self.reading_row = None;
    }
}

pub fn draw(frame: &mut Frame, app: &App, view: &mut ReadingView) {
    match app.mode {
        Mode::Typing => draw_typing(frame, app, view),
        Mode::BookFinished => draw_finished(frame, app),
        Mode::BookPicker => draw_book_picker(frame, app),
        Mode::ChapterPicker => draw_chapter_picker(frame, app),
    }
}

fn draw_typing(frame: &mut Frame, app: &App, view: &mut ReadingView) {
    let area = frame.area();
    let term_w = area.width as usize;
    let term_h = area.height as usize;
    if term_w < 10 || term_h < 5 {
        return;
    }

    let reactive = (term_w * 6) / 10;
    let wrap_width = reactive
        .clamp(MIN_TEXT_WIDTH, MAX_TEXT_WIDTH)
        .min(term_w.saturating_sub(4));

    let block_w = (wrap_width + 2).min(term_w) as u16;
    let x = area.x + (area.width.saturating_sub(block_w)) / 2;

    let style_correct = Style::default().fg(Color::Green);
    let style_to_enter = Style::default().add_modifier(Modifier::DIM);
    let style_mistake = Style::default()
        .fg(Color::Red)
        .add_modifier(Modifier::UNDERLINED);
    let style_cursor = Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD);

    // Optional whisper header tucked gently at top, leaving full vertical canvas for prose
    let view_top = if app.state.show_header && term_h >= 8 {
        let header_text = format!("{} · {}", app.book.title, app.current_chapter_title());
        let header_line = Line::from(Span::styled(
            truncate_chars(&header_text, wrap_width),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::DIM),
        ));
        frame.render_widget(
            Paragraph::new(vec![header_line]),
            Rect::new(x, area.y + 1, block_w, 1),
        );
        area.y + 3
    } else {
        area.y + 1
    };

    let bottom_margin = if app.status_msg.is_some() { 2 } else { 1 };
    let view_bottom = area.y + area.height.saturating_sub(bottom_margin);
    if view_bottom <= view_top {
        return;
    }
    let view_height = (view_bottom - view_top) as usize;

    view.layout(app, wrap_width);
    let center_y = (area.y + area.height / 2).clamp(view_top, view_bottom - 1);
    let above = (center_y - view_top) as usize;
    let first = view.center().saturating_sub(above);
    let padding = above.saturating_sub(view.center());
    let end = first + view_height - padding;

    let render_active_line = |line: &WrappedLine| -> Line<'static> {
        let mut spans: Vec<Span<'static>> = Vec::with_capacity(line.end - line.start + 2);
        for idx in line.start..line.end {
            let ch = app.typer.chars[idx];
            let style = if idx < app.typer.cursor {
                if app.typer.mistakes.contains(&idx) {
                    style_mistake
                } else {
                    style_correct
                }
            } else if idx == app.typer.cursor {
                style_cursor
            } else {
                style_to_enter
            };
            spans.push(Span::styled(ch.to_string(), style));
        }

        if line.ends_paragraph {
            spans.push(Span::raw(" "));
            let enter_style = if app.typer.is_at_end() {
                style_cursor
            } else {
                style_to_enter
            };
            spans.push(Span::styled("↵", enter_style));
        }

        Line::from(spans)
    };

    // Only render visible rows, leaving paragraph gaps and margins blank.
    let mut all_lines = vec![Line::default(); view_height];
    let start = view
        .paragraphs
        .partition_point(|p| p.first_row + p.lines.len() <= first);
    for (idx, p) in view.paragraphs.iter().enumerate().skip(start) {
        if p.first_row >= end {
            break;
        }
        let from = first.saturating_sub(p.first_row);
        let to = (end - p.first_row).min(p.lines.len());
        for row in from..to {
            let line = &p.lines[row];
            all_lines[padding + (p.first_row + row - first)] = if idx == app.paragraph_idx {
                render_active_line(line)
            } else {
                let style = if idx < app.paragraph_idx {
                    style_correct
                } else {
                    style_to_enter
                };
                let mut text: String = p.chars[line.start..line.end].iter().collect();
                if line.ends_paragraph {
                    text.push_str(" ↵");
                }
                Line::from(Span::styled(text, style))
            };
        }
    }

    frame.render_widget(
        Paragraph::new(all_lines),
        Rect::new(x, view_top, block_w, view_height as u16),
    );

    if let Some(err) = &app.status_msg {
        let err_line = Line::from(Span::styled(
            truncate_chars(err, wrap_width),
            Style::default().fg(Color::Red),
        ));
        frame.render_widget(
            Paragraph::new(vec![err_line]),
            Rect::new(x, area.y + area.height - 1, block_w, 1),
        );
    }
}

fn draw_finished(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let lines = vec![
        Line::from(Span::styled(
            format!("finished {}", app.book.title),
            Style::default().fg(Color::Green),
        )),
        Line::default(),
        Line::from(Span::styled(
            "enter or ctrl+b to pick another book · esc to quit",
            Style::default().add_modifier(Modifier::DIM),
        )),
    ];
    let block_w = 54u16.min(area.width);
    let block_h = lines.len() as u16;
    let x = area.x + (area.width.saturating_sub(block_w)) / 2;
    let y = area.y + (area.height.saturating_sub(block_h)) / 2;
    frame.render_widget(Paragraph::new(lines), Rect::new(x, y, block_w, block_h));
}

fn draw_book_picker(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let term_w = area.width as usize;
    let term_h = area.height as usize;
    if term_w < 20 || term_h < 8 {
        return;
    }

    let width = ((term_w * 7) / 10).clamp(36, 72).min(term_w.saturating_sub(4));
    let max_rows = term_h.saturating_sub(10).clamp(4, 14);
    let total = app.filtered_books.len();

    let (win_start, win_end) = selection_window(total, app.book_cursor, max_rows);

    let faint_green = Style::default()
        .fg(Color::Green)
        .add_modifier(Modifier::DIM);
    let accent_green = Style::default().fg(Color::Green);
    let dim = Style::default().add_modifier(Modifier::DIM);
    let cyan_dim = Style::default()
        .fg(Color::Cyan)
        .add_modifier(Modifier::DIM);

    let mut lines: Vec<Line> = Vec::new();

    // Header line in typioca style
    let range_label = if total == 0 {
        "[0:0]".to_string()
    } else {
        format!("[{}-{}:{}]", win_start + 1, win_end, total)
    };
    let name = "  scribe";
    let header_pad = width.saturating_sub(name.len() + range_label.len());
    lines.push(Line::from(vec![
        Span::styled(name, faint_green),
        Span::raw(" ".repeat(header_pad)),
        Span::styled(range_label, dim),
    ]));
    lines.push(Line::default());

    // Search input line
    lines.push(Line::from(vec![
        Span::styled("  / ", accent_green),
        Span::raw(truncate_chars(&app.book_query, width.saturating_sub(6))),
        Span::styled(" ", Style::default().add_modifier(Modifier::REVERSED)),
    ]));
    lines.push(Line::default());

    if total == 0 {
        lines.push(Line::from(Span::styled("  no matching books", dim)));
    } else {
        for (idx, item) in app.filtered_books[win_start..win_end].iter().enumerate() {
            let abs_idx = win_start + idx;
            let selected = abs_idx == app.book_cursor;

            let suffix = if let Some(pct) = item.progress_pct {
                if pct >= 100 {
                    " ✓".to_string()
                } else {
                    format!(" {}%", pct)
                }
            } else if item.cached {
                " •".to_string()
            } else {
                String::new()
            };

            let inner_max = width.saturating_sub(4 + suffix.chars().count());
            let label = if item.author.is_empty() {
                truncate_chars(&item.title, inner_max)
            } else {
                let title_budget = (inner_max * 65) / 100;
                let t = truncate_chars(&item.title, title_budget.max(12));
                let used = t.chars().count();
                let author_budget = inner_max.saturating_sub(used + 3);
                if author_budget >= 4 {
                    format!("{} · {}", t, truncate_chars(&item.author, author_budget))
                } else {
                    truncate_chars(&item.title, inner_max)
                }
            };

            let mut spans = Vec::new();
            if selected {
                spans.push(Span::styled("> ", accent_green));
                spans.push(Span::styled(label, Style::default()));
                if !suffix.is_empty() {
                    spans.push(Span::styled(suffix, accent_green));
                }
                spans.push(Span::styled(" <", accent_green));
            } else {
                spans.push(Span::raw("  "));
                spans.push(Span::styled(label, if item.last_opened > 0 { Style::default() } else { dim }));
                if !suffix.is_empty() {
                    spans.push(Span::styled(suffix, cyan_dim));
                }
            }
            lines.push(Line::from(spans));
        }
    }

    if let Some(msg) = &app.status_msg {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            format!("  {}", truncate_chars(msg, width.saturating_sub(2))),
            cyan_dim,
        )));
    }

    let block_h = lines.len() as u16;
    let block_w = width.min(term_w) as u16;
    let x = area.x + (area.width.saturating_sub(block_w)) / 2;
    let y = area.y + (area.height.saturating_sub(block_h)) / 2;
    frame.render_widget(
        Paragraph::new(lines),
        Rect::new(x, y, block_w, block_h.min(area.height)),
    );
}

fn draw_chapter_picker(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let term_w = area.width as usize;
    let term_h = area.height as usize;
    if term_w < 20 || term_h < 8 {
        return;
    }

    let chapters = app.book.typeable_chapters();
    let width = ((term_w * 6) / 10).clamp(32, 60).min(term_w.saturating_sub(4));
    let max_rows = term_h.saturating_sub(8).clamp(4, 14);
    let total = chapters.len();
    let (win_start, win_end) = selection_window(total, app.chapter_cursor, max_rows);

    let completed = app
        .state
        .get_bookmark(&app.book.id)
        .map(|b| b.completed_chapters.as_slice())
        .unwrap_or(&[]);

    let faint_green = Style::default()
        .fg(Color::Green)
        .add_modifier(Modifier::DIM);
    let accent_green = Style::default().fg(Color::Green);
    let dim = Style::default().add_modifier(Modifier::DIM);

    let mut lines: Vec<Line> = Vec::new();
    let header = truncate_chars(&app.book.title, width.saturating_sub(14));
    let range_label = format!("[{}-{}:{}]", win_start + 1, win_end, total);
    let pad = width.saturating_sub(header.chars().count() + 2 + range_label.len());
    lines.push(Line::from(vec![
        Span::styled(format!("  {}", header), faint_green),
        Span::raw(" ".repeat(pad)),
        Span::styled(range_label, dim),
    ]));
    lines.push(Line::default());

    for (idx, ch) in chapters[win_start..win_end].iter().enumerate() {
        let abs_idx = win_start + idx;
        let selected = abs_idx == app.chapter_cursor;
        let is_current = ch.id == app.chapter_id;
        let is_done = completed.iter().any(|c| c == &ch.id);

        let mark = if is_done {
            " ✓"
        } else if is_current {
            " •"
        } else {
            ""
        };
        let label = truncate_chars(&ch.title, width.saturating_sub(4 + mark.chars().count()));

        let mut spans = Vec::new();
        if selected {
            spans.push(Span::styled("> ", accent_green));
            spans.push(Span::raw(label));
            if !mark.is_empty() {
                spans.push(Span::styled(mark, accent_green));
            }
            spans.push(Span::styled(" <", accent_green));
        } else {
            spans.push(Span::raw("  "));
            spans.push(Span::styled(
                label,
                if is_current { Style::default() } else { dim },
            ));
            if !mark.is_empty() {
                spans.push(Span::styled(mark, faint_green));
            }
        }
        lines.push(Line::from(spans));
    }

    let block_h = lines.len() as u16;
    let block_w = width.min(term_w) as u16;
    let x = area.x + (area.width.saturating_sub(block_w)) / 2;
    let y = area.y + (area.height.saturating_sub(block_h)) / 2;
    frame.render_widget(
        Paragraph::new(lines),
        Rect::new(x, y, block_w, block_h.min(area.height)),
    );
}

fn selection_window(total: usize, cursor: usize, max_rows: usize) -> (usize, usize) {
    if total <= max_rows {
        return (0, total);
    }
    let half = max_rows / 2;
    let start = if cursor <= half {
        0
    } else if cursor + max_rows - half >= total {
        total - max_rows
    } else {
        cursor - half
    };
    (start, (start + max_rows).min(total))
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}
