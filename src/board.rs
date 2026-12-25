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

/// The milestone a card belongs to, directly or through other beans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone {
    pub short_id: String,
    pub title: String,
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
    /// The nearest milestone above it, if any.
    pub milestone: Option<Milestone>,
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
    /// Bean id → its parent's id, for parents on the board (not scrapped).
    pub parents: HashMap<String, String>,
}

/// One row of the tree view: a card, where it hangs, and how its children are doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub card: Card,
    pub section: SectionKind,
    /// 0 for a root (or the focused bean).
    pub depth: usize,
    /// For each ancestor level from the root's children down: a later sibling
    /// follows at that level, so a rail (`│`) continues through this row.
    pub rails: Vec<bool>,
    /// The last of its siblings (`└` rather than `├`).
    pub last: bool,
    /// Completed and total children, scrapped ones left out; (0, 0) for a leaf.
    pub children: (usize, usize),
}

/// Tree order among siblings: open before done, bigger containers first,
/// then priority and id.
fn kind_rank(k: &Kind) -> u8 {
    match k {
        Kind::Milestone => 0,
        Kind::Epic => 1,
        Kind::Feature => 2,
        Kind::Bug => 3,
        Kind::Task => 4,
        Kind::Other(_) => 5,
    }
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

        // Scrapped beans are off the board, so nothing hangs from them.
        let on_board: HashMap<&str, &Bean> = beans
            .iter()
            .filter(|b| b.status != Status::Scrapped)
            .map(|b| (b.id.as_str(), b))
            .collect();
        let milestone_above = |b: &Bean| {
            let mut seen = HashSet::from([b.id.as_str()]);
            let mut next = b.parent_id.as_deref();
            while let Some(up) = next.and_then(|id| on_board.get(id)) {
                if !seen.insert(up.id.as_str()) {
                    return None;
                }
                if up.kind == Kind::Milestone {
                    return Some(Milestone {
                        short_id: short_id(&up.id, prefix),
                        title: up.title.clone(),
                    });
                }
                next = up.parent_id.as_deref();
            }
            None
        };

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
                        milestone: milestone_above(b),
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
        let parents = beans
            .iter()
            .filter(|b| on_board.contains_key(b.id.as_str()))
            .filter_map(|b| {
                let p = b.parent_id.as_deref().filter(|p| on_board.contains_key(p))?;
                Some((b.id.clone(), p.to_string()))
            })
            .collect();
        Self {
            sections,
            counts,
            parents,
        }
    }

    fn card_of(&self, id: &str) -> Option<(&Card, SectionKind)> {
        self.sections
            .iter()
            .find_map(|s| s.cards.iter().find(|c| c.id == id).map(|c| (c, s.kind)))
    }

    /// Children of `id` (or the roots, for `None`) in tree order.
    fn children_of(&self, id: Option<&str>) -> Vec<(&Card, SectionKind)> {
        let mut out: Vec<(&Card, SectionKind)> = self
            .sections
            .iter()
            .flat_map(|s| s.cards.iter().map(move |c| (c, s.kind)))
            .filter(|(c, _)| self.parents.get(&c.id).map(String::as_str) == id)
            .collect();
        out.sort_by(|(a, ak), (b, bk)| {
            (*ak == SectionKind::Done)
                .cmp(&(*bk == SectionKind::Done))
                .then(kind_rank(&a.kind).cmp(&kind_rank(&b.kind)))
                .then(a.priority.rank().cmp(&b.priority.rank()))
                .then(a.id.cmp(&b.id))
        });
        out
    }

    /// The bean or something under it is still open.
    fn open_below(&self, id: &str, seen: &mut HashSet<String>) -> bool {
        if !seen.insert(id.to_string()) {
            return false;
        }
        self.card_of(id).is_some_and(|(_, k)| k != SectionKind::Done)
            || self
                .children_of(Some(id))
                .iter()
                .any(|(c, _)| self.open_below(&c.id, seen))
    }

    /// Beans by parent, depth first. Done beans show only with `show_done`
    /// or when something under them is open. With `focus`, only that bean
    /// and what hangs under it. A parent cycle shows each bean once.
    pub fn tree(&self, show_done: bool, focus: Option<&str>) -> Vec<TreeRow> {
        let shown = |card: &Card, kind: SectionKind| {
            show_done || kind != SectionKind::Done || self.open_below(&card.id, &mut HashSet::new())
        };
        let mut rows = vec![];
        let mut seen: HashSet<String> = HashSet::new();
        let tops: Vec<(&Card, SectionKind)> = match focus {
            Some(f) => self.card_of(f).into_iter().collect(),
            None => self.children_of(None),
        };
        let tops: Vec<_> = tops.into_iter().filter(|(c, k)| shown(c, *k)).collect();
        let n = tops.len();
        for (i, (card, kind)) in tops.into_iter().enumerate() {
            self.walk(card, kind, 0, vec![], i + 1 == n, &shown, &mut seen, &mut rows);
        }
        if focus.is_none() {
            // Beans in a parent cycle have no root to hang from.
            let left: Vec<(&Card, SectionKind)> = self
                .sections
                .iter()
                .flat_map(|s| s.cards.iter().map(move |c| (c, s.kind)))
                .filter(|(c, k)| !seen.contains(&c.id) && shown(c, *k))
                .collect();
            for (card, kind) in left {
                if !seen.contains(&card.id) {
                    self.walk(card, kind, 0, vec![], true, &shown, &mut seen, &mut rows);
                }
            }
        }
        rows
    }

    #[allow(clippy::too_many_arguments)] // a recursive walk's state; a struct would only rename it
    fn walk(
        &self,
        card: &Card,
        section: SectionKind,
        depth: usize,
        rails: Vec<bool>,
        last: bool,
        shown: &dyn Fn(&Card, SectionKind) -> bool,
        seen: &mut HashSet<String>,
        rows: &mut Vec<TreeRow>,
    ) {
        if !seen.insert(card.id.clone()) {
            return;
        }
        let kids = self.children_of(Some(&card.id));
        let done = kids.iter().filter(|(_, k)| *k == SectionKind::Done).count();
        rows.push(TreeRow {
            card: card.clone(),
            section,
            depth,
            rails: rails.clone(),
            last,
            children: (done, kids.len()),
        });
        let visible: Vec<_> = kids
            .into_iter()
            .filter(|(c, k)| !seen.contains(&c.id) && shown(c, *k))
            .collect();
        let n = visible.len();
        let mut below = rails;
        if depth > 0 {
            below.push(!last);
        }
        for (i, (c, k)) in visible.into_iter().enumerate() {
            self.walk(c, k, depth + 1, below.clone(), i + 1 == n, shown, seen, rows);
        }
    }

    /// The bean and its ancestors' ids, nearest first.
    pub fn lineage(&self, id: &str) -> Vec<String> {
        let mut out = vec![id.to_string()];
        while let Some(p) = self.parents.get(out.last().map_or("", String::as_str)) {
            if out.contains(p) {
                break;
            }
            out.push(p.clone());
        }
        out
    }

    /// The cards above `id`, topmost first.
    pub fn ancestors(&self, id: &str) -> Vec<&Card> {
        let mut up: Vec<&Card> = self
            .lineage(id)
            .iter()
            .skip(1)
            .filter_map(|a| self.card_of(a).map(|(c, _)| c))
            .collect();
        up.reverse();
        up
    }

    /// Ids in screen order for the current view, each with the group it
    /// belongs to (its section, or in the tree its top-level bean), for Tab.
    pub fn visible(&self, sel: &Selection) -> Vec<(String, String)> {
        if sel.tree {
            let rows = self.tree(sel.show_done, sel.focus.as_deref());
            let mut top = String::new();
            rows.into_iter()
                .map(|r| {
                    if r.depth == 0 {
                        top = r.card.id.clone();
                    }
                    (r.card.id, top.clone())
                })
                .collect()
        } else {
            self.visible_ids(sel.show_done, sel.filter)
                .into_iter()
                .map(|id| {
                    let group = format!("{:?}", self.section_of(id));
                    (id.to_string(), group)
                })
                .collect()
        }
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
    /// Beans by parent instead of by status (`t`).
    pub tree: bool,
    /// The tree shows only this bean and what hangs under it (`f`).
    pub focus: Option<String>,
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
        if self.focus.as_deref().is_some_and(|f| board.card_of(f).is_none()) {
            self.focus = None;
        }
        let ids = board.visible(self);
        let keep = self
            .selected
            .as_deref()
            .is_some_and(|s| ids.iter().any(|(i, _)| i == s));
        if !keep {
            self.selected = ids.first().map(|(i, _)| i.clone());
        }
    }

    pub fn apply(&mut self, board: &Board, mv: Move) {
        let rows = board.visible(self);
        if rows.is_empty() {
            self.selected = None;
            return;
        }
        let cur = self
            .selected
            .as_deref()
            .and_then(|s| rows.iter().position(|(i, _)| i == s))
            .unwrap_or(0);
        let last = rows.len() - 1;
        let next = match mv {
            Move::Up(n) => cur.saturating_sub(n),
            Move::Down(n) => (cur + n).min(last),
            Move::First => 0,
            Move::Last => last,
            Move::NextSection | Move::PrevSection => {
                let starts: Vec<usize> = (0..rows.len())
                    .filter(|&i| i == 0 || rows[i].1 != rows[i - 1].1)
                    .collect();
                let my_start = starts.iter().rev().find(|&&s| s <= cur).copied().unwrap_or(0);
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
        self.selected = Some(rows[next].0.clone());
    }

    /// Switch between the status sections and the tree; a filter or focus
    /// belongs to one view, so neither carries over.
    pub fn toggle_tree(&mut self, board: &Board) {
        self.tree = !self.tree;
        self.filter = None;
        self.focus = None;
        self.reconcile(board);
    }

    /// Show only the selected bean's subtree (a leaf's parent's, so its
    /// siblings show too), or the whole tree again when that is the focus.
    pub fn toggle_focus(&mut self, board: &Board) {
        let Some(sel) = self.selected.clone() else {
            return;
        };
        let has_children = board.parents.values().any(|p| *p == sel);
        let Some(target) = (if has_children {
            Some(sel)
        } else {
            board.parents.get(&sel).cloned()
        }) else {
            return;
        };
        self.tree = true;
        self.filter = None;
        self.focus = (self.focus.as_deref() != Some(target.as_str())).then_some(target);
        self.reconcile(board);
    }

    pub fn toggle_done(&mut self, board: &Board) {
        self.show_done = !self.show_done;
        self.reconcile(board);
    }

    /// Show only `kind`, or everything again when it is already the filter.
    pub fn toggle_filter(&mut self, board: &Board, kind: SectionKind) {
        self.set_filter(board, (self.filter != Some(kind)).then_some(kind));
    }

    /// A filter is a status-view thing: setting one leaves the tree.
    pub fn set_filter(&mut self, board: &Board, filter: Option<SectionKind>) {
        self.filter = filter;
        if filter.is_some() {
            self.tree = false;
            self.focus = None;
        }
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
            ..Selection::default()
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

    fn child(id: &str, status: &str, kind: Kind, parent: Option<&str>) -> Bean {
        let mut b = bean(id, status, "normal", 0, &[]);
        b.kind = kind;
        b.parent_id = parent.map(String::from);
        b
    }

    /// `depth guides id rollup` per row, for compact assertions.
    fn shape(rows: &[TreeRow]) -> Vec<String> {
        rows.iter()
            .map(|r| {
                let rails: String = r.rails.iter().map(|&on| if on { '|' } else { '.' }).collect();
                let edge = if r.depth == 0 {
                    ""
                } else if r.last {
                    "`"
                } else {
                    "+"
                };
                format!("{rails}{edge}{} {}/{}", r.card.id, r.children.0, r.children.1)
            })
            .collect()
    }

    fn forest() -> Vec<Bean> {
        vec![
            child("p-t1", "todo", Kind::Task, None),
            child("p-e1", "todo", Kind::Epic, Some("p-m1")),
            child("p-m1", "in-progress", Kind::Milestone, None),
            child("p-f1", "todo", Kind::Feature, Some("p-e1")),
            child("p-f2", "completed", Kind::Feature, Some("p-e1")),
            child("p-b1", "todo", Kind::Bug, Some("p-m1")),
            child("p-x1", "scrapped", Kind::Task, Some("p-m1")),
            child("p-o1", "todo", Kind::Task, Some("p-gone")),
        ]
    }

    #[test]
    fn tree_nests_by_parent_with_rails_and_child_rollups() {
        let b = Board::build(&forest(), Some("p-"), 0, &HashSet::new());
        assert_eq!(
            shape(&b.tree(true, None)),
            [
                "p-m1 0/2",
                "+p-e1 1/2",
                "|+p-f1 0/0",
                "|`p-f2 0/0",
                "`p-b1 0/0",
                "p-o1 0/0",
                "p-t1 0/0",
            ],
            "containers first, done last; scrapped beans hidden; a missing parent makes a root"
        );
        assert_eq!(
            shape(&b.tree(false, None)),
            [
                "p-m1 0/2",
                "+p-e1 1/2",
                "|`p-f1 0/0",
                "`p-b1 0/0",
                "p-o1 0/0",
                "p-t1 0/0"
            ],
            "done beans hide unless something under them is open"
        );
    }

    #[test]
    fn a_done_parent_stays_while_a_child_is_open() {
        let beans = vec![
            child("p-e1", "completed", Kind::Epic, None),
            child("p-t1", "todo", Kind::Task, Some("p-e1")),
            child("p-e2", "completed", Kind::Epic, None),
            child("p-t2", "completed", Kind::Task, Some("p-e2")),
        ];
        let b = Board::build(&beans, None, 0, &HashSet::new());
        assert_eq!(shape(&b.tree(false, None)), ["p-e1 0/1", "`p-t1 0/0"]);
    }

    #[test]
    fn focus_shows_one_subtree_and_a_cycle_shows_each_bean_once() {
        let b = Board::build(&forest(), Some("p-"), 0, &HashSet::new());
        assert_eq!(
            shape(&b.tree(true, Some("p-e1"))),
            ["p-e1 1/2", "+p-f1 0/0", "`p-f2 0/0"]
        );
        assert!(b.tree(true, Some("p-nope")).is_empty());
        assert_eq!(b.lineage("p-f1"), ["p-f1", "p-e1", "p-m1"]);

        let cycle = vec![
            child("p-a", "todo", Kind::Task, Some("p-b")),
            child("p-b", "todo", Kind::Task, Some("p-a")),
        ];
        let b = Board::build(&cycle, None, 0, &HashSet::new());
        assert_eq!(shape(&b.tree(true, None)), ["p-a 0/1", "`p-b 0/1"]);
        assert_eq!(b.lineage("p-a"), ["p-a", "p-b"]);
    }

    #[test]
    fn in_the_tree_tab_jumps_between_top_level_beans() {
        let b = Board::build(&forest(), Some("p-"), 0, &HashSet::new());
        let mut s = Selection::default();
        s.toggle_tree(&b);
        assert_eq!(s.selected.as_deref(), Some("p-m1"));
        s.apply(&b, Move::NextSection);
        assert_eq!(s.selected.as_deref(), Some("p-o1"));
        s.apply(&b, Move::PrevSection);
        assert_eq!(s.selected.as_deref(), Some("p-m1"));
        s.apply(&b, Move::Down(2));
        assert_eq!(s.selected.as_deref(), Some("p-f1"));
        s.toggle_focus(&b);
        assert_eq!(s.focus.as_deref(), Some("p-e1"), "a leaf focuses its parent's subtree");
        assert_eq!(s.selected.as_deref(), Some("p-f1"));
        s.toggle_focus(&b);
        assert_eq!(s.focus, None, "again shows all");
        s.apply(&b, Move::Last);
        s.toggle_focus(&b);
        assert_eq!(s.focus, None, "a lone root has nothing to focus");
        s.apply(&b, Move::First);
        s.toggle_focus(&b);
        s.set_filter(&b, Some(SectionKind::UpNext));
        assert!(!s.tree && s.focus.is_none(), "a status filter leaves the tree");
    }
}
