use crate::app::{App, Mode};
use crate::typing::{find_cursor_line, wrap_paragraph};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

const MAX_TEXT_WIDTH: usize = 58;
const MIN_TEXT_WIDTH: usize = 24;
const VISIBLE_LINES: usize = 5;

pub fn draw(frame: &mut Frame, app: &App) {
    match app.mode {
        Mode::Typing => draw_typing(frame, app),
        Mode::BookFinished => draw_finished(frame, app),
        Mode::BookPicker => draw_book_picker(frame, app),
        Mode::ChapterPicker => draw_chapter_picker(frame, app),
    }
}

fn draw_typing(frame: &mut Frame, app: &App) {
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

    let wrapped = wrap_paragraph(&app.typer.chars, wrap_width);
    let cursor_line = find_cursor_line(&wrapped, app.typer.cursor);

    // Keep 1 line of typed context above the cursor once past line 0, just like typioca
    let win_start = cursor_line.saturating_sub(1);
    let win_end = (win_start + VISIBLE_LINES).min(wrapped.len());

    let mut rendered_lines: Vec<Line> = Vec::new();

    if app.state.show_header {
        let header_text = format!("{} · {}", app.book.title, app.current_chapter_title());
        rendered_lines.push(Line::from(Span::styled(
            truncate_chars(&header_text, wrap_width),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::DIM),
        )));
        rendered_lines.push(Line::default());
    }

    let style_correct = Style::default().fg(Color::Green);
    let style_to_enter = Style::default().add_modifier(Modifier::DIM);
    let style_mistake = Style::default()
        .fg(Color::Red)
        .add_modifier(Modifier::UNDERLINED);
    let style_cursor = Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD);

    let mut body_line_count = 0usize;
    for line in &wrapped[win_start..win_end] {
        let mut spans: Vec<Span> = Vec::with_capacity(line.end - line.start + 2);
        for idx in line.start..line.end {
            let ch = app.typer.chars[idx];
            let (display, style) = if idx < app.typer.cursor {
                if app.typer.mistakes.contains(&idx) {
                    let glyph = if ch == ' ' { '·' } else { ch };
                    (glyph.to_string(), style_mistake)
                } else {
                    (ch.to_string(), style_correct)
                }
            } else if idx == app.typer.cursor {
                (ch.to_string(), style_cursor)
            } else {
                (ch.to_string(), style_to_enter)
            };
            spans.push(Span::styled(display, style));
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

        rendered_lines.push(Line::from(spans));
        body_line_count += 1;
    }

    // Softly preview the start of the next paragraph when room remains in the 5-line window
    if body_line_count + 2 <= VISIBLE_LINES {
        if let Some(next_para) = app.next_paragraph_preview() {
            let next_chars: Vec<char> = next_para.chars().collect();
            let next_wrapped = wrap_paragraph(&next_chars, wrap_width);
            rendered_lines.push(Line::default());
            body_line_count += 1;
            let remaining = VISIBLE_LINES.saturating_sub(body_line_count);
            for line in next_wrapped.iter().take(remaining) {
                let text: String = next_chars[line.start..line.end].iter().collect();
                rendered_lines.push(Line::from(Span::styled(text, style_to_enter)));
            }
        }
    }

    if let Some(err) = &app.status_msg {
        rendered_lines.push(Line::default());
        rendered_lines.push(Line::from(Span::styled(
            truncate_chars(err, wrap_width),
            Style::default().fg(Color::Red),
        )));
    }

    let block_h = rendered_lines.len() as u16;
    let block_w = (wrap_width + 2).min(term_w) as u16;
    let x = area.x + (area.width.saturating_sub(block_w)) / 2;
    let y = area.y + (area.height.saturating_sub(block_h)) / 2;

    let rect = Rect::new(x, y, block_w, block_h.min(area.height));
    frame.render_widget(Paragraph::new(rendered_lines), rect);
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
    let header_pad = width.saturating_sub(9 + range_label.len());
    lines.push(Line::from(vec![
        Span::styled("  tapioca", faint_green),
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
