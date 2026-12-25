//! Snapshot tests of the rendered board at 40 and 120 columns, on the
//! recorded fixture project and a fixed clock.

mod common;

use common::{NOW, assert_snapshot, fixture, render_text};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use trellis::app::App;
use trellis::source::{Project, SourceError, parse_beans};

const NARROW: (u16, u16) = (40, 40);
const WIDE: (u16, u16) = (120, 30);

fn project() -> Project {
    Project::discover(&fixture("sample")).unwrap()
}

fn loaded() -> App {
    let json = std::fs::read_to_string(fixture("sample.json")).unwrap();
    let mut app = App::new(&project());
    app.project_path = "~/projects/demo".into();
    app.apply_load(parse_beans(&json), NOW - 2);
    app
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn both(name: &str, app: &mut App) {
    assert_snapshot(&format!("{name}_40"), &render_text(app, NARROW.0, NARROW.1));
    assert_snapshot(&format!("{name}_120"), &render_text(app, WIDE.0, WIDE.1));
}

#[test]
fn board() {
    both("board", &mut loaded());
}

#[test]
fn board_with_done_expanded_and_last_card_selected() {
    let mut app = loaded();
    press(&mut app, KeyCode::Char('z'));
    press(&mut app, KeyCode::Char('G'));
    both("board_done", &mut app);
}

#[test]
fn narrow_board_scrolls_to_keep_the_selection_visible() {
    let mut app = loaded();
    for _ in 0..9 {
        press(&mut app, KeyCode::Down);
    }
    assert_snapshot("scrolled_40x16", &render_text(&mut app, 40, 16));
}

#[test]
fn loading() {
    let mut app = App::new(&project());
    app.project_path = "~/projects/demo".into();
    both("loading", &mut app);
}

#[test]
fn empty_project() {
    let mut app = App::new(&Project::discover(&fixture("empty")).unwrap());
    app.project_path = "~/projects/empty".into();
    app.apply_load(Ok(vec![]), NOW);
    both("empty", &mut app);
}

#[test]
fn no_project_error() {
    let err = SourceError::NoProject {
        dir: "/Users/me/notes".into(),
    };
    let mut app = App::without_project("~/notes", err);
    both("no_project", &mut app);
}

#[test]
fn beans_missing_error() {
    let mut app = App::new(&project());
    app.project_path = "~/projects/demo".into();
    app.apply_load(Err(SourceError::NotInstalled { bin: "beans".into() }), NOW);
    both("beans_missing", &mut app);
}

#[test]
fn refresh_failure_keeps_the_board() {
    let mut app = loaded();
    app.apply_load(
        Err(SourceError::Failed {
            message: "beans: disk on fire".into(),
        }),
        NOW - 12,
    );
    both("refresh_failed", &mut app);
}

#[test]
fn help_overlay() {
    let mut app = loaded();
    press(&mut app, KeyCode::Char('?'));
    both("help", &mut app);
}

#[test]
fn too_narrow() {
    assert_snapshot("too_narrow_24", &render_text(&mut loaded(), 24, 6));
}

#[test]
fn agent_slots_and_a_dispatch_notice() {
    use std::collections::HashMap;
    use trellis::dispatch::Outcome;
    let mut app = loaded();
    app.set_agents(
        Ok(HashMap::from([(
            "demo-f3c0".to_string(),
            trellis::app::Agent::new("block:1"),
        )])),
        NOW,
    );
    app.apply_outcome(
        "demo-t5e0",
        Outcome::Started {
            block_id: "block:2".into(),
            warning: None,
        },
        NOW,
    );
    both("agents", &mut app);
}

#[test]
fn refused_dispatch_notice() {
    let mut app = loaded();
    app.apply_outcome(
        "demo-c4o0",
        trellis::dispatch::Outcome::Refused("c4o0 is done; nothing to start.".into()),
        NOW,
    );
    assert_snapshot("refused_40x12", &render_text(&mut app, 40, 12));
}

fn agent(block: &str, state: &str, kind: Option<&str>, msg: Option<&str>) -> trellis::app::Agent {
    use trellis::status::{AgentState, ProgramStatus};
    let mut a = trellis::app::Agent::new(block);
    a.records.insert(
        String::new(),
        ProgramStatus {
            state: AgentState::parse(state),
            kind: kind.map(String::from),
            msg: msg.map(String::from),
            app: Some("fake-agent".into()),
            updated_at: NOW - 30,
        },
    );
    a
}

#[test]
fn live_agent_status_and_needs_you() {
    use std::collections::HashMap;
    let mut app = loaded();
    app.set_agents(
        Ok(HashMap::from([
            (
                "demo-f3c0".to_string(),
                agent(
                    "block:1",
                    "blocked",
                    Some("permission"),
                    Some("Allow edits for demo-f3c0?"),
                ),
            ),
            (
                "demo-t5e0".to_string(),
                agent("block:2", "working", None, Some("Editing")),
            ),
            (
                "demo-t6f0".to_string(),
                agent("block:3", "done", None, Some("Finished")),
            ),
            ("demo-b4d0".to_string(), agent("block:4", "error", None, None)),
            ("demo-u2m0".to_string(), agent("block:5", "idle", None, None)),
            ("demo-t7g0".to_string(), trellis::app::Agent::new("block:6")),
        ])),
        NOW,
    );
    both("live", &mut app);
}

/// Render and return the buffer, for tests that check styles and cells.
fn buffer(app: &mut App, w: u16, h: u16) -> ratatui::buffer::Buffer {
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
    t.draw(|f| trellis::ui::render(f, app, NOW)).unwrap();
    t.backend().buffer().clone()
}

/// Row index and text of the first rendered line containing `needle`.
fn row_with(text: &str, needle: &str) -> (usize, String) {
    text.lines()
        .enumerate()
        .find(|(_, l)| l.contains(needle))
        .map(|(i, l)| (i, l.to_string()))
        .unwrap()
}

#[test]
fn long_project_path_gives_way_in_the_wide_header() {
    let mut app = loaded();
    app.project_path = format!("~/projects/{}/sample", "very-long-folder/".repeat(8));
    let text = render_text(&mut app, 120, 30);
    let (_, header) = row_with(&text, "BEANS");
    assert!(header.ends_with("● LIVE"), "{header}");
    assert!(header.contains(" · …"), "{header}");
}

#[test]
fn selected_card_has_the_accent_bar_a_raised_background_and_bold_text() {
    use ratatui::style::Modifier;
    let theme = trellis::theme::Theme::rich();
    let mut app = loaded();
    let text = render_text(&mut app, 40, 30);
    let buf = buffer(&mut app, 40, 30);
    let (y, _) = row_with(&text, "Milestone 1");
    let y = y as u16;
    assert_eq!(buf[(1, y)].symbol(), "▌");
    assert_eq!(buf[(1, y)].fg, theme.accent);
    assert_eq!(buf[(5, y)].bg, theme.sel_bg);
    assert!(buf[(5, y)].modifier.contains(Modifier::BOLD));
    let (other, _) = row_with(&text, "Sections grouped");
    assert_eq!(buf[(1, other as u16)].symbol(), " ", "the next card is not selected");
    assert_eq!(buf[(5, other as u16)].bg, theme.bg);
}

#[test]
fn the_canvas_is_painted_and_ansi_theme_leaves_it_to_the_terminal() {
    let mut app = loaded();
    let buf = buffer(&mut app, 40, 10);
    assert_eq!(buf[(0, 0)].bg, trellis::theme::Theme::rich().bg);
    app.theme = trellis::theme::Theme::ansi();
    let buf = buffer(&mut app, 40, 10);
    assert_eq!(buf[(0, 0)].bg, ratatui::style::Color::Reset);
}

#[test]
fn wide_titles_take_the_blocker_column_when_nothing_is_blocked() {
    let shown = |app: &mut App| {
        // Wide enough that the parent and milestone columns stay in both layouts.
        let (_, row) = row_with(&render_text(app, 170, 30), "demo-t7g0");
        let title = "A very long title that keeps going well past any sensible width";
        (1..=title.len()).rev().find(|&n| row.contains(&title[..n])).unwrap()
    };
    let with_blockers = shown(&mut loaded());
    let json = std::fs::read_to_string(fixture("sample.json")).unwrap();
    let beans: Vec<_> = parse_beans(&json)
        .unwrap()
        .into_iter()
        .filter(|b| b.blocked_by.is_empty() && b.id != "demo-w3n0")
        .collect();
    let mut app = App::new(&project());
    app.apply_load(Ok(beans), NOW);
    assert_eq!(
        shown(&mut app),
        with_blockers + 10,
        "the 10-column blocker column goes to the title"
    );
}

#[test]
fn working_spinner_turns_each_second() {
    use std::collections::HashMap;
    let mut app = loaded();
    app.set_agents(
        Ok(HashMap::from([(
            "demo-f3c0".to_string(),
            agent("block:1", "working", None, None),
        )])),
        NOW,
    );
    let frames: Vec<char> = (0..4)
        .map(|i| {
            let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 30)).unwrap();
            t.draw(|f| trellis::ui::render(f, &mut app, NOW + i)).unwrap();
            let text = common::buffer_text(t.backend().buffer());
            let (_, row) = row_with(&text, "f3c0 ·");
            row.trim_end().chars().last().unwrap()
        })
        .collect();
    let mut sorted = frames.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 4, "four distinct frames: {frames:?}");
}

#[test]
fn header_dot_says_live_until_checks_stop() {
    let header = |app: &mut App| row_with(&render_text(app, 40, 6), "BEANS").1;
    let mut app = loaded();
    assert!(header(&mut app).ends_with("● LIVE"));
    app.loaded_at = Some(NOW - 40);
    assert!(
        header(&mut app).ends_with("● STALE 40s"),
        "no check for 40 s reads as stale"
    );
    app.confirm_fresh(NOW);
    assert!(header(&mut app).ends_with("● LIVE"));
    app.apply_load(
        Err(SourceError::Failed {
            message: "beans: x".into(),
        }),
        NOW,
    );
    app.confirm_fresh(NOW + 30);
    assert_eq!(app.loaded_at, Some(NOW), "a failing refresh is not confirmed fresh");
}

#[test]
fn counts_and_bar_grow_in_during_the_intro() {
    let mut app = loaded();
    app.anim = 0.0;
    let start = render_text(&mut app, 120, 30);
    assert!(!start.contains('█'), "the bar starts empty");
    let (_, values) = row_with(&start, "0");
    assert!(!values.contains('9'), "counts start at zero: {values}");
    app.anim = 1.0;
    let end = render_text(&mut app, 120, 30);
    assert!(end.contains('█'));
}

#[test]
fn a_long_project_name_never_pushes_out_the_status_dot() {
    let mut app = loaded();
    app.project_name = "trellis-fixture-20261208-031301-with-more".into();
    let (_, header) = row_with(&render_text(&mut app, 40, 10), "BEANS");
    assert!(header.ends_with("● LIVE"), "{header}");
    assert!(header.contains('…'), "{header}");
}

#[test]
fn usage_strip_shows_known_figures_and_marks_stale_ones_unknown() {
    let json = std::fs::read_to_string(fixture("openusage.json")).unwrap();
    let mut app = loaded();
    app.usage = Some(trellis::usage::Usage {
        providers: trellis::usage::parse(&json).unwrap(),
        error: None,
        rounds: Default::default(),
        source: trellis::usage::Source::Openusage,
    });
    both("usage", &mut app);
    let text = render_text(&mut app, 130, 30);
    let (_, strip) = row_with(&text, "USAGE");
    assert!(strip.contains("claude █····· 15% wk"), "{strip}");
    assert!(
        strip.contains("gemini ? stale"),
        "stale is unknown, never free: {strip}"
    );
}

#[test]
fn usage_strip_shows_the_lead_s_readings_and_why_one_is_unknown() {
    let json = std::fs::read_to_string(fixture("rex-team/board.json")).unwrap();
    let mut app = loaded();
    app.usage = Some(trellis::usage::Usage {
        providers: trellis::usage::parse_board(&json).unwrap(),
        error: None,
        rounds: Default::default(),
        source: trellis::usage::Source::Lead,
    });
    let (_, strip) = row_with(&render_text(&mut app, 130, 30), "USAGE");
    assert!(strip.contains("agy ? stale"), "{strip}");
    assert!(strip.contains("claude █····· 15% wk"), "{strip}");
    assert!(!strip.contains(" pi "), "pi runs locally and has no usage: {strip}");
    let (_, narrow) = row_with(&render_text(&mut app, 40, 30), "USE");
    assert!(narrow.contains("agy ? · claude 15%"), "{narrow}");
}

#[test]
fn usage_strip_says_unknown_when_openusage_is_missing() {
    let mut app = loaded();
    app.usage = Some(trellis::usage::read("/nonexistent/openusage"));
    let (_, strip) = row_with(&render_text(&mut app, 40, 30), "USE");
    assert_eq!(strip.trim_end(), " USE unknown · openusage not found");
}

fn click(app: &mut App, column: u16, row: u16) {
    use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    app.on_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

fn tile(app: &App, kind: trellis::board::SectionKind) -> trellis::app::TileHit {
    *app.tiles.iter().find(|t| t.kind == kind).expect("that tile is drawn")
}

#[test]
fn clicking_a_count_tile_shows_only_that_section_and_again_shows_all() {
    use trellis::board::SectionKind;
    // Tall enough that the blocked section is on screen without scrolling.
    const TALL: u16 = 44;
    let mut app = loaded();
    let before = render_text(&mut app, WIDE.0, TALL);
    assert!(before.contains("demo-t5e0") && before.contains("demo-f9i0"));
    let blocked = tile(&app, SectionKind::Blocked);
    let (row, line) = row_with(&before, "BLOCKED");
    assert_eq!(row as u16, blocked.y, "the tile's area starts on its label row");
    let label_at = line.find("BLOCKED").unwrap();
    assert!(blocked.contains(line[..label_at].chars().count() as u16, blocked.y));

    click(&mut app, blocked.x + 2, blocked.y + 1);
    assert_eq!(app.selection.filter, Some(SectionKind::Blocked));
    both("filter_blocked", &mut app);
    let filtered = render_text(&mut app, WIDE.0, TALL);
    assert!(filtered.contains("demo-f9i0"), "the blocked bean stays");
    assert!(!filtered.contains("demo-t5e0"), "an up-next bean is hidden");
    assert!(filtered.contains("showing blocked only"));
    assert_eq!(app.selection.selected.as_deref(), Some("demo-f9i0"));

    click(&mut app, 0, 0);
    assert_eq!(
        app.selection.filter,
        Some(SectionKind::Blocked),
        "a click off the tiles changes nothing"
    );
    let blocked = tile(&app, SectionKind::Blocked);
    click(&mut app, blocked.x, blocked.y);
    assert_eq!(app.selection.filter, None, "the same tile again shows everything");
    assert!(render_text(&mut app, WIDE.0, TALL).contains("demo-t5e0"));
}

#[test]
fn number_keys_filter_like_the_tiles_and_0_clears() {
    use trellis::board::SectionKind;
    let mut app = loaded();
    press(&mut app, KeyCode::Char('6'));
    assert_eq!(app.selection.filter, Some(SectionKind::Done));
    let text = render_text(&mut app, NARROW.0, NARROW.1);
    assert!(text.contains("done only · 0 all"), "{text}");
    let done = tile(&app, SectionKind::Done);
    assert!(done.width > 0, "the narrow strip registers tiles too");
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(app.selection.filter, Some(SectionKind::UpNext));
    press(&mut app, KeyCode::Char('0'));
    assert_eq!(app.selection.filter, None);
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.selection.filter, None);
}

fn ctrl(app: &mut App, c: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}

fn wheel(app: &mut App, down: bool, column: u16, row: u16) {
    use ratatui::crossterm::event::{MouseEvent, MouseEventKind};
    let kind = if down {
        MouseEventKind::ScrollDown
    } else {
        MouseEventKind::ScrollUp
    };
    app.on_mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

#[test]
fn space_opens_the_selected_bean_rendered_from_markdown() {
    use ratatui::style::Modifier;
    let mut app = loaded();
    assert!(app.select_bean("demo-t5e0"));
    press(&mut app, KeyCode::Char(' '));
    assert!(app.detail.open);
    both("detail", &mut app);
    let text = render_text(&mut app, 60, 50);
    for line in [
        "Snapshot tests at 40 and 120 columns",
        "↑ in   ◐ m1a0 Milestone 1: read-only board",
        "▰▰▰▰▱▱▱▱▱▱▱▱ 2/5",
        "Checklist",
        "✓ Fixed clock and fixture project",
        "☐ Detail panel frames",
        "  ☐ narrow",
        "│ cargo test --test render",
    ] {
        assert!(text.contains(line), "missing {line:?} in\n{text}");
    }
    let buf = buffer(&mut app, 60, 50);
    let (y, line) = row_with(&text, "✓ Fixed clock");
    let x = line.chars().take_while(|c| *c != 'F').count() as u16;
    assert!(
        buf[(x, y as u16)].modifier.contains(Modifier::CROSSED_OUT),
        "done items are struck through"
    );
    let (y, line) = row_with(&text, "☐ Detail panel");
    let x = line.chars().take_while(|c| *c != 'D').count() as u16;
    assert!(!buf[(x, y as u16)].modifier.contains(Modifier::CROSSED_OUT));
    press(&mut app, KeyCode::Char(' '));
    assert!(!app.detail.open, "space again closes it");
}

#[test]
fn a_milestone_lists_its_children_and_how_many_are_done() {
    let mut app = loaded();
    press(&mut app, KeyCode::Char('o'));
    let text = render_text(&mut app, WIDE.0, 44);
    assert!(text.contains("CHILDREN 2/5 done"), "{text}");
    assert!(text.contains("✓ c5p0 Read beans through the CLI"), "{text}");
    assert!(text.contains("◐ f3c0 Sections grouped by what to do next"), "{text}");
}

#[test]
fn a_click_on_a_card_opens_it_and_never_starts_it() {
    use trellis::board::SectionKind;
    let mut app = loaded();
    press(&mut app, KeyCode::Char('3'));
    let text = render_text(&mut app, WIDE.0, WIDE.1);
    let (y, line) = row_with(&text, "Board flick");
    let x = line.find("demo-b4d0").unwrap() as u16;
    use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let cmd = app.on_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y as u16,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(cmd, None, "a click never starts a team");
    assert_eq!(app.selection.selected.as_deref(), Some("demo-b4d0"));
    assert!(app.detail.open);
    assert!(render_text(&mut app, WIDE.0, WIDE.1).contains("Reproduce at 120 columns"));
    press(&mut app, KeyCode::Esc);
    assert!(!app.detail.open, "Esc closes the bean first");
    assert_eq!(app.selection.filter, Some(SectionKind::UpNext), "and keeps the filter");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.selection.filter, None);
}

#[test]
fn the_bean_scrolls_clamps_and_starts_at_the_top_for_the_next_one() {
    let mut app = loaded();
    assert!(app.select_bean("demo-t5e0"));
    press(&mut app, KeyCode::Char(' '));
    render_text(&mut app, 40, 16);
    let page = app.detail.page;
    assert!(page > 0);
    ctrl(&mut app, 'd');
    render_text(&mut app, 40, 16);
    assert_eq!(app.detail.scroll, page / 2);
    for _ in 0..20 {
        ctrl(&mut app, 'd');
    }
    let text = render_text(&mut app, 40, 16);
    assert!(text.contains("details."), "the last line is reachable:\n{text}");
    let at_end = app.detail.scroll;
    ctrl(&mut app, 'd');
    render_text(&mut app, 40, 16);
    assert_eq!(app.detail.scroll, at_end, "scroll stops at the last line");
    let area = app.detail.area.unwrap();
    wheel(&mut app, false, area.x + 2, area.y + 2);
    render_text(&mut app, 40, 16);
    assert_eq!(app.detail.scroll, at_end - 3, "the wheel over the bean scrolls it");
    press(&mut app, KeyCode::Down);
    render_text(&mut app, 40, 16);
    assert_eq!(app.detail.scroll, 0, "another bean starts at the top");
    assert_eq!(app.selection.selected.as_deref(), Some("demo-t6f0"));
}

#[test]
fn t_shows_beans_by_parent_with_rails_and_rollups() {
    let mut app = loaded();
    press(&mut app, KeyCode::Char('t'));
    assert!(app.selection.tree);
    both("tree", &mut app);
}

#[test]
fn f_focuses_a_subtree_and_esc_steps_back_out() {
    use trellis::board::SectionKind;
    let mut app = loaded();
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(app.selection.focus.as_deref(), Some("demo-m1a0"));
    both("tree_focus", &mut app);
    let text = render_text(&mut app, NARROW.0, NARROW.1);
    assert!(text.contains("▸ only m1a0 Milestone 1"), "{text}");
    assert!(
        !text.contains("Agent dispatch"),
        "other top-level beans are hidden:\n{text}"
    );

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' '));
    assert!(app.detail.open);
    press(&mut app, KeyCode::Esc);
    assert!(!app.detail.open, "Esc closes the bean first");
    assert!(app.selection.focus.is_some());
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.selection.focus, None, "then the focus");
    assert!(app.selection.tree, "and stays in the tree");

    press(&mut app, KeyCode::Char('2'));
    assert!(!app.selection.tree, "a section filter is the status view");
    assert_eq!(app.selection.filter, Some(SectionKind::InProgress));
}

#[test]
fn p_goes_to_the_parent_and_selecting_outside_a_focus_leaves_it() {
    let mut app = loaded();
    press(&mut app, KeyCode::Char('t'));
    assert!(app.select_bean("demo-f9i0"));
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(
        app.selection.focus.as_deref(),
        Some("demo-e2b0"),
        "a leaf focuses its family"
    );
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.selection.selected.as_deref(), Some("demo-e2b0"));
    assert_eq!(
        app.selection.focus.as_deref(),
        Some("demo-e2b0"),
        "the parent is inside the focus"
    );
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(
        app.selection.selected.as_deref(),
        Some("demo-e2b0"),
        "a root has no parent"
    );
    let text = render_text(&mut app, WIDE.0, WIDE.1);
    let (_, row) = row_with(&text, "demo-e2b0");
    assert!(row.contains("◇ Agent dispatch") && row.contains("▾ 0/2"), "{row}");
    assert!(app.select_bean("demo-t5e0"));
    assert_eq!(app.selection.focus, None, "a bean outside the focus clears it");
}

fn with_round() -> App {
    let mut app = loaded();
    let board = serde_json::json!({"schema_version":1,"projects":[{"repo":"/repo","tasks":[
        {"task":"tr-demo-f3c0","stage":"review","check":"pass","review":"reject",
        "round":{"version":1,"candidate":"f1122caa455","branch":"team/demo-dev","repairs":1,"allowance":2,
        "workers":[{"role":"dev","agent":"codex","model":"local","assignments":2}],
        "observations":[{"kind":"release","result":"pending","pr":7},{"kind":"jev","result":"approval"},{"kind":"liquid","result":"distinct"}],
        "checks":[{"tool":"cargo","verdict":"pass","seconds":2.1}],
        "history":[{"role":"review","candidate":"f1122caa455","verdict":"reject"}]}},
        {"task":"fix45","stage":"needs-human","round":{"version":1,"attention":["fix_exhausted"]}}
    ]}]});
    app.usage = Some(trellis::usage::Usage {
        rounds: trellis::rounds::parse(&board.to_string(), std::path::Path::new("/repo"), true),
        ..Default::default()
    });
    app.rebuild(NOW);
    app
}

#[test]
fn round_attention_lifts_the_bean_and_keeps_evidence_in_reach() {
    let mut app = with_round();
    assert_eq!(app.board.counts.needs_you, 1);
    assert_eq!(app.next_needs_you(), None);
    assert_eq!(app.selection.selected.as_deref(), Some("demo-f3c0"));
    let narrow = render_text(&mut app, 40, 30);
    assert!(narrow.contains("image approval · 1/2 fixes"), "{narrow}");
    let wide = render_text(&mut app, 120, 30);
    assert!(wide.contains("image approval"), "{wide}");
    press(&mut app, KeyCode::Char(' '));
    let text = render_text(&mut app, 120, 42);
    for token in [
        "team/demo-dev",
        "f1122caa",
        "dev · codex · local",
        "cargo pass 2.1s",
        "review reject",
        "PR #7",
        "liquid · distinct",
    ] {
        assert!(text.contains(token), "missing {token}\n{text}");
    }
    app.usage = None;
    app.rebuild(NOW);
    assert_eq!(app.board.counts.needs_you, 0);
}

#[test]
fn rounds_view_handles_unlinked_tasks_and_cannot_dispatch() {
    let mut app = with_round();
    let selection = app.selection.selected.clone();
    press(&mut app, KeyCode::Char('R'));
    for width in [40, 120] {
        let text = render_text(&mut app, width, 40);
        assert!(text.contains("fix45") && text.contains("fix_exhausted"), "{text}");
    }
    for key in [KeyCode::Enter, KeyCode::Char('X'), KeyCode::Char('X'), KeyCode::Down] {
        assert_eq!(app.on_key(KeyEvent::new(key, KeyModifiers::NONE)), None);
    }
    press(&mut app, KeyCode::Esc);
    assert!(!app.detail.rounds);
    assert_eq!(app.selection.selected, selection);
}

#[test]
fn the_checklist_column_gives_way_to_parents_when_room_is_short() {
    let header = |w: u16| {
        let text = render_text(&mut loaded(), w, 30);
        text.lines().find(|l| l.contains("BEAN  ")).unwrap().to_string()
    };
    let (usual, wide) = (header(120), header(160));
    assert!(usual.contains("PARENT") && !usual.contains("CHECK"), "{usual}");
    assert!(wide.contains("PARENT") && wide.contains("CHECK"), "{wide}");
}

/// The fixture with the epic moved under the milestone: three levels.
fn nested() -> App {
    let json = std::fs::read_to_string(fixture("sample.json")).unwrap();
    let mut beans = parse_beans(&json).unwrap();
    let epic = beans.iter_mut().find(|b| b.id == "demo-e2b0").unwrap();
    epic.parent_id = Some("demo-m1a0".into());
    let mut app = App::new(&project());
    app.project_path = "~/projects/demo".into();
    app.apply_load(Ok(beans), NOW - 2);
    app
}

#[test]
fn a_bean_under_an_epic_names_its_milestone_in_the_status_view() {
    let mut app = nested();
    assert!(app.select_bean("demo-t0j0"));
    both("milestone", &mut app);
    assert_snapshot("milestone_170", &render_text(&mut app, 170, 30));
    let usual = render_text(&mut app, WIDE.0, WIDE.1);
    assert!(
        usual.contains("└ ◆ Milestone 1: read-only board › ◇ Agent dispatch from a card ─"),
        "{usual}"
    );
    assert!(!usual.contains("MILESTONE"), "no room for the column:\n{usual}");
    let squeezed = render_text(&mut app, 80, 30);
    assert!(squeezed.contains(" › ◇ Agent dispatch"), "{squeezed}");

    assert!(app.select_bean("demo-t6f0"));
    let alone = render_text(&mut app, WIDE.0, WIDE.1);
    assert!(!alone.contains(" › ") && !alone.contains("└ ◆"), "{alone}");
}

#[test]
fn an_open_bean_lists_everything_above_it_and_survives_a_cycle() {
    let mut app = nested();
    assert!(app.select_bean("demo-t0j0"));
    press(&mut app, KeyCode::Char(' '));
    let text = render_text(&mut app, 60, 50);
    assert!(text.contains("↑ in   ◐ m1a0 Milestone 1: read-only board"), "{text}");
    assert!(text.contains("       └╴○ e2b0 Agent dispatch from a card"), "{text}");

    let mut beans = app.beans.clone();
    let top = beans.iter_mut().find(|b| b.id == "demo-m1a0").unwrap();
    top.parent_id = Some("demo-e2b0".into());
    app.apply_load(Ok(beans), NOW);
    let looped = render_text(&mut app, 60, 50);
    assert_eq!(looped.matches("Agent dispatch from a card").count(), 1, "{looped}");
}
