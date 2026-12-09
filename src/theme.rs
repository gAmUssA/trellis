//! Colours. `rich` is a truecolor palette that paints its own dark canvas
//! (ADR 0006); `ansi` uses named colours only, for terminals without
//! truecolor, so the terminal theme decides.

use ratatui::style::{Color, Modifier, Style};

use crate::board::SectionKind;
use crate::model::Kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Canvas behind everything; `Reset` leaves the terminal's own.
    pub bg: Color,
    /// Background of the selected card.
    pub sel_bg: Color,
    pub text: Color,
    /// Labels, metadata, hints.
    pub dim: Color,
    /// Rules, borders, dotted remainders.
    pub faint: Color,
    pub accent: Color,
    pub warn: Color,
    pub bad: Color,
    pub ok: Color,
    sections: [Color; 6],
}

const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8 & 0xff) as u8, (hex & 0xff) as u8)
}

impl Theme {
    pub const fn rich() -> Self {
        Self {
            bg: rgb(0x0b1310),
            sel_bg: rgb(0x14241d),
            text: rgb(0xc9d6d0),
            dim: rgb(0x6c7f77),
            faint: rgb(0x2a3b34),
            accent: rgb(0x4ade80),
            warn: rgb(0xe8c15a),
            bad: rgb(0xe5675f),
            ok: rgb(0x4ade80),
            // needs you, in progress, up next, blocked, draft, done
            sections: [
                rgb(0xe8c15a),
                rgb(0x4ade80),
                rgb(0x8fdcb0),
                rgb(0x5f86a8),
                rgb(0x6f7f8c),
                rgb(0x2f8a5f),
            ],
        }
    }

    pub const fn ansi() -> Self {
        Self {
            bg: Color::Reset,
            sel_bg: Color::Reset,
            text: Color::Reset,
            dim: Color::DarkGray,
            faint: Color::DarkGray,
            accent: Color::Cyan,
            warn: Color::Yellow,
            bad: Color::Red,
            ok: Color::Green,
            sections: [
                Color::Yellow,
                Color::Cyan,
                Color::Green,
                Color::Blue,
                Color::DarkGray,
                Color::Green,
            ],
        }
    }

    /// Truecolor when the terminal says so (`COLORTERM=truecolor|24bit`),
    /// unless `TRELLIS_THEME=ansi`.
    pub fn detect() -> Self {
        let forced = std::env::var("TRELLIS_THEME").unwrap_or_default();
        let truecolor = matches!(std::env::var("COLORTERM").as_deref(), Ok("truecolor" | "24bit"));
        match forced.as_str() {
            "ansi" => Self::ansi(),
            "rich" => Self::rich(),
            _ if truecolor => Self::rich(),
            _ => Self::ansi(),
        }
    }

    pub fn section(&self, kind: SectionKind) -> Color {
        let i = match kind {
            SectionKind::NeedsYou => 0,
            SectionKind::InProgress => 1,
            SectionKind::UpNext => 2,
            SectionKind::Blocked => 3,
            SectionKind::Draft => 4,
            SectionKind::Done => 5,
        };
        self.sections[i]
    }

    pub fn kind(&self, kind: &Kind) -> Color {
        match kind {
            Kind::Bug => self.bad,
            Kind::Milestone | Kind::Epic => self.warn,
            _ => self.text,
        }
    }

    pub fn plain(&self) -> Style {
        Style::new().fg(self.text)
    }

    pub fn dimmed(&self) -> Style {
        Style::new().fg(self.dim)
    }

    pub fn faintly(&self) -> Style {
        Style::new().fg(self.faint)
    }

    pub fn strong(&self) -> Style {
        Style::new().fg(self.text).add_modifier(Modifier::BOLD)
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::rich()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rich_is_truecolor_and_ansi_uses_named_colours_only() {
        assert_eq!(Theme::rich().accent, Color::Rgb(0x4a, 0xde, 0x80));
        let a = Theme::ansi();
        for c in [a.bg, a.text, a.dim, a.faint, a.accent, a.warn, a.bad, a.ok] {
            assert!(!matches!(c, Color::Rgb(..) | Color::Indexed(_)), "{c:?}");
        }
    }

    #[test]
    fn every_section_has_its_own_rich_colour() {
        let t = Theme::rich();
        let mut colours: Vec<String> = SectionKind::ORDER
            .iter()
            .map(|&k| format!("{:?}", t.section(k)))
            .collect();
        colours.sort();
        colours.dedup();
        assert_eq!(colours.len(), SectionKind::ORDER.len());
    }
}
