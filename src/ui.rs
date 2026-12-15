use crate::app::{App, Mode};
use crate::typing::{find_cursor_line, wrap_paragraph};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

const MAX_TEXT_WIDTH: usize = 58;
const MIN_TEXT_WIDTH: usize = 24;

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

    // Lock the cursor line to the exact vertical center of the terminal
    let terminal_center_y = area.y + area.height / 2;
    let cursor_row = terminal_center_y
        .clamp(view_top, view_bottom - 1)
        .saturating_sub(view_top) as usize;
    let lines_above_needed = cursor_row;
    let lines_below_needed = view_height.saturating_sub(cursor_row + 1);

    let wrapped = wrap_paragraph(&app.typer.chars, wrap_width);
    let cursor_line_idx = find_cursor_line(&wrapped, app.typer.cursor);

    let render_active_line = |line: &crate::typing::WrappedLine| -> Line<'static> {
        let mut spans: Vec<Span<'static>> = Vec::with_capacity(line.end - line.start + 2);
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

        Line::from(spans)
    };

    // 1. Collect lines above the cursor (in reverse order, then flip)
    let mut above_rev: Vec<Line<'static>> = Vec::with_capacity(lines_above_needed);
    for line in wrapped[..cursor_line_idx].iter().rev() {
        if above_rev.len() >= lines_above_needed {
            break;
        }
        above_rev.push(render_active_line(line));
    }

    let mut prev_p = app.paragraph_idx;
    while above_rev.len() < lines_above_needed && prev_p > 0 {
        prev_p -= 1;
        above_rev.push(Line::default());
        if above_rev.len() >= lines_above_needed {
            break;
        }
        let p_chars: Vec<char> = app.paragraphs[prev_p].chars().collect();
        let p_wrapped = wrap_paragraph(&p_chars, wrap_width);
        for line in p_wrapped.iter().rev() {
            if above_rev.len() >= lines_above_needed {
                break;
            }
            let text: String = p_chars[line.start..line.end].iter().collect();
            let mut spans = vec![Span::styled(text, style_correct)];
            if line.ends_paragraph {
                spans.push(Span::styled(" ↵", style_correct));
            }
            above_rev.push(Line::from(spans));
        }
    }

    let mut all_lines: Vec<Line<'static>> = Vec::with_capacity(view_height);
    let top_pad = lines_above_needed.saturating_sub(above_rev.len());
    for _ in 0..top_pad {
        all_lines.push(Line::default());
    }
    above_rev.reverse();
    all_lines.extend(above_rev);

    // 2. Cursor line (always dead center vertically)
    if let Some(cur_line) = wrapped.get(cursor_line_idx) {
        all_lines.push(render_active_line(cur_line));
    }

    // 3. Collect lines below the cursor (rest of current paragraph + upcoming paragraphs)
    let mut below_count = 0usize;
    for line in wrapped.iter().skip(cursor_line_idx + 1) {
        if below_count >= lines_below_needed {
            break;
        }
        all_lines.push(render_active_line(line));
        below_count += 1;
    }

    let mut next_p = app.paragraph_idx + 1;
    while below_count < lines_below_needed && next_p < app.paragraphs.len() {
        all_lines.push(Line::default());
        below_count += 1;
        if below_count >= lines_below_needed {
            break;
        }
        let p_chars: Vec<char> = app.paragraphs[next_p].chars().collect();
        let p_wrapped = wrap_paragraph(&p_chars, wrap_width);
        for line in &p_wrapped {
            if below_count >= lines_below_needed {
                break;
            }
            let text: String = p_chars[line.start..line.end].iter().collect();
            let mut spans = vec![Span::styled(text, style_to_enter)];
            if line.ends_paragraph {
                spans.push(Span::styled(" ↵", style_to_enter));
            }
            all_lines.push(Line::from(spans));
            below_count += 1;
        }
        next_p += 1;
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
