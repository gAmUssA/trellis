//! Rendering. A dashboard look (ADR 0006): breadcrumb header with a status
//! dot, a strip of counts, a segmented bar of the board by status, then the
//! board itself. Below 80 columns cards take two lines and panels drop their
//! borders; from 110 columns an agents and events panel sits on the right.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph, Wrap};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{Agent, App, Load, Mark, Tone};
use crate::board::{Card, SectionKind, TreeRow};
use crate::model::{Bean, Priority, Status};
use crate::status::{AgentState, ProgramStatus};
use crate::theme::Theme;
use crate::time::format_age;

pub const WIDE_AT: u16 = 80;
pub const MIN_WIDTH: u16 = 30;
/// From this width the agents and events panel shows beside the board.
pub const SIDE_AT: u16 = 110;
/// Seconds after the last good check before the header calls the board stale.
pub const STALE_AFTER: i64 = 5;

/// Working-agent spinner, one frame per second.
const SPINNER: [&str; 4] = ["◐", "◓", "◑", "◒"];

/// Cut `s` to at most `max` display columns, ending in `…` when cut.
pub fn truncate(s: &str, max: usize) -> String {
    if s.width() <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let w = ch.width().unwrap_or(0);
        if used + w > max - 1 {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('…');
    out
}

/// Cut `s` from the left to at most `max` columns, starting with `…` when cut,
/// so the end of a path (the project) stays visible.
pub fn truncate_left(s: &str, max: usize) -> String {
    if s.width() <= max {
        return s.to_string();
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0;
    for ch in s.chars().rev() {
        let w = ch.width().unwrap_or(0);
        if used + w + 1 > max {
            break;
        }
        kept.push(ch);
        used += w;
    }
    let tail: String = kept.into_iter().rev().collect();
    format!("…{tail}")
}

/// Pad `s` with spaces to exactly `w` columns (truncating first if needed).
fn fit(s: &str, w: usize) -> String {
    let t = truncate(s, w);
    let pad = w.saturating_sub(t.width());
    format!("{t}{}", " ".repeat(pad))
}

/// Right-align `s` in `w` columns.
fn fit_right(s: &str, w: usize) -> String {
    let t = truncate(s, w);
    format!("{}{t}", " ".repeat(w.saturating_sub(t.width())))
}

fn line_width(spans: &[Span]) -> usize {
    spans.iter().map(|s| s.content.width()).sum()
}

/// Spans on the left, spans flush right, filled to `width`.
fn spread(mut left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>> {
    let gap = width.saturating_sub(line_width(&left) + line_width(&right));
    left.push(Span::raw(" ".repeat(gap)));
    left.extend(right);
    left
}

/// `HH:MM:SS` of an epoch time shifted by `offset` seconds.
pub fn clock(epoch: i64, offset: i64) -> String {
    let t = (epoch + offset).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// Ease-out cubic: fast start, gentle landing.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Split `width` cells among `counts` in proportion, scaled by `progress`;
/// largest remainders get the leftover cells, so the parts sum exactly.
pub fn bar_widths(counts: &[usize], width: usize, progress: f32) -> Vec<usize> {
    let total: usize = counts.iter().sum();
    if total == 0 || width == 0 {
        return vec![0; counts.len()];
    }
    let filled = ((width as f32) * progress.clamp(0.0, 1.0)).round() as usize;
    let exact: Vec<f32> = counts
        .iter()
        .map(|&c| c as f32 * filled as f32 / total as f32)
        .collect();
    let mut out: Vec<usize> = exact.iter().map(|e| e.floor() as usize).collect();
    let mut left = filled - out.iter().sum::<usize>();
    let mut order: Vec<usize> = (0..counts.len()).filter(|&i| counts[i] > 0).collect();
    order.sort_by(|&a, &b| (exact[b] - exact[b].floor()).total_cmp(&(exact[a] - exact[a].floor())));
    for i in order.into_iter().cycle() {
        if left == 0 {
            break;
        }
        out[i] += 1;
        left -= 1;
    }
    out
}

fn priority_style(t: &Theme, p: &Priority) -> Style {
    match p {
        Priority::Critical => Style::new().fg(t.bad).add_modifier(Modifier::BOLD),
        Priority::High | Priority::Other(_) => Style::new().fg(t.warn),
        _ => t.dimmed(),
    }
}

/// `!!` / `!` for urgent beans, the raw word for unknown priorities.
fn priority_mark(p: &Priority) -> Option<String> {
    match p {
        Priority::Critical => Some("!!".into()),
        Priority::High => Some("!".into()),
        Priority::Other(s) => Some(s.clone()),
        _ => None,
    }
}

fn status_dot(app: &App, now: i64) -> Vec<Span<'static>> {
    let t = &app.theme;
    let (color, word) = match (&app.load, app.loaded_at) {
        (Load::Loading, _) => (t.dim, "LOADING".to_string()),
        (Load::Failed(_), _) => (t.bad, "ERROR".to_string()),
        (Load::Ready, Some(at)) if now - at >= STALE_AFTER => (t.warn, format!("STALE {}", format_age(at, now))),
        (Load::Ready, _) => (t.ok, "LIVE".to_string()),
    };
    vec![
        Span::styled("● ", Style::new().fg(color)),
        Span::styled(word, Style::new().fg(color)),
    ]
}

/// The counts strip and bar: (wide label, narrow label, count, section).
fn counts(app: &App) -> Vec<(&'static str, &'static str, usize, SectionKind)> {
    let c = &app.board.counts;
    vec![
        ("NEEDS YOU", "WAIT", c.needs_you, SectionKind::NeedsYou),
        ("IN PROGRESS", "DOING", c.in_progress, SectionKind::InProgress),
        ("UP NEXT", "NEXT", c.up_next, SectionKind::UpNext),
        ("BLOCKED", "BLOCK", c.blocked, SectionKind::Blocked),
        ("DRAFT", "DRAFT", c.draft, SectionKind::Draft),
        ("DONE", "DONE", c.done, SectionKind::Done),
    ]
}

pub fn render(frame: &mut Frame, app: &mut App, now: i64) {
    let area = frame.area();
    let t = app.theme;
    frame.render_widget(Block::new().style(Style::new().bg(t.bg).fg(t.text)), area);
    if area.width < MIN_WIDTH {
        let msg = Paragraph::new(format!("Widen the pane to {MIN_WIDTH} columns"))
            .style(t.dimmed())
            .wrap(Wrap { trim: true });
        frame.render_widget(msg, area);
        return;
    }
    let wide = area.width >= WIDE_AT;
    let margin: u16 = if wide { 2 } else { 1 };
    let inner = Rect {
        x: area.x + margin,
        width: area.width - 2 * margin,
        ..area
    };
    let w = inner.width as usize;
    let ready = app.load == Load::Ready;
    // Short panes drop the counts strip and the bar first.
    let roomy = area.height >= if wide { 24 } else { 18 };

    let mut top: Vec<Line> = Vec::new();
    if wide {
        top.push(Line::raw(""));
    }
    top.push(header(app, wide, w, now));
    top.push(Line::from(Span::styled("─".repeat(w), t.faintly())));
    if let Some(usage) = app.usage.as_ref().filter(|_| roomy) {
        top.push(usage_strip(app, usage, wide, w, now));
    }
    let mut tiles = vec![];
    if ready && roomy && !app.board.is_empty() {
        let (lines, hits) = count_strip(app, wide, w);
        let row = top.len() as u16;
        tiles = hits
            .into_iter()
            .map(|(x, width, kind)| crate::app::TileHit {
                x: inner.x + x as u16,
                y: area.y + row,
                width: width as u16,
                height: 2,
                kind,
            })
            .collect();
        top.extend(lines);
        if wide {
            top.push(Line::raw(""));
            let total: usize = counts(app).iter().map(|(_, _, n, _)| n).sum();
            let right = format!("{total} beans · {} scrapped", app.board.counts.scrapped);
            top.push(Line::from(spread(
                vec![Span::styled("BOARD, BY STATUS", t.dimmed())],
                vec![Span::styled(right, t.dimmed())],
                w,
            )));
        }
        let bar = status_bar(app, w);
        top.push(bar.clone());
        if wide {
            top.push(bar);
            top.push(legend(app, w));
        }
        top.push(Line::raw(""));
    }
    let top_h = (top.len() as u16).min(area.height);
    tiles.retain(|h| h.y + h.height <= area.y + top_h);
    app.tiles = tiles;
    frame.render_widget(Paragraph::new(top), Rect { height: top_h, ..inner });

    let foot_h: u16 = if area.height > top_h + 1 { 1 } else { 0 };
    let gap: u16 = if wide && area.height > top_h + 2 { 1 } else { 0 };
    let body = Rect {
        y: area.y + top_h,
        height: area.height.saturating_sub(top_h + foot_h + gap),
        ..inner
    };
    if foot_h == 1 {
        let foot = Rect {
            y: area.y + area.height - 1,
            height: 1,
            ..inner
        };
        frame.render_widget(Paragraph::new(footer_line(app, wide, w, now)), foot);
    }
    app.page = body.height as usize;
    app.cards.clear();
    app.detail.area = None;
    let detail_open = app.detail.open && app.selection.selected.is_some();

    match &app.load {
        Load::Loading => centered_note(
            frame,
            body,
            vec![Line::from(Span::styled(
                format!("Loading beans from {}…", app.project_path),
                t.dimmed(),
            ))],
        ),
        Load::Failed(err) => error_box(frame, body, &err.to_string(), &t),
        Load::Ready if app.detail.rounds => rounds_panel(frame, body, app, now),
        Load::Ready if app.board.is_empty() => centered_note(
            frame,
            body,
            vec![
                Line::from(Span::styled("No beans yet.", t.plain())),
                Line::from(Span::styled("Create one: beans create \"Title\" -t task", t.dimmed())),
            ],
        ),
        Load::Ready if detail_open && area.width >= SIDE_AT => {
            let side_w = (area.width * 9 / 20).clamp(44, 90);
            let board = Rect {
                width: body.width.saturating_sub(side_w + 1),
                ..body
            };
            let side = Rect {
                x: board.x + board.width + 1,
                width: side_w,
                ..body
            };
            board_panel(frame, board, app, now);
            detail_panel(frame, side, app, now);
        }
        Load::Ready if detail_open => detail_panel(frame, body, app, now),
        Load::Ready if area.width >= SIDE_AT => {
            let side_w = (area.width / 3).clamp(34, 42);
            let board = Rect {
                width: body.width.saturating_sub(side_w + 1),
                ..body
            };
            let side = Rect {
                x: board.x + board.width + 1,
                width: side_w,
                ..body
            };
            board_panel(frame, board, app, now);
            side_panel(frame, side, app, now);
        }
        Load::Ready if wide => board_panel(frame, body, app, now),
        Load::Ready => {
            let rows = narrow_rows(app, w, now);
            draw_rows(frame, body, app, rows);
        }
    }

    if app.show_help {
        help_overlay(frame, area, &t);
    }
}

fn header(app: &App, wide: bool, w: usize, now: i64) -> Line<'static> {
    let t = &app.theme;
    let right = status_dot(app, now);
    let sep = if wide { "  /  " } else { " / " };
    // The project name gives way before the status dot does.
    let room = w.saturating_sub(5 + sep.width() + line_width(&right) + 1);
    let mut left = vec![
        Span::styled("BEANS", t.strong()),
        Span::styled(sep, t.faintly()),
        Span::styled(truncate(&app.project_name, room), t.plain()),
    ];
    if wide {
        let room = w.saturating_sub(line_width(&left) + line_width(&right) + 3 + 2);
        if room >= 8 {
            left.push(Span::styled(
                format!(" · {}", truncate_left(&app.project_path, room)),
                t.dimmed(),
            ));
        }
    }
    Line::from(spread(left, right, w))
}

/// Two lines: labels over animated counts, columns split by thin rules.
/// Also returns each tile's columns (offset, width) for clicks. With a
/// filter set, its tile is underlined and the others dimmed.
fn count_strip(app: &App, wide: bool, w: usize) -> (Vec<Line<'static>>, Vec<(usize, usize, SectionKind)>) {
    let t = &app.theme;
    let filter = app.selection.filter;
    let items: Vec<_> = counts(app)
        .into_iter()
        .filter(|(_, _, n, k)| {
            *n > 0
                || filter == Some(*k)
                || matches!(k, SectionKind::InProgress | SectionKind::UpNext | SectionKind::Done)
        })
        .collect();
    let col = (w / items.len().max(1)).max(6);
    let mut labels = vec![];
    let mut values = vec![];
    let mut hits = vec![];
    let mut x = 0;
    for (i, (long, short, n, kind)) in items.iter().enumerate() {
        let sep = if i == 0 {
            ""
        } else if wide {
            "│ "
        } else {
            " "
        };
        let label = if wide { *long } else { *short };
        let shown = (*n as f32 * ease(app.anim)).round() as usize;
        let active = filter == Some(*kind);
        let dim = filter.is_some() && !active;
        let mut label_style = Style::new().fg(t.section(*kind));
        let mut value_style = match kind {
            SectionKind::NeedsYou => Style::new().fg(t.warn).add_modifier(Modifier::BOLD),
            _ => t.strong(),
        };
        if active {
            label_style = label_style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        } else if dim {
            label_style = label_style.add_modifier(Modifier::DIM);
            value_style = t.dimmed();
        }
        let cell = col.saturating_sub(sep.width());
        let marked = if active && label.width() + 2 <= cell {
            format!("{label} ▾")
        } else {
            label.to_string()
        };
        labels.push(Span::styled(sep.to_string(), t.faintly()));
        labels.push(Span::styled(fit(&marked, cell), label_style));
        values.push(Span::styled(sep.to_string(), t.faintly()));
        values.push(Span::styled(fit(&shown.to_string(), cell), value_style));
        hits.push((x + sep.width(), cell, *kind));
        x += col;
    }
    (vec![Line::from(labels), Line::from(values)], hits)
}

/// The board as one bar: a segment per section, sized by bean count.
fn status_bar(app: &App, w: usize) -> Line<'static> {
    let t = &app.theme;
    let items = counts(app);
    let nums: Vec<usize> = items.iter().map(|(_, _, n, _)| *n).collect();
    let widths = bar_widths(&nums, w, ease(app.anim));
    let mut spans = vec![];
    for ((_, _, _, kind), cells) in items.iter().zip(&widths) {
        if *cells > 0 {
            spans.push(Span::styled("█".repeat(*cells), Style::new().fg(t.section(*kind))));
        }
    }
    let used: usize = widths.iter().sum();
    spans.push(Span::styled("·".repeat(w.saturating_sub(used)), t.faintly()));
    Line::from(spans)
}

fn legend(app: &App, w: usize) -> Line<'static> {
    let t = &app.theme;
    let mut spans = vec![];
    for (long, _, n, kind) in counts(app) {
        if n == 0 {
            continue;
        }
        spans.push(Span::styled("■ ", Style::new().fg(t.section(kind))));
        spans.push(Span::styled(format!("{}   ", long.to_lowercase()), t.dimmed()));
    }
    let line = Line::from(spans);
    if line.width() > w { Line::raw("") } else { line }
}

/// One line of agent subscription usage. A figure that is stale, expired or
/// missing shows as `?`, never as free capacity.
fn usage_strip(app: &App, usage: &crate::usage::Usage, wide: bool, w: usize, now: i64) -> Line<'static> {
    let t = &app.theme;
    let mut spans = vec![Span::styled(if wide { "USAGE   " } else { "USE " }, t.dimmed())];
    if let Some(err) = &usage.error {
        spans.push(Span::styled(
            truncate(&format!("unknown · {err}"), w.saturating_sub(8)),
            Style::new().fg(t.warn),
        ));
        return Line::from(spans);
    }
    if usage.providers.is_empty() {
        spans.push(Span::styled("unknown · no agent accounts", t.dimmed()));
        return Line::from(spans);
    }
    let mut used = line_width(&spans);
    for (i, p) in usage.providers.iter().enumerate() {
        let mut piece: Vec<Span<'static>> = vec![];
        if i > 0 {
            piece.push(Span::raw(if wide { "   " } else { " · " }));
        }
        piece.push(Span::styled(p.name.clone(), t.plain()));
        match p.known(now) {
            Some(share) => {
                let pct = (share * 100.0).round() as usize;
                let color = if pct >= 85 {
                    t.bad
                } else if pct >= 60 {
                    t.warn
                } else {
                    t.accent
                };
                if wide {
                    let cells = 6;
                    let filled = ((share * cells as f64).round() as usize).min(cells);
                    piece.push(Span::raw(" "));
                    piece.push(Span::styled("█".repeat(filled), Style::new().fg(color)));
                    piece.push(Span::styled("·".repeat(cells - filled), t.faintly()));
                }
                piece.push(Span::styled(format!(" {pct}%"), Style::new().fg(color)));
                if wide && let Some(win) = &p.window {
                    piece.push(Span::styled(format!(" {win}"), t.dimmed()));
                }
            }
            None => {
                piece.push(Span::styled(" ?", t.dimmed()));
                if wide && let Some(why) = p.reason.as_deref().or(p.stale.then_some("stale")) {
                    piece.push(Span::styled(format!(" {why}"), t.dimmed()));
                }
            }
        }
        let width = line_width(&piece);
        if used + width > w {
            spans.push(Span::styled(" …", t.dimmed()));
            break;
        }
        used += width;
        spans.extend(piece);
    }
    Line::from(spans)
}

fn footer_line(app: &App, wide: bool, w: usize, now: i64) -> Line<'static> {
    let t = &app.theme;
    if app.detail.rounds {
        return Line::from(Span::styled(
            truncate("↑↓ scroll   R / esc back   q quit", w),
            t.dimmed(),
        ));
    }
    if let Some(bean) = &app.close_armed {
        let short = crate::board::short_id(bean, app.prefix.as_deref());
        if app.launching.as_ref().is_some_and(|l| l.bean == *bean) {
            return Line::from(Span::styled(
                truncate(&format!("X again cancels {short}'s team start"), w),
                Style::new().fg(t.warn),
            ));
        }
        let what = if app.retro_needed.contains(bean) {
            "team, saving a closing retrospective first"
        } else if app.agents.get(bean).is_some_and(|a| a.task.is_some()) || app.pending_teams.contains_key(bean) {
            "team (its worktree stays)"
        } else {
            "agent tab"
        };
        return Line::from(Span::styled(
            truncate(&format!("X again closes {short}'s {what}"), w),
            Style::new().fg(t.warn),
        ));
    }
    if let Some(n) = app.live_notice(now) {
        let color = match n.tone {
            Tone::Info => t.accent,
            Tone::Warn => t.warn,
            Tone::Bad => t.bad,
        };
        return Line::from(Span::styled(truncate(&n.text, w), Style::new().fg(color)));
    }
    if let Some(msg) = &app.rex_error {
        return Line::from(Span::styled(
            truncate(&format!("agents unknown: {msg}"), w),
            Style::new().fg(t.warn),
        ));
    }
    if let Some((msg, at)) = &app.refresh_error {
        let text = format!("refresh failed {} ago: {msg}", format_age(*at, now));
        return Line::from(Span::styled(truncate(&text, w), Style::new().fg(t.warn)));
    }
    if let Some(kind) = app.selection.filter.filter(|_| app.load == Load::Ready) {
        let name = counts(app)
            .into_iter()
            .find(|(_, _, _, k)| *k == kind)
            .map_or("", |(long, _, _, _)| long);
        let text = if wide {
            format!(
                "showing {} only · click its tile again or 0 to show all",
                name.to_lowercase()
            )
        } else {
            format!("{} only · 0 all", name.to_lowercase())
        };
        return Line::from(Span::styled(truncate(&text, w), Style::new().fg(t.accent)));
    }
    let keys: &[(&str, &str)] = match (&app.load, wide) {
        (Load::Ready, _) if app.detail.open => &[
            ("↑↓", "next bean"),
            ("^d ^u", "scroll"),
            ("esc", "close"),
            ("⏎", "start/jump"),
            ("?", "keys"),
        ],
        (Load::Ready, _) if app.usage.as_ref().is_some_and(|u| !u.rounds.is_empty()) => &[
            ("R", "rounds"),
            ("␣", "read"),
            ("n", "waiting"),
            ("⏎", "start/jump"),
            ("?", "keys"),
            ("q", "quit"),
        ],
        (Load::Ready, true) => &[
            ("↑↓", "select"),
            ("⏎", "start/jump"),
            ("␣", "read"),
            ("t", if app.selection.tree { "by status" } else { "tree" }),
            ("n", "next waiting"),
            (
                "z",
                if app.selection.show_done {
                    "hide done"
                } else {
                    "show done"
                },
            ),
            ("?", "keys"),
            ("q", "quit"),
        ],
        (Load::Ready, false) if app.board.counts.needs_you > 0 => {
            &[("↑↓", "select"), ("⏎", "start"), ("n", "waiting"), ("?", "keys")]
        }
        (Load::Ready, false) => &[("↑↓", "select"), ("⏎", "start"), ("␣", "read"), ("?", "keys")],
        (Load::Loading, _) => &[("q", "quit")],
        _ => &[("r", "retry"), ("q", "quit")],
    };
    let right = if wide {
        vec![Span::styled(clock(now, app.tz_offset), t.dimmed())]
    } else {
        vec![]
    };
    let budget = w.saturating_sub(line_width(&right) + 2);
    let gap = if wide { "    " } else { "  " };
    let mut spans = vec![];
    let mut used = 0;
    for (i, (k, label)) in keys.iter().enumerate() {
        let piece = (if i == 0 { 0 } else { gap.width() }) + k.width() + 1 + label.width();
        if used + piece > budget {
            break;
        }
        if i > 0 {
            spans.push(Span::raw(gap));
        }
        spans.push(Span::styled(k.to_string(), t.plain()));
        spans.push(Span::styled(format!(" {label}"), t.dimmed()));
        used += piece;
    }
    Line::from(spread(spans, right, w))
}

fn centered_note(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>) {
    let h = lines.len() as u16;
    let y = area.y + area.height.saturating_sub(h) / 2;
    let rect = Rect {
        y,
        height: h.min(area.height),
        ..area
    };
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        rect,
    );
}

/// Lines `text` takes when greedily word-wrapped to `width` columns.
pub fn wrapped_lines(text: &str, width: usize) -> usize {
    let width = width.max(1);
    let mut lines = 1;
    let mut used = 0;
    for word in text.split_whitespace() {
        let w = word.width();
        let need = if used == 0 { w } else { used + 1 + w };
        if need <= width {
            used = need;
        } else {
            lines += 1 + w.saturating_sub(1) / width;
            used = if w > width { w % width } else { w };
        }
    }
    lines
}

/// A thin square-bordered panel with an inset uppercase title.
fn panel<'a>(title: &str, t: &Theme) -> Block<'a> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(t.faintly())
        .title(Span::styled(format!(" {title} "), t.dimmed()))
        .padding(Padding::horizontal(1))
}

fn error_box(frame: &mut Frame, area: Rect, message: &str, t: &Theme) {
    // Border and one column of padding on each side.
    let chrome = 4u16;
    let w = (message.width() as u16 + chrome)
        .min(area.width.saturating_sub(2))
        .max(20.min(area.width));
    let text_w = w.saturating_sub(chrome) as usize;
    let h = (wrapped_lines(message, text_w) as u16 + 2).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + area.height.saturating_sub(h) / 2,
        width: w,
        height: h,
    };
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(Style::new().fg(t.bad))
        .padding(Padding::horizontal(1))
        .title(Span::styled(" CAN'T LOAD BEANS ", Style::new().fg(t.bad)));
    let text = Paragraph::new(message.to_string())
        .style(t.plain())
        .wrap(Wrap { trim: true })
        .block(block);
    frame.render_widget(text, rect);
}

fn help_overlay(frame: &mut Frame, area: Rect, t: &Theme) {
    let rows = [
        ("↑ ↓  k j", "move"),
        ("g G", "first / last"),
        ("^u ^d", "half page"),
        ("Tab ⇧Tab", "next / prev section"),
        ("Enter", "start agent or jump to it"),
        ("Space o", "read / close the bean"),
        ("^d ^u", "scroll the open bean"),
        ("R", "recorded Rex rounds"),
        ("t", "tree by parent / by status"),
        ("f", "only this branch / all"),
        ("p", "go to the parent bean"),
        ("n", "next agent that needs you"),
        ("z", "show / hide done"),
        ("1-6", "one section; again all"),
        ("0  Esc", "all sections"),
        ("click", "a tile: only its section"),
        ("click", "a card: read it"),
        ("X X", "close agent / cancel start"),
        ("r", "reload now"),
        ("q", "quit"),
    ];
    let lines: Vec<Line> = rows
        .iter()
        .map(|(k, v)| {
            Line::from(vec![
                Span::styled(format!("{k:<10}"), t.plain()),
                Span::styled(v.to_string(), t.dimmed()),
            ])
        })
        .collect();
    let w = 40.min(area.width);
    let h = (lines.len() as u16 + 2).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    };
    let block = panel("KEYS", t)
        .border_style(Style::new().fg(t.accent))
        .title_bottom(Span::styled(" any key closes ", t.dimmed()))
        .style(Style::new().bg(t.bg));
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}

fn agent_glyph(t: &Theme, state: Option<&AgentState>, now: i64) -> (&'static str, Style) {
    match state {
        None => ("◌", Style::new().fg(t.accent)),
        Some(AgentState::Working) => (SPINNER[now.rem_euclid(4) as usize], Style::new().fg(t.accent)),
        Some(AgentState::Blocked) => ("⚑", Style::new().fg(t.warn).add_modifier(Modifier::BOLD)),
        Some(AgentState::Error) => ("✗", Style::new().fg(t.bad).add_modifier(Modifier::BOLD)),
        Some(AgentState::Done) => ("✓", Style::new().fg(t.ok)),
        Some(AgentState::Idle) => ("·", t.dimmed()),
    }
}

/// The agent slot at a card's right edge: two cells, blank without an agent.
fn agent_slot(t: &Theme, agent: Option<&Agent>, now: i64) -> Span<'static> {
    let Some(agent) = agent else { return Span::raw("  ") };
    if agent.block_id.is_empty() {
        // A team still starting: a dim spinner until its worker is seated.
        return Span::styled(format!("{} ", SPINNER[now.rem_euclid(4) as usize]), t.dimmed());
    }
    let (glyph, style) = agent_glyph(t, agent.status().map(|s| &s.state), now);
    Span::styled(format!("{glyph} "), style)
}

/// What a waiting agent says, for cards in NEEDS YOU: its message, or its
/// kind (permission, question, auth) when it sent none.
fn waiting_text(status: &ProgramStatus) -> String {
    let failed = status.state == AgentState::Error;
    let what = status
        .msg
        .clone()
        .or_else(|| status.kind.clone())
        .unwrap_or_else(|| if failed { "failed".into() } else { "waiting".into() });
    format!("{} {what}", if failed { "✗" } else { "⚑" })
}

fn waiting_style(t: &Theme, status: &ProgramStatus) -> Style {
    Style::new().fg(if status.state == AgentState::Error {
        t.bad
    } else {
        t.warn
    })
}

/// A body row: a section header, one line of a card, or a note.
struct Row {
    line: Line<'static>,
    card: Option<String>,
}

/// Pad a card line to full width and mark a selected card: accent bar,
/// raised background, brighter bold text.
fn finish(t: &Theme, mut spans: Vec<Span<'static>>, selected: bool, w: usize) -> Line<'static> {
    let used = line_width(&spans);
    if used < w {
        spans.push(Span::raw(" ".repeat(w - used)));
    }
    if selected {
        for (i, s) in spans.iter_mut().enumerate() {
            s.style = s.style.bg(t.sel_bg);
            if i == 0 {
                continue;
            }
            if s.style.fg == Some(t.dim) {
                s.style.fg = Some(t.text);
            }
            s.style = s.style.add_modifier(Modifier::BOLD);
        }
    }
    Line::from(spans)
}

fn bar_span(t: &Theme, selected: bool) -> Span<'static> {
    if selected {
        Span::styled("▌", Style::new().fg(t.accent))
    } else {
        Span::raw(" ")
    }
}

/// Narrow section header: `■ IN PROGRESS ───────── 2`.
fn narrow_section(t: &Theme, kind: SectionKind, count: usize, show_done: bool, w: usize) -> Line<'static> {
    let color = t.section(kind);
    let left = vec![
        Span::styled("■ ", Style::new().fg(color)),
        Span::styled(
            kind.title().to_string(),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
    ];
    let tail = if kind == SectionKind::Done {
        format!(" {count}  z {}", if show_done { "▾" } else { "▸" })
    } else {
        format!(" {count}")
    };
    let rule = w.saturating_sub(line_width(&left) + tail.width());
    let mut spans = left;
    spans.push(Span::styled("─".repeat(rule), t.faintly()));
    spans.push(Span::styled(tail, t.dimmed()));
    Line::from(spans)
}

fn narrow_card(
    app: &App,
    card: &Card,
    kind: SectionKind,
    selected: bool,
    w: usize,
    agent: Option<&Agent>,
    now: i64,
) -> [Line<'static>; 2] {
    let t = &app.theme;
    let dim = card.priority == Priority::Deferred;
    let l1 = vec![
        bar_span(t, selected),
        Span::styled(card.kind.glyph().to_string(), Style::new().fg(t.section(kind))),
        Span::raw(" "),
        Span::styled(
            truncate(&card.title, w.saturating_sub(4)),
            if dim { t.dimmed() } else { t.plain() },
        ),
    ];
    let sep = || Span::styled(" · ", t.faintly());
    let mut meta = vec![
        bar_span(t, selected),
        Span::raw("  "),
        Span::styled(card.short_id.clone(), t.dimmed()),
        sep(),
    ];
    if let Some(status) = agent.and_then(Agent::status).filter(|s| s.state.needs_you()) {
        // A waiting card's second line is what its agent asks.
        let room = w.saturating_sub(line_width(&meta) + 3);
        meta.push(Span::styled(
            truncate(&waiting_text(status), room),
            waiting_style(t, status),
        ));
    } else {
        if let Some(round) = app.round(&card.id) {
            meta.push(Span::styled(round.summary(), round_style(t, round)));
        } else {
            meta.push(Span::styled(card.kind.label().to_string(), t.dimmed()));
        }
        if let Some((d, n)) = card.checklist {
            meta.push(sep());
            meta.push(Span::styled(check_text(d, n), checklist_style(t, d, n)));
        }
        if let Some(m) = priority_mark(&card.priority) {
            meta.push(sep());
            meta.push(Span::styled(m, priority_style(t, &card.priority)));
        }
        if let Some(s) = &card.odd_status {
            meta.push(sep());
            meta.push(Span::styled(s.clone(), Style::new().fg(t.warn)));
        }
        if let Some(b) = &card.blocker {
            meta.push(sep());
            meta.push(Span::styled(format!("⛓ {b}"), Style::new().fg(t.warn)));
        }
        meta.push(sep());
        meta.push(Span::styled(card.age.clone(), t.dimmed()));
        if let Some(m) = &card.milestone {
            // What the line has left: the title, or the id when a cut title
            // would not tell one milestone from the next.
            let room = w.saturating_sub(line_width(&meta) + 3 + AGENT_W);
            let title = format!("◆ {}", m.title);
            let id = format!("◆ {}", m.short_id);
            let text = if room >= MILESTONE_MIN || title.width() <= room {
                Some(truncate(&title, room))
            } else {
                (id.width() <= room).then_some(id)
            };
            if let Some(text) = text {
                meta.push(sep());
                meta.push(Span::styled(text, t.dimmed()));
            }
        }
    }
    let meta = spread(meta, vec![agent_slot(t, agent, now)], w);
    [finish(t, l1, selected, w), finish(t, meta, selected, w)]
}

/// Room the agent slot and a gap keep at the end of a narrow card's second line.
const AGENT_W: usize = 3;
/// Fewest columns worth cutting a milestone's title to.
const MILESTONE_MIN: usize = 14;

fn nothing_next(app: &App, w: usize) -> String {
    let mut note = String::from("  Nothing up next.");
    if !app.selection.show_done && app.board.counts.done > 0 {
        note.push_str(&format!(" z shows {} done.", app.board.counts.done));
    }
    truncate(&note, w)
}

/// The agent a card shows: its live agent, or a placeholder while its team starts.
fn card_agent<'a>(app: &'a App, id: &str, starting: &'a Agent) -> Option<&'a Agent> {
    app.agents
        .get(id)
        .or_else(|| app.launching.as_ref().filter(|l| l.bean == id).map(|_| starting))
}

/// Rails and the branch into a tree row: `│ ├╴`. Empty for a root.
fn guides(r: &TreeRow) -> String {
    if r.depth == 0 {
        return String::new();
    }
    let mut g: String = r.rails.iter().map(|&on| if on { "│ " } else { "  " }).collect();
    g.push_str(if r.last { "└╴" } else { "├╴" });
    g
}

/// What sits under a tree row's guides on its later lines: the rails only.
fn guides_below(r: &TreeRow) -> String {
    if r.depth == 0 {
        return String::new();
    }
    let mut g: String = r.rails.iter().map(|&on| if on { "│ " } else { "  " }).collect();
    g.push_str(if r.last { "  " } else { "│ " });
    g
}

/// `▾ 2/5` for a bean with children: how many of them are done.
fn rollup(t: &Theme, r: &TreeRow) -> Option<(String, Style)> {
    let (done, total) = r.children;
    (total > 0).then(|| (rollup_text(done, total), checklist_style(t, done, total)))
}

/// The focused bean above a focused tree: `▸ in m1a0 Milestone 1`.
fn focus_line(app: &App, w: usize) -> Option<Line<'static>> {
    let t = &app.theme;
    let id = app.selection.focus.as_deref()?;
    let short = crate::board::short_id(id, app.prefix.as_deref());
    let title = app.beans.iter().find(|b| b.id == id).map_or("", |b| b.title.as_str());
    let text = format!("▸ only {short} {title}");
    let hint = "  esc: all";
    let room = w.saturating_sub(hint.width());
    Some(Line::from(vec![
        Span::styled(truncate(&text, room), Style::new().fg(t.accent)),
        Span::styled(hint, t.dimmed()),
    ]))
}

fn empty_tree_note(app: &App, w: usize) -> Line<'static> {
    let mut note = String::from("  Nothing open here.");
    if !app.selection.show_done {
        note.push_str(" z shows done.");
    }
    Line::from(Span::styled(truncate(&note, w), app.theme.dimmed()))
}

fn narrow_tree_rows(app: &App, w: usize, now: i64) -> Vec<Row> {
    let t = &app.theme;
    let starting = Agent::default();
    let selected = app.selection.selected.as_deref();
    let tree = app.board.tree(app.selection.show_done, app.selection.focus.as_deref());
    let mut rows: Vec<Row> = focus_line(app, w)
        .into_iter()
        .map(|line| Row { line, card: None })
        .collect();
    if tree.is_empty() {
        rows.push(Row {
            line: empty_tree_note(app, w),
            card: None,
        });
    }
    for r in &tree {
        let card = &r.card;
        let sel = selected == Some(card.id.as_str());
        let done = r.section == SectionKind::Done;
        let agent = card_agent(app, &card.id, &starting);
        let lead = guides(r);
        let l1 = vec![
            bar_span(t, selected == Some(card.id.as_str())),
            Span::styled(lead.clone(), t.faintly()),
            Span::styled(card.kind.glyph().to_string(), Style::new().fg(t.section(r.section))),
            Span::raw(" "),
            Span::styled(
                truncate(&card.title, w.saturating_sub(4 + lead.width())),
                if done || card.priority == Priority::Deferred {
                    t.dimmed()
                } else {
                    t.plain()
                },
            ),
        ];
        let sep = || Span::styled(" · ", t.faintly());
        let mut meta = vec![
            bar_span(t, sel),
            Span::styled(guides_below(r), t.faintly()),
            Span::raw("  "),
            Span::styled(card.short_id.clone(), t.dimmed()),
        ];
        if let Some(round) = app.round(&card.id) {
            meta.push(sep());
            meta.push(Span::styled(round.summary(), round_style(t, round)));
        }
        if let Some((text, style)) = rollup(t, r) {
            meta.push(sep());
            meta.push(Span::styled(text, style));
        }
        if let Some((d, n)) = card.checklist {
            meta.push(sep());
            meta.push(Span::styled(check_text(d, n), checklist_style(t, d, n)));
        }
        if let Some(b) = &card.blocker {
            meta.push(sep());
            meta.push(Span::styled(format!("⛓ {b}"), Style::new().fg(t.warn)));
        }
        meta.push(sep());
        meta.push(Span::styled(card.age.clone(), t.dimmed()));
        let meta = spread(meta, vec![agent_slot(t, agent, now)], w);
        for line in [finish(t, l1, sel, w), finish(t, meta, sel, w)] {
            rows.push(Row {
                line,
                card: Some(card.id.clone()),
            });
        }
    }
    rows
}

fn narrow_rows(app: &App, w: usize, now: i64) -> Vec<Row> {
    if app.selection.tree {
        return narrow_tree_rows(app, w, now);
    }
    let t = &app.theme;
    let starting = Agent::default();
    let filter = app.selection.filter;
    let show_done = app.selection.show_done || filter == Some(SectionKind::Done);
    let selected = app.selection.selected.as_deref();
    let mut rows = vec![];
    for section in &app.board.sections {
        let n = section.cards.len();
        if filter.is_some_and(|f| f != section.kind) {
            continue;
        }
        if n == 0 && section.kind != SectionKind::UpNext && filter != Some(section.kind) {
            continue;
        }
        if !rows.is_empty() {
            rows.push(Row {
                line: Line::raw(""),
                card: None,
            });
        }
        rows.push(Row {
            line: narrow_section(t, section.kind, n, show_done, w),
            card: None,
        });
        if section.kind == SectionKind::UpNext && n == 0 {
            rows.push(Row {
                line: Line::from(Span::styled(nothing_next(app, w), t.dimmed())),
                card: None,
            });
            continue;
        }
        if section.kind == SectionKind::Done && !show_done {
            continue;
        }
        for card in &section.cards {
            let sel = selected == Some(card.id.as_str());
            for line in narrow_card(
                app,
                card,
                section.kind,
                sel,
                w,
                card_agent(app, &card.id, &starting),
                now,
            ) {
                rows.push(Row {
                    line,
                    card: Some(card.id.clone()),
                });
            }
        }
    }
    rows
}

/// Column widths of the wide board table, for a given inner width.
struct Cols {
    id: usize,
    title: usize,
    blocker: bool,
    /// Width of the checklist column; 0 when no card has a checklist, or when
    /// it would push the parent column off.
    check: usize,
    /// The parent column fits; a board squeezed beside the detail drops it.
    parent: bool,
    /// Width of the milestone column; 0 when no card is under one, or when
    /// the title would get too narrow.
    milestone: usize,
}

/// Narrowest title column worth keeping the parent column for.
const TITLE_MIN_WITH_PARENT: usize = 16;

/// Narrowest title column worth keeping the milestone column for.
const TITLE_MIN_WITH_MILESTONE: usize = 28;
const MILESTONE_MAX: usize = 24;

fn check_text(done: usize, total: usize) -> String {
    format!("☑ {done}/{total}")
}

fn rollup_text(done: usize, total: usize) -> String {
    format!("▾ {done}/{total}")
}

const PRIO_W: usize = 10;
const BLOCK_W: usize = 8;
const PARENT_W: usize = 7;
const AGE_W: usize = 4;

fn cols(app: &App, w: usize) -> Cols {
    let cards = || app.board.sections.iter().flat_map(|s| &s.cards);
    let id = cards().map(|c| c.id.width()).max().unwrap_or(4);
    // The blocker column only takes room when some card has something to show in it.
    let blocker = cards().any(|c| c.blocker.is_some() || c.odd_status.is_some());
    let blocker_w = if blocker { BLOCK_W + 2 } else { 0 };
    let tree = app.selection.tree;
    let mut kids: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    if tree {
        for p in app.board.parents.values() {
            *kids.entry(p.as_str()).or_default() += 1;
        }
    }
    let check = cards()
        .filter_map(|c| match c.checklist {
            Some((d, n)) => Some(check_text(d, n).width()),
            // A parent's rollup (`▾ 2/5`) shares the column in the tree.
            None => kids.get(c.id.as_str()).map(|n| rollup_text(*n, *n).width()),
        })
        .max()
        .unwrap_or(0);
    let check_w = if check > 0 { check + 2 } else { 0 };
    let base = 3 + id + 2 + 2 + PRIO_W + blocker_w + AGE_W + 1 + 2;
    let parent_fits =
        |check_w: usize| !tree && w.saturating_sub(base + check_w + PARENT_W + 2) >= TITLE_MIN_WITH_PARENT;
    // Short of room, the checklist gives way to parents: its counts also show in the bean.
    let has_parents = cards().any(|c| c.parent.is_some());
    let (check, check_w) = if has_parents && !parent_fits(check_w) && parent_fits(0) {
        (0, 0)
    } else {
        (check, check_w)
    };
    let parent = parent_fits(check_w);
    let fixed = base + check_w + if parent { PARENT_W + 2 } else { 0 };
    let milestone = cards()
        .filter_map(|c| c.milestone.as_ref())
        .map(|m| m.title.width().clamp(MILESTONE_MIN, MILESTONE_MAX))
        .max()
        .filter(|m| parent && w.saturating_sub(fixed + m + 2) >= TITLE_MIN_WITH_MILESTONE)
        .unwrap_or(0);
    let fixed = fixed + if milestone > 0 { milestone + 2 } else { 0 };
    Cols {
        id,
        title: w.saturating_sub(fixed).max(10),
        blocker,
        check,
        parent,
        milestone,
    }
}

/// In the tree the check column also holds a parent's rollup, so it reads DONE.
fn wide_header(t: &Theme, c: &Cols, w: usize, tree: bool) -> Line<'static> {
    let mut s = format!("   {}  {}  ", fit("BEAN", c.id), fit("TITLE", c.title));
    if c.check > 0 {
        s.push_str(&fit(if tree { "DONE" } else { "CHECK" }, c.check));
        s.push_str("  ");
    }
    s.push_str(&fit("PRIORITY", PRIO_W));
    if c.blocker {
        s.push_str(&fit("BLOCKED", BLOCK_W));
        s.push_str("  ");
    }
    if c.parent {
        s.push_str(&fit("PARENT", PARENT_W));
        s.push_str("  ");
    }
    if c.milestone > 0 {
        s.push_str(&fit("MILESTONE", c.milestone));
        s.push_str("  ");
    }
    s.push_str(&fit_right("AGE", AGE_W));
    Line::from(Span::styled(fit(&s, w), t.dimmed()))
}

fn wide_section(t: &Theme, kind: SectionKind, count: usize, show_done: bool, w: usize) -> Line<'static> {
    let color = t.section(kind);
    let left = vec![
        Span::styled(" ■ ", Style::new().fg(color)),
        Span::styled(
            kind.title().to_string(),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("  {count}"), t.dimmed()),
    ];
    let right = if kind == SectionKind::Done {
        vec![Span::styled(
            format!("z {}", if show_done { "▾" } else { "▸" }),
            t.dimmed(),
        )]
    } else {
        vec![]
    };
    Line::from(spread(left, right, w))
}

/// Everything one wide row needs besides the card itself.
struct RowCtx<'a> {
    app: &'a App,
    t: &'a Theme,
    c: &'a Cols,
    w: usize,
    now: i64,
}

fn wide_card(
    x: &RowCtx,
    card: &Card,
    kind: SectionKind,
    selected: bool,
    agent: Option<&Agent>,
    tree: Option<&TreeRow>,
) -> Line<'static> {
    let (t, c) = (x.t, x.c);
    let dim = card.priority == Priority::Deferred || (tree.is_some() && kind == SectionKind::Done);
    let glyph = Span::styled(card.kind.glyph().to_string(), Style::new().fg(t.section(kind)));
    let mut spans = vec![
        bar_span(t, selected),
        if tree.is_some() { Span::raw(" ") } else { glyph.clone() },
        Span::raw(" "),
        Span::styled(fit(&card.id, c.id), t.dimmed()),
        Span::raw("  "),
    ];
    let title_style = if dim { t.dimmed() } else { t.plain() };
    let mut title_w = c.title;
    if let Some(r) = tree {
        // The type glyph follows the rails so the structure reads left to right.
        let lead = guides(r);
        let lead_w = lead.width().min(title_w / 2);
        spans.push(Span::styled(fit(&lead, lead_w), t.faintly()));
        spans.push(glyph);
        spans.push(Span::raw(" "));
        title_w = title_w.saturating_sub(lead_w + 2);
    }
    match agent.and_then(Agent::status).filter(|s| s.state.needs_you()) {
        Some(status) => {
            // Title and the agent's question share the title column.
            let ask = format!("  {}", waiting_text(status));
            let ask_w = ask.width().min(title_w / 2);
            spans.push(Span::styled(fit(&card.title, title_w - ask_w), title_style));
            spans.push(Span::styled(fit(&ask, ask_w), waiting_style(t, status)));
        }
        None => {
            if let Some(round) = x.app.round(&card.id).filter(|_| title_w >= 16) {
                let full = round.summary();
                let tag = if full.width() + 8 <= title_w {
                    full
                } else {
                    round.stage.clone()
                };
                // What needs you is spelled out, even if it leaves the title a sliver.
                let keep = if round.needs_you { 2 } else { 5 };
                let n = (tag.width() + 1).min(title_w.saturating_sub(keep));
                spans.push(Span::styled(format!("{} ", fit(&tag, n - 1)), round_style(t, round)));
                title_w -= n;
            }
            spans.push(Span::styled(fit(&card.title, title_w), title_style));
        }
    }
    spans.push(Span::raw("  "));
    if c.check > 0 {
        let roll = tree.map(|r| r.children).filter(|(_, n)| *n > 0);
        let (text, style) = match (card.checklist, roll) {
            (Some((d, n)), _) => (check_text(d, n), checklist_style(t, d, n)),
            (None, Some((d, n))) => (rollup_text(d, n), checklist_style(t, d, n)),
            (None, None) => (String::new(), t.dimmed()),
        };
        spans.push(Span::styled(fit(&text, c.check), style));
        spans.push(Span::raw("  "));
    }
    spans.push(Span::styled(
        fit(card.priority.label(), PRIO_W),
        priority_style(t, &card.priority),
    ));
    if c.blocker {
        let blocker = card
            .blocker
            .as_ref()
            .map(|b| format!("⛓ {b}"))
            .or_else(|| card.odd_status.clone());
        spans.push(Span::styled(
            fit(blocker.as_deref().unwrap_or(""), BLOCK_W),
            Style::new().fg(t.warn),
        ));
        spans.push(Span::raw("  "));
    }
    if c.parent {
        let parent = card.parent.as_ref().map(|p| format!("↑ {p}")).unwrap_or_default();
        spans.push(Span::styled(fit(&parent, PARENT_W), t.dimmed()));
        spans.push(Span::raw("  "));
    }
    if c.milestone > 0 {
        let milestone = card.milestone.as_ref().map_or("", |m| m.title.as_str());
        spans.push(Span::styled(fit(milestone, c.milestone), t.dimmed()));
        spans.push(Span::raw("  "));
    }
    spans.push(Span::styled(fit_right(&card.age, AGE_W), t.dimmed()));
    spans.push(Span::raw(" "));
    spans.push(agent_slot(t, agent, x.now));
    finish(t, spans, selected, x.w)
}

/// Where the selected bean sits: `◆ Milestone 1 › ◇ Agent dispatch`, at most
/// `w` columns. None for a bean without a parent.
fn path_text(app: &App, w: usize) -> Option<String> {
    let up = app.board.ancestors(app.selection.selected.as_deref()?);
    if up.is_empty() {
        return None;
    }
    let names: Vec<String> = up.iter().map(|c| format!("{} {}", c.kind.glyph(), c.title)).collect();
    let full = names.join(" › ");
    if full.width() <= w {
        return Some(full);
    }
    // Every level keeps an equal share, so the last one is not what gets cut.
    let share = (w.saturating_sub(3 * (names.len() - 1)) / names.len()).max(4);
    let cut: Vec<String> = names.iter().map(|n| truncate(n, share)).collect();
    Some(truncate(&cut.join(" › "), w))
}

fn board_panel(frame: &mut Frame, area: Rect, app: &mut App, now: i64) {
    let t = app.theme;
    let block = panel(if app.selection.tree { "TREE" } else { "BOARD" }, &t);
    let block = match path_text(app, (area.width as usize).saturating_sub(4)) {
        Some(path) => block.title_bottom(Span::styled(format!(" {path} "), t.dimmed())),
        None => block,
    };
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height < 2 {
        return;
    }
    let w = inner.width as usize;
    let c = cols(app, w);
    frame.render_widget(
        Paragraph::new(wide_header(&t, &c, w, app.selection.tree)),
        Rect { height: 1, ..inner },
    );
    let list = Rect {
        y: inner.y + 1,
        height: inner.height - 1,
        ..inner
    };
    let ctx = RowCtx {
        app,
        t: &t,
        c: &c,
        w,
        now,
    };

    let selected = app.selection.selected.clone();
    let starting = Agent::default();
    if app.selection.tree {
        let tree = app.board.tree(app.selection.show_done, app.selection.focus.as_deref());
        let mut rows: Vec<Row> = focus_line(app, w)
            .into_iter()
            .map(|line| Row { line, card: None })
            .collect();
        if tree.is_empty() {
            rows.push(Row {
                line: empty_tree_note(app, w),
                card: None,
            });
        }
        for r in &tree {
            let sel = selected.as_deref() == Some(r.card.id.as_str());
            let agent = card_agent(app, &r.card.id, &starting);
            rows.push(Row {
                line: wide_card(&ctx, &r.card, r.section, sel, agent, Some(r)),
                card: Some(r.card.id.clone()),
            });
        }
        draw_rows(frame, list, app, rows);
        return;
    }
    let filter = app.selection.filter;
    let show_done = app.selection.show_done || filter == Some(SectionKind::Done);
    let mut rows = vec![];
    for section in &app.board.sections {
        let n = section.cards.len();
        if filter.is_some_and(|f| f != section.kind) {
            continue;
        }
        if n == 0 && section.kind != SectionKind::UpNext && filter != Some(section.kind) {
            continue;
        }
        rows.push(Row {
            line: wide_section(&t, section.kind, n, show_done, w),
            card: None,
        });
        if section.kind == SectionKind::UpNext && n == 0 {
            rows.push(Row {
                line: Line::from(Span::styled(nothing_next(app, w), t.dimmed())),
                card: None,
            });
            continue;
        }
        if section.kind == SectionKind::Done && !show_done {
            continue;
        }
        for card in &section.cards {
            let sel = selected.as_deref() == Some(card.id.as_str());
            let line = wide_card(
                &ctx,
                card,
                section.kind,
                sel,
                card_agent(app, &card.id, &starting),
                None,
            );
            rows.push(Row {
                line,
                card: Some(card.id.clone()),
            });
        }
    }
    draw_rows(frame, list, app, rows);
}

fn state_word(state: Option<&AgentState>) -> &'static str {
    match state {
        None => "no status",
        Some(AgentState::Working) => "working",
        Some(AgentState::Blocked) => "needs you",
        Some(AgentState::Error) => "failed",
        Some(AgentState::Done) => "done",
        Some(AgentState::Idle) => "idle",
    }
}

fn side_panel(frame: &mut Frame, area: Rect, app: &App, now: i64) {
    let t = &app.theme;
    let mut agents: Vec<(&String, &Agent)> = app.agents.iter().collect();
    let starting = Agent::default();
    if let Some(l) = &app.launching {
        agents.push((&l.bean, &starting));
    }
    agents.sort_by(|a, b| b.1.needs_you().cmp(&a.1.needs_you()).then(a.0.cmp(b.0)));
    let agents_h = (agents.len().clamp(1, 6) as u16 + 2).min(area.height);
    let top = Rect {
        height: agents_h,
        ..area
    };
    let block = panel("AGENTS", t);
    let inner = block.inner(top);
    frame.render_widget(block, top);
    let w = inner.width as usize;
    let lines: Vec<Line> = if agents.is_empty() {
        vec![Line::from(Span::styled(
            truncate("none yet · ⏎ on a bean starts one", w),
            t.dimmed(),
        ))]
    } else {
        agents
            .iter()
            .take(inner.height as usize)
            .map(|(bean, agent)| {
                let status = agent.status();
                let state = status.map(|s| &s.state);
                let (glyph, style) = if agent.block_id.is_empty() {
                    (SPINNER[now.rem_euclid(4) as usize], t.dimmed())
                } else {
                    agent_glyph(t, state, now)
                };
                let state_text = if agent.block_id.is_empty() {
                    if app.launching.as_ref().is_some_and(|l| l.cancelling) {
                        "stopping"
                    } else {
                        "starting"
                    }
                } else {
                    state_word(state)
                };
                let short = crate::board::short_id(bean, app.prefix.as_deref());
                let left = vec![
                    Span::styled(format!("{glyph} "), style),
                    Span::styled(format!("{short:<6}"), t.plain()),
                    Span::styled(format!("{state_text:<10}"), style),
                ];
                let msg = status.and_then(|s| s.msg.clone()).unwrap_or_else(|| {
                    if agent.task.is_some() {
                        "team".to_string()
                    } else {
                        String::new()
                    }
                });
                let room = w.saturating_sub(line_width(&left));
                let mut spans = left;
                spans.push(Span::styled(truncate(&msg, room), t.dimmed()));
                Line::from(spans)
            })
            .collect()
    };
    frame.render_widget(Paragraph::new(lines), inner);

    if area.height <= agents_h {
        return;
    }
    let bottom = Rect {
        y: area.y + agents_h,
        height: area.height - agents_h,
        ..area
    };
    let block = panel("EVENTS", t);
    let inner = block.inner(bottom);
    frame.render_widget(block, bottom);
    let w = inner.width as usize;
    let lines: Vec<Line> = if app.events.is_empty() {
        vec![Line::from(Span::styled("quiet so far", t.dimmed()))]
    } else {
        let skip = app.events.len().saturating_sub(inner.height as usize);
        app.events
            .iter()
            .skip(skip)
            .map(|e| {
                let (glyph, color) = match e.mark {
                    Mark::Started => ("▲", t.accent),
                    Mark::Working => ("◐", t.accent),
                    Mark::Blocked => ("⚑", t.warn),
                    Mark::Error => ("✗", t.bad),
                    Mark::Done => ("✓", t.ok),
                    Mark::Idle => ("·", t.dim),
                    Mark::Closed => ("◆", t.dim),
                };
                let left = vec![
                    Span::styled(format!("{} ", clock(e.at, app.tz_offset)), t.dimmed()),
                    Span::styled(format!("{glyph} "), Style::new().fg(color)),
                    Span::styled(format!("{:<6}", e.bean), t.plain()),
                ];
                let room = w.saturating_sub(line_width(&left));
                let mut spans = left;
                spans.push(Span::styled(truncate(&e.text, room), t.dimmed()));
                Line::from(spans)
            })
            .collect()
    };
    frame.render_widget(Paragraph::new(lines), inner);
}

fn checklist_style(t: &Theme, done: usize, total: usize) -> Style {
    Style::new().fg(if done == total { t.ok } else { t.dim })
}

fn status_label(s: &Status) -> &str {
    match s {
        Status::Draft => "draft",
        Status::Todo => "todo",
        Status::InProgress => "in progress",
        Status::Completed => "completed",
        Status::Scrapped => "scrapped",
        Status::Other(s) => s,
    }
}

fn status_style(t: &Theme, s: &Status) -> Style {
    let color = match s {
        Status::InProgress => t.section(SectionKind::InProgress),
        Status::Completed => t.ok,
        Status::Draft => t.section(SectionKind::Draft),
        Status::Other(_) => t.warn,
        Status::Todo | Status::Scrapped => t.dim,
    };
    Style::new().fg(color)
}

/// A related bean on one line: glyph, short id, title.
fn related(t: &Theme, lead: &str, b: Option<&Bean>, id: &str, prefix: Option<&str>, w: usize) -> Line<'static> {
    let short = crate::board::short_id(id, prefix);
    let (glyph, style, title) = match b {
        Some(b) => {
            let (g, s) = match b.status {
                Status::Completed => ("✓", Style::new().fg(t.ok)),
                Status::Scrapped => ("✗", t.dimmed()),
                Status::InProgress => ("◐", Style::new().fg(t.section(SectionKind::InProgress))),
                _ => ("○", t.dimmed()),
            };
            (g, s, b.title.clone())
        }
        None => ("?", Style::new().fg(t.warn), "not found".to_string()),
    };
    let head = format!("{lead}{glyph} ");
    let room = w.saturating_sub(head.width() + short.width() + 1);
    let closed = b.is_some_and(|b| b.status.is_closed());
    Line::from(vec![
        Span::styled(lead.to_string(), t.dimmed()),
        Span::styled(format!("{glyph} "), style),
        Span::styled(short, t.dimmed()),
        Span::raw(" "),
        Span::styled(truncate(&title, room), if closed { t.dimmed() } else { t.plain() }),
    ])
}

fn round_style(t: &Theme, r: &crate::rounds::Round) -> Style {
    t.strong().fg(if r.needs_you { t.warn } else { t.accent })
}

/// Children shown in the detail before `+N more`.
const CHILDREN_SHOWN: usize = 12;

/// Everything the detail panel shows for `bean`, `w` columns wide.
pub fn detail_lines(app: &App, bean: &Bean, w: usize, now: i64) -> Vec<Line<'static>> {
    let t = &app.theme;
    let prefix = app.prefix.as_deref();
    let find = |id: &str| app.beans.iter().find(|b| b.id == id);
    let kind_style = Style::new().fg(t.kind(&bean.kind));
    let mut lines = vec![Line::from(spread(
        vec![
            Span::styled(format!("{} ", bean.kind.glyph()), kind_style),
            Span::styled(bean.kind.label().to_string(), kind_style.add_modifier(Modifier::BOLD)),
            Span::styled(format!("  {}", bean.id), t.dimmed()),
        ],
        vec![Span::styled(
            status_label(&bean.status).to_string(),
            status_style(t, &bean.status),
        )],
        w,
    ))];
    lines.push(Line::default());
    lines.extend(crate::markdown::wrap_plain(&bean.title, t.strong(), w));
    let mut meta = vec![
        Span::styled(bean.priority.label().to_string(), priority_style(t, &bean.priority)),
        Span::styled(
            format!(" · updated {} ago", format_age(bean.updated_at, now)),
            t.dimmed(),
        ),
    ];
    if !bean.tags.is_empty() {
        let tags: Vec<String> = bean.tags.iter().map(|g| format!("#{g}")).collect();
        meta.push(Span::styled(format!(" · {}", tags.join(" ")), t.dimmed()));
    }
    lines.push(Line::from(meta));
    if let Some(round) = app.round(&bean.id) {
        round_lines(&mut lines, t, "REX", round, w, now);
    }
    let mut links = vec![];
    // Every bean above this one, topmost first; the last may be missing.
    let mut above: Vec<&str> = vec![];
    let mut next = bean.parent_id.as_deref();
    while let Some(id) = next.filter(|id| *id != bean.id && !above.contains(id)) {
        above.push(id);
        next = find(id).and_then(|b| b.parent_id.as_deref());
    }
    for (depth, id) in above.iter().rev().enumerate() {
        let lead = match depth {
            0 => "↑ in   ".to_string(),
            n => format!("       {}└╴", "  ".repeat(n - 1)),
        };
        links.push(related(t, &lead, find(id), id, prefix, w));
    }
    for b in &bean.blocked_by {
        let line = related(t, "⛓ after ", find(b), b, prefix, w);
        links.push(line);
    }
    let children: Vec<&Bean> = app
        .beans
        .iter()
        .filter(|c| c.parent_id.as_deref() == Some(bean.id.as_str()))
        .collect();
    if !links.is_empty() {
        lines.push(Line::default());
        lines.extend(links);
    }
    if !children.is_empty() {
        let done = children.iter().filter(|c| c.status == Status::Completed).count();
        lines.push(Line::default());
        lines.push(Line::from(vec![
            Span::styled("CHILDREN ", t.dimmed()),
            Span::styled(
                format!("{done}/{} done", children.len()),
                checklist_style(t, done, children.len()),
            ),
        ]));
        for c in children.iter().take(CHILDREN_SHOWN) {
            lines.push(related(t, "  ", Some(c), &c.id, prefix, w));
        }
        if children.len() > CHILDREN_SHOWN {
            let more = format!("  +{} more", children.len() - CHILDREN_SHOWN);
            lines.push(Line::from(Span::styled(more, t.dimmed())));
        }
    }
    let (done, total) = bean.checklist;
    if let Some(filled_per) = (done * 12).checked_div(total) {
        let cells = 12.min(w.saturating_sub(8)).max(1);
        let filled = (filled_per * cells / 12).min(cells);
        lines.push(Line::default());
        lines.push(Line::from(vec![
            Span::styled("▰".repeat(filled), Style::new().fg(t.ok)),
            Span::styled("▱".repeat(cells - filled), t.faintly()),
            Span::styled(format!(" {done}/{total}"), checklist_style(t, done, total)),
        ]));
    }
    lines.push(Line::from(Span::styled("─".repeat(w), t.faintly())));
    let body = crate::markdown::render(&bean.body, w, t);
    if body.is_empty() {
        lines.push(Line::from(Span::styled("No description.", t.dimmed())));
    } else {
        lines.extend(body);
    }
    lines
}

fn round_lines(lines: &mut Vec<Line<'static>>, t: &Theme, id: &str, round: &crate::rounds::Round, w: usize, now: i64) {
    lines.push(Line::default());
    let age = round
        .at
        .map_or(String::new(), |at| format!(" · {} ago", format_age(at, now)));
    let heading = format!("{id}  {}{age}", round.summary());
    lines.extend(crate::markdown::wrap_plain(&heading, round_style(t, round), w));
    for item in &round.detail {
        lines.extend(crate::markdown::wrap_plain(item, t.plain(), w));
    }
}

fn rounds_panel(frame: &mut Frame, area: Rect, app: &mut App, now: i64) {
    let t = app.theme;
    let block = panel("REX ROUNDS · RECORDED", &t).border_style(Style::new().fg(t.accent));
    let inner = block.inner(area);
    let mut rows: Vec<_> = app.usage.iter().flat_map(|u| u.rounds.iter()).collect();
    rows.sort_by_key(|(id, r)| (!r.needs_you, std::cmp::Reverse(r.at), *id));
    let mut lines = Vec::new();
    if rows.len() > 1 {
        let w = inner.width as usize;
        let id_width = rows.iter().map(|(id, _)| id.len()).max().unwrap_or(0).min(w / 3);
        for (id, r) in &rows {
            let summary = truncate(&r.summary(), w.saturating_sub(id_width + 2));
            lines.push(Line::from(vec![
                Span::styled(fit(id, id_width), t.plain()),
                Span::raw("  "),
                Span::styled(summary, round_style(&t, r)),
            ]));
        }
    }
    for (id, r) in rows {
        round_lines(&mut lines, &t, id, r, inner.width as usize, now);
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "No rounds reported for this project.",
            t.dimmed(),
        )));
    }
    scroll_panel(frame, area, app, block, lines);
}

/// The selected bean, read in full, scrolled with ^d ^u.
fn detail_panel(frame: &mut Frame, area: Rect, app: &mut App, now: i64) {
    let t = app.theme;
    let Some(id) = app.selection.selected.clone() else {
        return;
    };
    let Some(bean) = app.beans.iter().find(|b| b.id == id) else {
        return;
    };
    let block = panel("BEAN", &t).border_style(Style::new().fg(t.accent));
    let inner = block.inner(area);
    let lines = detail_lines(app, bean, inner.width as usize, now);
    if app.detail.bean.as_deref() != Some(id.as_str()) {
        app.detail.bean = Some(id);
        app.detail.scroll = 0;
    }
    scroll_panel(frame, area, app, block, lines);
}

fn scroll_panel(frame: &mut Frame, area: Rect, app: &mut App, block: Block<'_>, lines: Vec<Line<'static>>) {
    let t = app.theme;
    let inner = block.inner(area);
    let h = inner.height as usize;
    let max = lines.len().saturating_sub(h);
    app.detail.scroll = app.detail.scroll.min(max);
    app.detail.page = h;
    app.detail.area = Some(area);
    let pos = if max == 0 {
        " esc closes ".to_string()
    } else {
        format!(
            " {}/{} · ^d ^u · esc closes ",
            (app.detail.scroll + h).min(lines.len()),
            lines.len()
        )
    };
    let block = block.title_bottom(Line::from(Span::styled(pos, t.dimmed())).right_aligned());
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    let shown: Vec<Line> = lines.into_iter().skip(app.detail.scroll).take(h).collect();
    frame.render_widget(Paragraph::new(shown), inner);
}

fn draw_rows(frame: &mut Frame, area: Rect, app: &mut App, rows: Vec<Row>) {
    let h = area.height as usize;
    let selected = app.selection.selected.clone();
    let sel_range = selected.as_deref().and_then(|s| {
        let first = rows.iter().position(|r| r.card.as_deref() == Some(s))?;
        let last = rows.iter().rposition(|r| r.card.as_deref() == Some(s))?;
        Some((first, last))
    });
    let mut offset = scroll_offset(app.scroll, sel_range, h, rows.len());
    // Never start the view on a card's second line when one more row of
    // scroll still keeps the selection on screen.
    while offset > 0
        && offset < rows.len()
        && rows[offset].card.is_some()
        && rows[offset].card == rows[offset - 1].card
        && sel_range.is_none_or(|(first, _)| offset < first)
    {
        offset += 1;
    }
    app.scroll = offset;
    let mut lines: Vec<Line> = Vec::with_capacity(h);
    for (i, row) in rows.into_iter().skip(offset).take(h).enumerate() {
        if let Some(bean) = row.card {
            app.cards.push(crate::app::CardHit {
                x: area.x,
                y: area.y + i as u16,
                width: area.width,
                bean,
            });
        }
        lines.push(row.line);
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// First row to draw: the previous offset, moved only as far as needed to
/// show the selected card (rows `first..=last`) and the row above it.
pub fn scroll_offset(current: usize, selected: Option<(usize, usize)>, height: usize, total: usize) -> usize {
    if height == 0 || total <= height {
        return 0;
    }
    let max_off = total - height;
    let mut off = current.min(max_off);
    if let Some((first, last)) = selected {
        let top = first.saturating_sub(1);
        if top < off {
            off = top;
        }
        if last + 1 > off + height {
            off = last + 1 - height;
        }
    }
    off.min(max_off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_respects_display_width() {
        assert_eq!(truncate("hello", 10), "hello");
        assert_eq!(truncate("hello world", 6), "hello…");
        assert_eq!(truncate("日本語のタイトル", 7), "日本語…");
        assert_eq!(truncate("日本語", 6), "日本語");
        assert_eq!(truncate("abc", 0), "");
        assert_eq!(truncate_left("~/projects/beandeck/tests", 12), "…ndeck/tests");
        assert_eq!(truncate_left("~/a", 12), "~/a");
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(fit("日本語", 5), "日本…");
        assert_eq!(fit_right("7h", 4), "  7h");
    }

    #[test]
    fn bar_widths_are_proportional_exact_and_animate() {
        assert_eq!(bar_widths(&[1, 1, 2], 8, 1.0), [2, 2, 4]);
        assert_eq!(bar_widths(&[1, 1, 1], 10, 1.0).iter().sum::<usize>(), 10);
        assert_eq!(bar_widths(&[0, 3, 0], 9, 1.0), [0, 9, 0]);
        assert_eq!(bar_widths(&[1, 1], 10, 0.5), [3, 2]);
        assert_eq!(bar_widths(&[1, 1], 10, 0.0), [0, 0]);
        assert_eq!(bar_widths(&[0, 0], 10, 1.0), [0, 0]);
    }

    #[test]
    fn clock_shows_local_wall_time() {
        assert_eq!(clock(1_796_713_200, 0), "07:00:00");
        assert_eq!(clock(1_796_713_200, -5 * 3600), "02:00:00");
        assert_eq!(clock(59, -3600), "23:00:59");
    }

    #[test]
    fn easing_lands_on_one_and_starts_fast() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert_eq!(ease(7.0), 1.0);
        assert!(ease(0.25) > 0.25);
    }

    #[test]
    fn wrapped_line_count_matches_greedy_word_wrap() {
        assert_eq!(wrapped_lines("", 10), 1);
        assert_eq!(wrapped_lines("one two three", 13), 1);
        assert_eq!(wrapped_lines("one two three", 7), 2);
        assert_eq!(wrapped_lines("one two three", 5), 3);
        assert_eq!(wrapped_lines("abcdefghijkl x", 5), 4, "long words split across lines");
    }

    #[test]
    fn scroll_keeps_the_selection_visible() {
        assert_eq!(scroll_offset(7, Some((50, 51)), 10, 5), 0, "everything fits");
        assert_eq!(scroll_offset(0, None, 10, 100), 0);
        assert_eq!(scroll_offset(0, Some((1, 2)), 10, 100), 0);
        assert_eq!(scroll_offset(0, Some((8, 9)), 10, 100), 0, "already visible: no jump");
        assert_eq!(scroll_offset(0, Some((10, 11)), 10, 100), 2, "scrolls just enough");
        assert_eq!(
            scroll_offset(40, Some((30, 31)), 10, 100),
            29,
            "row above stays visible"
        );
        assert_eq!(scroll_offset(0, Some((98, 99)), 10, 100), 90, "clamped at the end");
        assert_eq!(scroll_offset(95, None, 10, 100), 90);
    }
}
