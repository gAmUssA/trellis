//! The board model: beans grouped into sections, plus selection. Pure: no
//! terminal types, no clock reads (callers pass `now`).

use std::collections::{HashMap, HashSet};

use crate::model::{Bean, Kind, Priority, Status};
use crate::time::format_age;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionKind {
    /// Beans whose agent is blocked or failed (slice 3).
    NeedsYou,
    InProgress,
    UpNext,
    Blocked,
    Draft,
    Done,
}

impl SectionKind {
    pub const ORDER: [SectionKind; 6] = [
        Self::NeedsYou,
        Self::InProgress,
        Self::UpNext,
        Self::Blocked,
        Self::Draft,
        Self::Done,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::NeedsYou => "NEEDS YOU",
            Self::InProgress => "IN PROGRESS",
            Self::UpNext => "UP NEXT",
            Self::Blocked => "BLOCKED",
            Self::Draft => "DRAFT",
            Self::Done => "DONE",
        }
    }
}

/// One bean as the board shows it. Text is pre-formatted; the view only lays it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: String,
    pub short_id: String,
    pub title: String,
    pub kind: Kind,
    pub priority: Priority,
    /// Short id of the first open blocker, if any.
    pub blocker: Option<String>,
    /// Short id of the parent bean, if any.
    pub parent: Option<String>,
    pub age: String,
    /// Status label when it is not one of the known ones (shown so nothing hides).
    pub odd_status: Option<String>,
    /// Checked and total task-list items, when the body has any.
    pub checklist: Option<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub kind: SectionKind,
    pub cards: Vec<Card>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub needs_you: usize,
    pub in_progress: usize,
    pub up_next: usize,
    pub blocked: usize,
    pub draft: usize,
    pub done: usize,
    pub scrapped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub sections: Vec<Section>,
    pub counts: Counts,
}

/// Strip the project prefix from an id; without a known prefix, keep what
/// follows the last `-`.
pub fn short_id(id: &str, prefix: Option<&str>) -> String {
    if let Some(rest) = prefix.and_then(|p| id.strip_prefix(p)).filter(|r| !r.is_empty()) {
        return rest.to_string();
    }
    id.rsplit_once('-')
        .map(|(_, r)| r)
        .filter(|r| !r.is_empty())
        .unwrap_or(id)
        .to_string()
}

impl Board {
    /// `needs_you` holds the ids of beans whose agent waits on the user; they
    /// leave their status section for NEEDS YOU.
    pub fn build(beans: &[Bean], prefix: Option<&str>, now: i64, needs_you: &HashSet<String>) -> Self {
        let status_of: HashMap<&str, &Status> = beans.iter().map(|b| (b.id.as_str(), &b.status)).collect();
        // A blocker id beans no longer knows about counts as open: better a false
        // "blocked" than starting work that something still gates.
        let open_blocker = |b: &Bean| -> Option<String> {
            b.blocked_by
                .iter()
                .find(|id| status_of.get(id.as_str()).is_none_or(|s| !s.is_closed()))
                .map(|id| short_id(id, prefix))
        };

        let mut buckets: HashMap<SectionKind, Vec<&Bean>> = HashMap::new();
        let mut counts = Counts::default();
        for b in beans {
            let kind = match &b.status {
                _ if needs_you.contains(&b.id) => SectionKind::NeedsYou,
                Status::InProgress => SectionKind::InProgress,
                Status::Todo if open_blocker(b).is_some() => SectionKind::Blocked,
                Status::Todo | Status::Other(_) => SectionKind::UpNext,
                Status::Draft => SectionKind::Draft,
                Status::Completed => SectionKind::Done,
                Status::Scrapped => {
                    counts.scrapped += 1;
                    continue;
                }
            };
            match kind {
                SectionKind::NeedsYou => counts.needs_you += 1,
                SectionKind::InProgress => counts.in_progress += 1,
                SectionKind::UpNext => counts.up_next += 1,
                SectionKind::Blocked => counts.blocked += 1,
                SectionKind::Draft => counts.draft += 1,
                SectionKind::Done => counts.done += 1,
            }
            buckets.entry(kind).or_default().push(b);
        }

        let sections = SectionKind::ORDER
            .iter()
            .map(|&kind| {
                let mut list = buckets.remove(&kind).unwrap_or_default();
                if kind == SectionKind::Done {
                    list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
                } else {
                    list.sort_by(|a, b| {
                        a.priority
                            .rank()
                            .cmp(&b.priority.rank())
                            .then_with(|| b.updated_at.cmp(&a.updated_at))
                            .then_with(|| a.id.cmp(&b.id))
                    });
                }
                let cards = list
                    .into_iter()
                    .map(|b| Card {
                        id: b.id.clone(),
                        short_id: short_id(&b.id, prefix),
                        title: b.title.clone(),
                        kind: b.kind.clone(),
                        priority: b.priority.clone(),
                        blocker: open_blocker(b),
                        parent: b.parent_id.as_deref().map(|p| short_id(p, prefix)),
                        age: format_age(b.updated_at, now),
                        odd_status: match &b.status {
                            Status::Other(s) => Some(s.clone()),
                            _ => None,
                        },
                        checklist: (b.checklist.1 > 0).then_some(b.checklist),
                    })
                    .collect();
                Section { kind, cards }
            })
            .collect();
        Self { sections, counts }
    }

    pub fn is_empty(&self) -> bool {
        self.sections.iter().all(|s| s.cards.is_empty()) && self.counts.scrapped == 0
    }

    /// Card ids in screen order, honouring whether DONE is expanded and a
    /// section filter; filtering to DONE shows it whatever `show_done` says.
    pub fn visible_ids(&self, show_done: bool, filter: Option<SectionKind>) -> Vec<&str> {
        self.sections
            .iter()
            .filter(|s| filter.is_none_or(|f| f == s.kind))
            .filter(|s| show_done || filter == Some(SectionKind::Done) || s.kind != SectionKind::Done)
            .flat_map(|s| s.cards.iter().map(|c| c.id.as_str()))
            .collect()
    }

    pub fn section_of(&self, id: &str) -> Option<SectionKind> {
        self.sections
            .iter()
            .find(|s| s.cards.iter().any(|c| c.id == id))
            .map(|s| s.kind)
    }
}

/// Selection, DONE expansion and the section filter. Kept by bean id so a
/// refresh that reorders cards does not move the user's place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub selected: Option<String>,
    pub show_done: bool,
    /// Only this section is shown, when set (a count tile was clicked).
    pub filter: Option<SectionKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up(usize),
    Down(usize),
    First,
    Last,
    NextSection,
    PrevSection,
}

impl Selection {
    /// Re-anchor after a reload: keep the selected bean if still visible,
    /// otherwise fall back to the first visible card.
    pub fn reconcile(&mut self, board: &Board) {
        let ids = board.visible_ids(self.show_done, self.filter);
        let keep = self.selected.as_deref().is_some_and(|s| ids.contains(&s));
        if !keep {
            self.selected = ids.first().map(|s| s.to_string());
        }
    }

    pub fn apply(&mut self, board: &Board, mv: Move) {
        let ids = board.visible_ids(self.show_done, self.filter);
        if ids.is_empty() {
            self.selected = None;
            return;
        }
        let cur = self
            .selected
            .as_deref()
            .and_then(|s| ids.iter().position(|i| *i == s))
            .unwrap_or(0);
        let last = ids.len() - 1;
        let next = match mv {
            Move::Up(n) => cur.saturating_sub(n),
            Move::Down(n) => (cur + n).min(last),
            Move::First => 0,
            Move::Last => last,
            Move::NextSection | Move::PrevSection => {
                let here = board.section_of(ids[cur]);
                let starts: Vec<usize> = (0..ids.len())
                    .filter(|&i| i == 0 || board.section_of(ids[i]) != board.section_of(ids[i - 1]))
                    .collect();
                let my_start = starts.iter().rev().find(|&&s| s <= cur).copied().unwrap_or(0);
                debug_assert_eq!(board.section_of(ids[my_start]), here);
                if mv == Move::NextSection {
                    starts.iter().find(|&&s| s > cur).copied().unwrap_or(my_start)
                } else if cur > my_start {
                    my_start
                } else {
                    starts
                        .iter()
                        .rev()
                        .find(|&&s| s < my_start)
                        .copied()
                        .unwrap_or(my_start)
                }
            }
        };
        self.selected = Some(ids[next].to_string());
    }

    pub fn toggle_done(&mut self, board: &Board) {
        self.show_done = !self.show_done;
        self.reconcile(board);
    }

    /// Show only `kind`, or everything again when it is already the filter.
    pub fn toggle_filter(&mut self, board: &Board, kind: SectionKind) {
        self.set_filter(board, (self.filter != Some(kind)).then_some(kind));
    }

    pub fn set_filter(&mut self, board: &Board, filter: Option<SectionKind>) {
        self.filter = filter;
        self.reconcile(board);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bean(id: &str, status: &str, priority: &str, updated: i64, blocked_by: &[&str]) -> Bean {
        Bean {
            id: id.into(),
            title: format!("title {id}"),
            status: Status::parse(status),
            kind: Kind::Task,
            priority: Priority::parse(priority),
            tags: vec![],
            parent_id: None,
            blocked_by: blocked_by.iter().map(|s| s.to_string()).collect(),
            created_at: 0,
            updated_at: updated,
            etag: String::new(),
            body: String::new(),
            checklist: (0, 0),
        }
    }

    fn ids(board: &Board, kind: SectionKind) -> Vec<&str> {
        board
            .sections
            .iter()
            .find(|s| s.kind == kind)
            .unwrap()
            .cards
            .iter()
            .map(|c| c.id.as_str())
            .collect()
    }

    #[test]
    fn short_ids_drop_the_project_prefix() {
        assert_eq!(short_id("lcars-e15d", Some("lcars-")), "e15d");
        assert_eq!(short_id("lcars-e15d", None), "e15d");
        assert_eq!(short_id("herdr-observatory-ab12", Some("herdr-observatory-")), "ab12");
        assert_eq!(short_id("plain", None), "plain");
        assert_eq!(short_id("x-", Some("x-")), "x-");
    }

    #[test]
    fn beans_land_in_one_section_by_status_and_blockers() {
        let beans = vec![
            bean("p-1", "in-progress", "normal", 0, &[]),
            bean("p-2", "todo", "normal", 0, &[]),
            bean("p-3", "todo", "normal", 0, &["p-2"]),
            bean("p-4", "todo", "normal", 0, &["p-9"]),
            bean("p-5", "todo", "normal", 0, &["p-6"]),
            bean("p-6", "scrapped", "normal", 0, &[]),
            bean("p-7", "draft", "normal", 0, &[]),
            bean("p-8", "completed", "normal", 0, &[]),
            bean("p-10", "parked", "normal", 0, &[]),
        ];
        let b = Board::build(&beans, Some("p-"), 0, &HashSet::new());
        assert_eq!(ids(&b, SectionKind::InProgress), ["p-1"]);
        assert_eq!(ids(&b, SectionKind::UpNext), ["p-10", "p-2", "p-5"]);
        assert_eq!(ids(&b, SectionKind::Blocked), ["p-3", "p-4"]);
        assert_eq!(ids(&b, SectionKind::Draft), ["p-7"]);
        assert_eq!(ids(&b, SectionKind::Done), ["p-8"]);
        let c = &b.counts;
        assert_eq!(
            (c.in_progress, c.up_next, c.blocked, c.draft, c.done, c.scrapped),
            (1, 3, 2, 1, 1, 1)
        );
        let p10 = &b.sections.iter().find(|s| s.kind == SectionKind::UpNext).unwrap().cards[0];
        assert_eq!(p10.odd_status.as_deref(), Some("parked"));
        let p3 = &b
            .sections
            .iter()
            .find(|s| s.kind == SectionKind::Blocked)
            .unwrap()
            .cards[0];
        assert_eq!(p3.blocker.as_deref(), Some("2"));
    }

    #[test]
    fn sections_sort_by_priority_then_recent_and_done_by_recent() {
        let beans = vec![
            bean("p-a", "todo", "low", 50, &[]),
            bean("p-b", "todo", "critical", 10, &[]),
            bean("p-c", "todo", "normal", 30, &[]),
            bean("p-d", "todo", "normal", 40, &[]),
            bean("p-e", "todo", "deferred", 99, &[]),
            bean("p-f", "completed", "critical", 1, &[]),
            bean("p-g", "completed", "low", 2, &[]),
        ];
        let b = Board::build(&beans, None, 100, &HashSet::new());
        assert_eq!(ids(&b, SectionKind::UpNext), ["p-b", "p-d", "p-c", "p-a", "p-e"]);
        assert_eq!(ids(&b, SectionKind::Done), ["p-g", "p-f"]);
        assert_eq!(
            b.sections.iter().find(|s| s.kind == SectionKind::UpNext).unwrap().cards[0].age,
            "1m"
        );
    }

    fn sample() -> Board {
        let beans = vec![
            bean("p-1", "in-progress", "normal", 0, &[]),
            bean("p-2", "in-progress", "normal", 0, &[]),
            bean("p-3", "todo", "normal", 0, &[]),
            bean("p-4", "draft", "normal", 0, &[]),
            bean("p-5", "completed", "normal", 0, &[]),
        ];
        Board::build(&beans, None, 0, &HashSet::new())
    }

    #[test]
    fn moves_clamp_at_the_ends_and_skip_hidden_done() {
        let b = sample();
        let mut s = Selection::default();
        s.reconcile(&b);
        assert_eq!(s.selected.as_deref(), Some("p-1"));
        s.apply(&b, Move::Up(1));
        assert_eq!(s.selected.as_deref(), Some("p-1"));
        s.apply(&b, Move::Down(10));
        assert_eq!(s.selected.as_deref(), Some("p-4"));
        s.toggle_done(&b);
        s.apply(&b, Move::Last);
        assert_eq!(s.selected.as_deref(), Some("p-5"));
        s.toggle_done(&b);
        assert_eq!(
            s.selected.as_deref(),
            Some("p-1"),
            "hidden selection falls back to the first card"
        );
    }

    #[test]
    fn section_jumps_go_to_section_starts() {
        let b = sample();
        let mut s = Selection {
            selected: Some("p-2".into()),
            show_done: false,
            filter: None,
        };
        s.apply(&b, Move::NextSection);
        assert_eq!(s.selected.as_deref(), Some("p-3"));
        s.apply(&b, Move::NextSection);
        assert_eq!(s.selected.as_deref(), Some("p-4"));
        s.apply(&b, Move::NextSection);
        assert_eq!(s.selected.as_deref(), Some("p-4"), "last section stays");
        s.apply(&b, Move::PrevSection);
        assert_eq!(s.selected.as_deref(), Some("p-3"));
        s.selected = Some("p-2".into());
        s.apply(&b, Move::PrevSection);
        assert_eq!(s.selected.as_deref(), Some("p-1"), "mid-section goes to its own start");
        s.apply(&b, Move::PrevSection);
        assert_eq!(s.selected.as_deref(), Some("p-1"));
    }

    #[test]
    fn beans_whose_agent_needs_you_move_to_the_top_section() {
        let beans = vec![
            bean("p-1", "in-progress", "normal", 0, &[]),
            bean("p-2", "completed", "normal", 0, &[]),
        ];
        let needs: HashSet<String> = ["p-1".to_string(), "p-2".to_string()].into();
        let b = Board::build(&beans, None, 0, &needs);
        assert_eq!(b.sections[0].kind, SectionKind::NeedsYou);
        assert_eq!(ids(&b, SectionKind::NeedsYou), ["p-1", "p-2"]);
        assert!(ids(&b, SectionKind::InProgress).is_empty());
        assert_eq!((b.counts.needs_you, b.counts.in_progress, b.counts.done), (2, 0, 0));
    }

    #[test]
    fn a_filter_shows_one_section_and_clicking_it_again_clears_it() {
        let b = sample();
        let mut s = Selection::default();
        s.reconcile(&b);
        s.toggle_filter(&b, SectionKind::InProgress);
        assert_eq!(b.visible_ids(s.show_done, s.filter), ["p-1", "p-2"]);
        s.apply(&b, Move::Last);
        assert_eq!(s.selected.as_deref(), Some("p-2"), "moves stay inside the filter");
        s.toggle_filter(&b, SectionKind::Draft);
        assert_eq!(
            s.selected.as_deref(),
            Some("p-4"),
            "the selection follows into the new filter"
        );
        s.toggle_filter(&b, SectionKind::Done);
        assert_eq!(
            b.visible_ids(s.show_done, s.filter),
            ["p-5"],
            "done shows while it is the filter"
        );
        assert!(!s.show_done);
        s.toggle_filter(&b, SectionKind::Done);
        assert_eq!(s.filter, None);
        assert_eq!(b.visible_ids(s.show_done, s.filter), ["p-1", "p-2", "p-3", "p-4"]);
        s.set_filter(&b, Some(SectionKind::Blocked));
        assert!(b.visible_ids(s.show_done, s.filter).is_empty());
        assert_eq!(s.selected, None, "an empty filter selects nothing");
    }

    #[test]
    fn empty_board_selects_nothing() {
        let b = Board::build(&[], None, 0, &HashSet::new());
        assert!(b.is_empty());
        let mut s = Selection::default();
        s.apply(&b, Move::Down(1));
        assert_eq!(s.selected, None);
    }
}
