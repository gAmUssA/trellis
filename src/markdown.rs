//! Bean bodies as terminal lines: a small CommonMark renderer over
//! pulldown-cmark (ADR 0014). Pure: a theme and a width in, ratatui lines out.
//! Wrapping is done here, not by `Paragraph`, so callers know the true line
//! count and list items keep a hanging indent.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

use crate::theme::Theme;

/// Markdown features trellis reads in bean bodies.
fn options() -> Options {
    Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES
}

/// Checked and total task-list items (`- [x]`, `- [ ]`), counted by the same
/// parser the renderer uses, so a box inside a code fence never counts.
pub fn checklist(body: &str) -> (usize, usize) {
    Parser::new_ext(body, options()).fold((0, 0), |(done, total), ev| match ev {
        Event::TaskListMarker(checked) => (done + usize::from(checked), total + 1),
        _ => (done, total),
    })
}

/// `body` as styled lines no wider than `width` columns.
pub fn render(body: &str, width: usize, t: &Theme) -> Vec<Line<'static>> {
    let mut w = Writer::new(t, width.max(1));
    for ev in Parser::new_ext(body, options()) {
        w.event(ev);
    }
    w.flush();
    while w.out.last().is_some_and(|l| l.spans.is_empty()) {
        w.out.pop();
    }
    w.out
}

/// Plain `text` in one style, word-wrapped to `width` columns.
pub fn wrap_plain(text: &str, style: Style, width: usize) -> Vec<Line<'static>> {
    wrap(&[(clean(text), style)], width.max(1), &[], &[])
}

const BULLETS: [&str; 3] = ["• ", "◦ ", "▪ "];
const TAB: &str = "    ";

/// Agents write these bodies: expand tabs and drop other control characters.
fn clean(text: &str) -> String {
    text.chars()
        .flat_map(|c| match c {
            '\t' => TAB.chars().collect::<Vec<_>>(),
            c if c.is_control() => vec![],
            c => vec![c],
        })
        .collect()
}

fn text_width(s: &str) -> usize {
    s.chars().map(|c| c.width().unwrap_or(0)).sum()
}

struct Item {
    marker: String,
    marker_style: Style,
    /// The marker has been drawn; later lines of the item only indent.
    used: bool,
    done: bool,
}

struct Writer<'t> {
    t: &'t Theme,
    width: usize,
    out: Vec<Line<'static>>,
    inline: Vec<(String, Style)>,
    styles: Vec<Style>,
    lists: Vec<Option<u64>>,
    items: Vec<Item>,
    quotes: usize,
    code: Option<String>,
    table: Option<Vec<Vec<String>>>,
}

impl<'t> Writer<'t> {
    fn new(t: &'t Theme, width: usize) -> Self {
        Self {
            t,
            width,
            out: vec![],
            inline: vec![],
            styles: vec![],
            lists: vec![],
            items: vec![],
            quotes: 0,
            code: None,
            table: None,
        }
    }

    fn style(&self) -> Style {
        let mut s = self.styles.iter().fold(self.t.plain(), |acc, s| acc.patch(*s));
        if self.items.last().is_some_and(|i| i.done) {
            s = s.fg(self.t.dim).add_modifier(Modifier::CROSSED_OUT);
        }
        s
    }

    fn push_text(&mut self, text: &str, style: Style) {
        if let Some(rows) = self.table.as_mut() {
            if let Some(cell) = rows.last_mut().and_then(|r| r.last_mut()) {
                cell.push_str(&clean(text));
            }
            return;
        }
        self.inline.push((clean(text), style));
    }

    /// One blank line between blocks, never two and never at the top.
    fn gap(&mut self) {
        if self.out.last().is_some_and(|l| !l.spans.is_empty()) {
            self.out.push(Line::default());
        }
    }

    /// Spans before a block's first line and before its continuation lines.
    fn prefixes(&mut self) -> (Vec<Span<'static>>, Vec<Span<'static>>) {
        let mut first = vec![];
        let mut rest = vec![];
        for _ in 0..self.quotes {
            first.push(Span::styled("▎ ", self.t.dimmed()));
            rest.push(Span::styled("▎ ", self.t.dimmed()));
        }
        let last = self.items.len().saturating_sub(1);
        for (i, item) in self.items.iter_mut().enumerate() {
            let pad = " ".repeat(text_width(&item.marker));
            if i == last && !item.used {
                first.push(Span::styled(item.marker.clone(), item.marker_style));
                item.used = true;
            } else {
                first.push(Span::raw(pad.clone()));
            }
            rest.push(Span::raw(pad));
        }
        (first, rest)
    }

    /// Wrap the pending inline text into lines.
    fn flush(&mut self) {
        let segs = std::mem::take(&mut self.inline);
        if segs.iter().all(|(s, _)| s.trim().is_empty()) {
            return;
        }
        let (first, rest) = self.prefixes();
        let lines = wrap(&segs, self.width, &first, &rest);
        self.out.extend(lines);
    }

    fn event(&mut self, ev: Event) {
        if let Some(code) = self.code.as_mut() {
            match ev {
                Event::Text(s) => code.push_str(&s),
                Event::End(TagEnd::CodeBlock) => self.end_code(),
                _ => {}
            }
            return;
        }
        match ev {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(s) => self.push_text(&s, self.style()),
            Event::Code(s) | Event::InlineMath(s) | Event::DisplayMath(s) => {
                let style = self.style().fg(self.t.accent);
                self.push_text(&s, style);
            }
            Event::Html(s) | Event::InlineHtml(s) => {
                let style = self.style().fg(self.t.dim);
                self.push_text(s.trim_end_matches('\n'), style);
                if s.ends_with('\n') {
                    self.flush();
                }
            }
            Event::FootnoteReference(s) => self.push_text(&format!("[^{s}]"), self.t.dimmed()),
            Event::SoftBreak => self.push_text(" ", self.style()),
            Event::HardBreak => self.flush(),
            Event::Rule => {
                self.flush();
                self.gap();
                self.out
                    .push(Line::from(Span::styled("─".repeat(self.width), self.t.faintly())));
            }
            Event::TaskListMarker(checked) => {
                let (ok, dim) = (self.t.ok, self.t.dim);
                if let Some(item) = self.items.last_mut() {
                    item.done = checked;
                    item.marker = if checked { "✓ " } else { "☐ " }.to_string();
                    item.marker_style = Style::new().fg(if checked { ok } else { dim });
                }
            }
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => {
                if self.items.is_empty() {
                    self.gap();
                }
            }
            Tag::Heading { level, .. } => {
                self.flush();
                self.gap();
                let s = Style::new().add_modifier(Modifier::BOLD);
                self.styles.push(match level {
                    HeadingLevel::H1 | HeadingLevel::H2 => s.fg(self.t.accent),
                    _ => s,
                });
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.gap();
                self.quotes += 1;
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.gap();
                let lang = match kind {
                    CodeBlockKind::Fenced(l) => l.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                if !lang.is_empty() {
                    self.out.push(Line::from(Span::styled(lang, self.t.faintly())));
                }
                self.code = Some(String::new());
            }
            Tag::List(start) => {
                self.flush();
                if self.items.is_empty() {
                    self.gap();
                }
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush();
                let depth = self.lists.len().saturating_sub(1);
                let marker = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}. ", *n - 1)
                    }
                    _ => BULLETS[depth % BULLETS.len()].to_string(),
                };
                self.items.push(Item {
                    marker,
                    marker_style: self.t.dimmed(),
                    used: false,
                    done: false,
                });
            }
            Tag::Emphasis => self.styles.push(Style::new().add_modifier(Modifier::ITALIC)),
            Tag::Strong => self.styles.push(Style::new().add_modifier(Modifier::BOLD)),
            Tag::Strikethrough => self.styles.push(Style::new().add_modifier(Modifier::CROSSED_OUT)),
            Tag::Link { .. } => self
                .styles
                .push(Style::new().fg(self.t.accent).add_modifier(Modifier::UNDERLINED)),
            Tag::Image { .. } => {
                self.push_text("▣ ", self.t.dimmed());
                self.styles.push(self.t.dimmed());
            }
            Tag::Table(_) => {
                self.flush();
                self.gap();
                self.table = Some(vec![]);
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(rows) = self.table.as_mut() {
                    rows.push(vec![]);
                }
            }
            Tag::TableCell => {
                if let Some(row) = self.table.as_mut().and_then(|r| r.last_mut()) {
                    row.push(String::new());
                }
            }
            _ => self.styles.push(Style::new()),
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.flush(),
            TagEnd::Heading(_) => {
                self.flush();
                self.styles.pop();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quotes = self.quotes.saturating_sub(1);
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::Item => {
                self.flush();
                self.items.pop();
            }
            TagEnd::Table => self.end_table(),
            TagEnd::TableHead | TagEnd::TableRow | TagEnd::TableCell => {}
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::FootnoteDefinition
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::HtmlBlock
            | TagEnd::MetadataBlock(_) => {
                self.styles.pop();
            }
            TagEnd::CodeBlock => {}
        }
    }

    /// Code keeps its lines: no wrapping, a faint gutter, cut at the edge.
    fn end_code(&mut self) {
        let code = self.code.take().unwrap_or_default();
        let (first, _) = self.prefixes();
        let pad = first.iter().map(|s| text_width(&s.content)).sum::<usize>();
        let room = self.width.saturating_sub(pad + 2);
        for line in code.trim_end_matches('\n').split('\n') {
            let mut spans: Vec<Span<'static>> = vec![Span::raw(" ".repeat(pad)), Span::styled("│ ", self.t.faintly())];
            spans.push(Span::styled(cut(&clean(line), room), self.t.plain()));
            self.out.push(Line::from(spans));
        }
    }

    /// Cells joined by `│`, columns as wide as their widest cell allows.
    fn end_table(&mut self) {
        let rows = self.table.take().unwrap_or_default();
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 {
            return;
        }
        let mut widths = vec![0; cols];
        for row in &rows {
            for (i, cell) in row.iter().enumerate() {
                widths[i] = widths[i].max(text_width(cell.trim()));
            }
        }
        let room = self.width.saturating_sub(3 * (cols - 1));
        let cap = (room / cols).max(3);
        if widths.iter().sum::<usize>() > room {
            for w in &mut widths {
                *w = (*w).min(cap);
            }
        }
        for (r, row) in rows.iter().enumerate() {
            let mut spans = vec![];
            for (i, w) in widths.iter().enumerate() {
                if i > 0 {
                    spans.push(Span::styled(" │ ", self.t.faintly()));
                }
                let cell = cut(row.get(i).map_or("", |c| c.trim()), *w);
                let pad = w.saturating_sub(text_width(&cell));
                let style = if r == 0 { self.t.strong() } else { self.t.plain() };
                spans.push(Span::styled(format!("{cell}{}", " ".repeat(pad)), style));
            }
            self.out.push(Line::from(spans));
            if r == 0 {
                let rule: Vec<String> = widths.iter().map(|w| "─".repeat(*w)).collect();
                self.out
                    .push(Line::from(Span::styled(rule.join("─┼─"), self.t.faintly())));
            }
        }
    }
}

/// `s` cut to `max` columns, with `…` when something was dropped.
fn cut(s: &str, max: usize) -> String {
    if text_width(s) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = c.width().unwrap_or(0);
        if used + w + 1 > max {
            break;
        }
        out.push(c);
        used += w;
    }
    if max > 0 {
        out.push('…');
    }
    out
}

/// A run of non-space text, possibly in several styles (`**bold**ness`).
struct Word {
    space_before: Option<Style>,
    parts: Vec<(String, Style)>,
    width: usize,
}

fn words(segs: &[(String, Style)]) -> Vec<Word> {
    let mut out: Vec<Word> = vec![];
    let mut cur: Option<Word> = None;
    let mut space: Option<Style> = None;
    for (text, style) in segs {
        for c in text.chars() {
            if c == ' ' || c == '\n' {
                if let Some(w) = cur.take() {
                    out.push(w);
                }
                if !out.is_empty() && space.is_none() {
                    space = Some(*style);
                }
                continue;
            }
            let w = cur.get_or_insert_with(|| Word {
                space_before: space.take(),
                parts: vec![],
                width: 0,
            });
            match w.parts.last_mut() {
                Some((s, st)) if st == style => s.push(c),
                _ => w.parts.push((c.to_string(), *style)),
            }
            w.width += c.width().unwrap_or(0);
        }
    }
    out.extend(cur);
    out
}

/// Greedy word wrap with a first-line prefix and a hanging indent.
fn wrap(segs: &[(String, Style)], width: usize, first: &[Span<'static>], rest: &[Span<'static>]) -> Vec<Line<'static>> {
    let mut lines: Vec<Vec<Span<'static>>> = vec![first.to_vec()];
    let pre = |spans: &[Span]| spans.iter().map(|s| text_width(&s.content)).sum::<usize>();
    let avail_first = width.saturating_sub(pre(first)).max(1);
    let avail_rest = width.saturating_sub(pre(rest)).max(1);
    let mut avail = avail_first;
    let mut used = 0;
    for word in words(segs) {
        let sp = usize::from(used > 0 && word.space_before.is_some());
        if used > 0 && used + sp + word.width > avail {
            lines.push(rest.to_vec());
            avail = avail_rest;
            used = 0;
        }
        let line = lines.last_mut().expect("one line always exists");
        if used > 0 && sp == 1 {
            line.push(Span::styled(" ", word.space_before.unwrap_or_default()));
            used += 1;
        }
        if word.width <= avail - used {
            for (s, st) in word.parts {
                line.push(Span::styled(s, st));
            }
            used += word.width;
            continue;
        }
        // A word wider than the line: break it by character.
        for (s, st) in word.parts {
            for c in s.chars() {
                let cw = c.width().unwrap_or(0);
                if used + cw > avail && used > 0 {
                    lines.push(rest.to_vec());
                    avail = avail_rest;
                    used = 0;
                }
                lines
                    .last_mut()
                    .expect("one line always exists")
                    .push(Span::styled(c.to_string(), st));
                used += cw;
            }
        }
    }
    lines.into_iter().map(Line::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> Theme {
        Theme::rich()
    }

    fn text(l: &Line) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    fn texts(body: &str, width: usize) -> Vec<String> {
        render(body, width, &theme()).iter().map(text).collect()
    }

    fn span<'a>(lines: &'a [Line<'static>], needle: &str) -> &'a Span<'static> {
        lines
            .iter()
            .flat_map(|l| &l.spans)
            .find(|s| s.content.contains(needle))
            .unwrap_or_else(|| panic!("no span with {needle:?}"))
    }

    #[test]
    fn checked_boxes_read_as_done_and_struck_through() {
        let t = theme();
        let lines = render("- [x] ship it\n- [ ] announce", 40, &t);
        assert_eq!(lines.iter().map(text).collect::<Vec<_>>(), ["✓ ship it", "☐ announce"]);
        let done = span(&lines, "ship");
        assert!(done.style.add_modifier.contains(Modifier::CROSSED_OUT));
        assert_eq!(done.style.fg, Some(t.dim));
        assert_eq!(span(&lines, "✓").style.fg, Some(t.ok));
        let open = span(&lines, "announce");
        assert!(!open.style.add_modifier.contains(Modifier::CROSSED_OUT));
    }

    #[test]
    fn counts_boxes_but_not_ones_inside_code() {
        let body = "- [x] a\n- [ ] b\n  - [x] nested\n\n```\n- [x] not a box\n```\n";
        assert_eq!(checklist(body), (2, 3));
        assert_eq!(checklist(""), (0, 0));
        let lines = texts(body, 40);
        assert!(lines.contains(&"│ - [x] not a box".to_string()), "{lines:?}");
    }

    #[test]
    fn nested_lists_indent_and_wrap_under_their_text() {
        let lines = texts("- top item that wraps here\n  - inner\n1. one\n2. two", 16);
        assert_eq!(
            lines,
            ["• top item that", "  wraps here", "  ◦ inner", "", "1. one", "2. two"]
        );
    }

    #[test]
    fn headings_paragraphs_and_rules_are_separated_by_one_blank_line() {
        let t = theme();
        let lines = render("# Title\nsome *text*\n\n---\n## Next", 20, &t);
        assert_eq!(
            lines.iter().map(text).collect::<Vec<_>>(),
            ["Title", "", "some text", "", "────────────────────", "", "Next"]
        );
        let h = span(&lines, "Title");
        assert_eq!(h.style.fg, Some(t.accent));
        assert!(h.style.add_modifier.contains(Modifier::BOLD));
        assert!(span(&lines, "text").style.add_modifier.contains(Modifier::ITALIC));
    }

    #[test]
    fn wide_characters_wrap_by_display_width() {
        let lines = texts("日本語のタイトル", 6);
        assert_eq!(lines, ["日本語", "のタイ", "トル"]);
    }

    #[test]
    fn control_characters_are_dropped_and_tabs_expanded() {
        let lines = texts("a\u{1b}[31mb\n\n```\n\tx\n```", 20);
        assert_eq!(lines, ["a[31mb", "", "│     x"]);
    }

    #[test]
    fn empty_and_blank_bodies_render_nothing() {
        assert!(texts("", 20).is_empty());
        assert!(texts("\n\n   \n", 20).is_empty());
    }

    #[test]
    fn code_is_cut_not_wrapped_and_tables_line_up() {
        let lines = texts(
            "```sh\nlong line of code here\n```\n\n| a | bb |\n|---|---|\n| ccc | d |",
            12,
        );
        assert_eq!(lines, ["sh", "│ long line…", "", "a   │ bb", "────┼───", "ccc │ d "]);
    }
}
