//! Shared helpers for integration tests: fixture paths, a fixed clock and
//! text snapshots of a rendered frame.

#![allow(dead_code)]

use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use trellis::app::App;
use trellis::ui;

/// 2026-12-08T07:00:00Z: the fixed "now" every rendering test uses.
pub const NOW: i64 = 1_796_713_200;

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

pub fn updating() -> bool {
    std::env::var("TRELLIS_UPDATE_SNAPSHOTS").is_ok_and(|v| v == "1")
}

/// Render `app` into a `width` × `height` buffer and return its text, one
/// line per row, wide characters counted once.
pub fn render_text(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| ui::render(f, app, NOW)).unwrap();
    buffer_text(terminal.backend().buffer())
}

/// A buffer's text, one line per row, wide characters counted once.
pub fn buffer_text(buf: &ratatui::buffer::Buffer) -> String {
    let (width, height) = (buf.area.width, buf.area.height);
    let mut out = String::new();
    for y in 0..height {
        let mut skip = 0usize;
        let mut row = String::new();
        for x in 0..width {
            let cell = &buf[(x, y)];
            if skip == 0 {
                row.push_str(cell.symbol());
            }
            skip = skip
                .max(unicode_width::UnicodeWidthStr::width(cell.symbol()))
                .saturating_sub(1);
        }
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

/// Compare against `tests/snapshots/<name>.txt`; rewrite it when
/// TRELLIS_UPDATE_SNAPSHOTS=1.
pub fn assert_snapshot(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(format!("{name}.txt"));
    if updating() {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing snapshot {}; run TRELLIS_UPDATE_SNAPSHOTS=1 cargo test and review it",
            path.display()
        )
    });
    if expected != actual {
        panic!(
            "snapshot {name} differs.\n--- expected ({})\n{expected}\n--- actual\n{actual}\nIf the change is intended, run TRELLIS_UPDATE_SNAPSHOTS=1 cargo test and review the diff.",
            path.display()
        );
    }
}
