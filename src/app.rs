//! Application state and key handling. No I/O: the loop in `main` performs
//! the `Command`s this returns.

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use std::collections::{HashMap, HashSet};

use crate::board::{Board, Card, Move, Section, SectionKind, Selection};
use crate::dispatch::Outcome;
use crate::model::Bean;
use crate::source::{Project, SourceError};
use crate::team::Started;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Load {
    Loading,
    Ready,
    Failed(SourceError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Quit,
    Reload,
    /// Enter on the selected bean: start its agent or jump to it.
    Activate,
    /// `n`: select the next bean whose agent needs you and focus its tab.
    NextNeedsYou,
    /// `X` twice on a card with an agent: close it (a team's `down`).
    Close,
    /// `X` twice on a card whose team is still starting: stop the start.
    CancelStart,
}

/// A team starting in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launching {
    pub bean: String,
    pub task: String,
    pub since: i64,
    /// The user cancelled it; what it created is closed once the lead stops.
    pub cancelling: bool,
}

/// How long a footer notice stays up, in seconds.
pub const NOTICE_SECS: i64 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warn,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub tone: Tone,
    pub at: i64,
}

pub use crate::status::Agent;
use crate::status::{AgentState, RexEvent};
use crate::theme::Theme;

/// How many lines the events log keeps.
pub const EVENTS_KEPT: usize = 50;

/// What an events-log line reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Started,
    Working,
    Blocked,
    Error,
    Done,
    Idle,
    Closed,
}

/// One line of the events log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventLine {
    pub at: i64,
    pub mark: Mark,
    pub bean: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct App {
    pub project_name: String,
    pub project_path: String,
    pub prefix: Option<String>,
    pub load: Load,
    pub board: Board,
    pub selection: Selection,
    /// Epoch seconds of the last successful load or unchanged-files check.
    pub loaded_at: Option<i64>,
    /// A refresh that failed while an older board stays on screen: (message, when).
    pub refresh_error: Option<(String, i64)>,
    pub show_help: bool,
    /// Lines per page, set by the view from the last drawn body height.
    pub page: usize,
    /// First body row on screen, kept between frames by the view.
    pub scroll: usize,
    /// Bean id → its live agent tab.
    pub agents: HashMap<String, Agent>,
    /// Why the agent list could not be read from Rex, if it could not.
    pub rex_error: Option<String>,
    pub notice: Option<Notice>,
    /// The beans of the last good load, kept to rebuild the board when agents change.
    pub beans: Vec<Bean>,
    pub theme: Theme,
    /// Intro animation progress, 0.0 to 1.0, set by the loop before each draw.
    pub anim: f32,
    /// Local time offset from UTC in seconds, for the clock and the events log.
    pub tz_offset: i64,
    /// Agent happenings, newest last.
    pub events: std::collections::VecDeque<EventLine>,
    pub launching: Option<Launching>,
    /// A team whose worker is not known yet (a startup dialog): bean → session.
    pub pending_teams: HashMap<String, String>,
    /// trellis's own Rex session, once known; view changes elsewhere only
    /// matter in a team's session.
    pub own_session: Option<String>,
    /// The bean whose agent `X` was pressed for once; a second `X` closes it.
    pub close_armed: Option<String>,
    /// Beans whose team the lead will not `down` without a retrospective; the
    /// next `X X` saves a factual closing note as one, then closes.
    pub retro_needed: std::collections::HashSet<String>,
    /// Subscription usage per agent provider; `None` until first read.
    pub usage: Option<crate::usage::Usage>,
    /// Where each count tile was last drawn, so a click can filter by it.
    pub tiles: Vec<TileHit>,
    /// The panel showing the selected bean's body.
    pub detail: Detail,
    /// Where each card row was last drawn, so a click can open it.
    pub cards: Vec<CardHit>,
}

/// The detail panel: open or not, and how far its text is scrolled. It always
/// shows the selected bean, so moving the selection pages through beans.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detail {
    pub open: bool,
    pub rounds: bool,
    /// The bean `scroll` belongs to; another bean starts at the top.
    pub bean: Option<String>,
    pub scroll: usize,
    /// Text lines the panel shows at once, set by the view.
    pub page: usize,
    /// Where the panel was last drawn, so the wheel scrolls it there.
    pub area: Option<ratatui::layout::Rect>,
}

impl Detail {
    fn scroll_by(&mut self, delta: isize) {
        self.scroll = self.scroll.saturating_add_signed(delta);
    }
}

/// One drawn row of a card, in terminal cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardHit {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub bean: String,
}

/// A count tile on screen, in terminal cells: a click inside it filters the
/// board to its section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileHit {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub kind: SectionKind,
}

impl TileHit {
    pub fn contains(&self, column: u16, row: u16) -> bool {
        (self.x..self.x + self.width).contains(&column) && (self.y..self.y + self.height).contains(&row)
    }
}

impl App {
    pub fn new(project: &Project) -> Self {
        Self {
            project_name: project.name(),
            project_path: tilde(&project.root.display().to_string()),
            prefix: project.prefix.clone(),
            load: Load::Loading,
            board: Board::build(&[], None, 0, &HashSet::new()),
            selection: Selection::default(),
            loaded_at: None,
            refresh_error: None,
            show_help: false,
            page: 10,
            scroll: 0,
            agents: HashMap::new(),
            rex_error: None,
            notice: None,
            beans: Vec::new(),
            theme: Theme::rich(),
            anim: 1.0,
            tz_offset: 0,
            events: std::collections::VecDeque::new(),
            launching: None,
            pending_teams: HashMap::new(),
            own_session: None,
            close_armed: None,
            retro_needed: std::collections::HashSet::new(),
            tiles: vec![],
            usage: None,
            detail: Detail::default(),
            cards: vec![],
        }
    }

    /// An app with no project found: only the error screen and quit/retry.
    pub fn without_project(dir: &str, err: SourceError) -> Self {
        Self {
            project_name: "no project".into(),
            project_path: tilde(dir),
            prefix: None,
            load: Load::Failed(err),
            board: Board::build(&[], None, 0, &HashSet::new()),
            selection: Selection::default(),
            loaded_at: None,
            refresh_error: None,
            show_help: false,
            page: 10,
            scroll: 0,
            agents: HashMap::new(),
            rex_error: None,
            notice: None,
            beans: Vec::new(),
            theme: Theme::rich(),
            anim: 1.0,
            tz_offset: 0,
            events: std::collections::VecDeque::new(),
            launching: None,
            pending_teams: HashMap::new(),
            own_session: None,
            close_armed: None,
            retro_needed: std::collections::HashSet::new(),
            tiles: vec![],
            usage: None,
            detail: Detail::default(),
            cards: vec![],
        }
    }

    /// The bean files were checked and have not changed: the board is current.
    pub fn confirm_fresh(&mut self, now: i64) {
        if self.load == Load::Ready && self.refresh_error.is_none() {
            self.loaded_at = Some(now);
        }
    }

    pub fn apply_load(&mut self, result: Result<Vec<Bean>, SourceError>, now: i64) {
        match result {
            Ok(beans) => {
                self.beans = beans;
                self.rebuild(now);
                self.load = Load::Ready;
                self.loaded_at = Some(now);
                self.refresh_error = None;
            }
            Err(e) if self.load == Load::Ready => self.refresh_error = Some((e.to_string(), now)),
            Err(e) => self.load = Load::Failed(e),
        }
    }

    pub fn log(&mut self, at: i64, mark: Mark, bean_id: &str, text: impl Into<String>) {
        let bean = crate::board::short_id(bean_id, self.prefix.as_deref());
        self.events.push_back(EventLine {
            at,
            mark,
            bean,
            text: text.into(),
        });
        while self.events.len() > EVENTS_KEPT {
            self.events.pop_front();
        }
    }

    pub fn round(&self, bean: &str) -> Option<&crate::rounds::Round> {
        self.usage.as_ref()?.rounds.get(bean)
    }

    /// Rebuild the board from the kept beans and the agents' current status.
    pub fn rebuild(&mut self, now: i64) {
        let mut needs: HashSet<String> = self
            .agents
            .iter()
            .filter(|(_, a)| a.needs_you())
            .map(|(bean, _)| bean.clone())
            .collect();
        if let Some(snapshot) = &self.usage {
            needs.extend(
                snapshot
                    .rounds
                    .iter()
                    .filter(|(_, r)| r.needs_you)
                    .map(|(b, _)| b.clone()),
            );
        }
        self.board = Board::build(&self.beans, self.prefix.as_deref(), now, &needs);
        self.selection.reconcile(&self.board);
        if self.selection.selected.is_none() {
            self.detail.open = false;
        }
    }

    /// Apply a Rex session event. Returns true when the agent tabs should be
    /// listed again (a window or block came or went).
    pub fn on_rex_event(&mut self, event: RexEvent, now: i64) -> bool {
        let bean_of = |agents: &HashMap<String, Agent>, block: &str| {
            agents
                .iter()
                .find(|(_, a)| a.block_id == block)
                .map(|(bean, _)| bean.clone())
        };
        match event {
            RexEvent::StatusChanged { block_id, id, status } => {
                let Some(bean) = bean_of(&self.agents, &block_id) else {
                    return false;
                };
                let mut changed = None;
                if let Some(agent) = self.agents.get_mut(&bean) {
                    let before = agent.status().map(|s| s.state.clone());
                    agent.records.insert(id, status);
                    if let Some(after) = agent.status().filter(|a| Some(&a.state) != before.as_ref()) {
                        changed = Some(after.clone());
                    }
                }
                if let Some(st) = changed {
                    let (mark, word) = match st.state {
                        AgentState::Working => (Mark::Working, "working"),
                        AgentState::Blocked => (Mark::Blocked, "needs you"),
                        AgentState::Error => (Mark::Error, "failed"),
                        AgentState::Done => (Mark::Done, "done"),
                        AgentState::Idle => (Mark::Idle, "idle"),
                    };
                    let text = st
                        .msg
                        .map(|m| format!("{word} · {m}"))
                        .unwrap_or_else(|| word.to_string());
                    self.log(now, mark, &bean, text);
                }
            }
            RexEvent::StatusRemoved { block_id, ids } => {
                let Some(bean) = bean_of(&self.agents, &block_id) else {
                    return false;
                };
                if let Some(agent) = self.agents.get_mut(&bean) {
                    for id in ids {
                        agent.records.remove(&id);
                    }
                }
            }
            RexEvent::BlockClosed { block_id } => {
                if let Some(bean) = bean_of(&self.agents, &block_id) {
                    self.log(now, Mark::Closed, &bean, "tab closed");
                }
                self.agents.retain(|_, a| a.block_id != block_id);
            }
            RexEvent::ViewChanged { session } => {
                let ours = self.own_session.as_deref().is_none_or(|own| own == session);
                let a_team = self
                    .agents
                    .values()
                    .any(|a| a.session.as_deref() == Some(session.as_str()))
                    || self.pending_teams.values().any(|s| *s == session);
                return ours || a_team || self.launching.is_some();
            }
        }
        self.rebuild(now);
        false
    }

    /// Select the next bean (after the current one, wrapping) whose agent
    /// needs you; returns its agent's block to focus.
    pub fn next_needs_you(&mut self) -> Option<String> {
        let ids: Vec<String> = self
            .board
            .sections
            .iter()
            .filter(|s| s.kind == SectionKind::NeedsYou)
            .flat_map(|s| s.cards.iter().map(|c| c.id.clone()))
            .collect();
        let cur = self
            .selection
            .selected
            .as_ref()
            .and_then(|s| ids.iter().position(|i| i == s));
        let next = match cur {
            Some(i) => ids.get((i + 1) % ids.len())?,
            None => ids.first()?,
        };
        if self.selection.filter.is_some_and(|f| f != SectionKind::NeedsYou) {
            self.selection.filter = None;
        }
        self.selection.selected = Some(next.clone());
        self.agents.get(next).map(|a| a.block_id.clone())
    }

    /// Whether Enter should resume a partial team: its worker is seated and
    /// reports a ready prompt, so the brief can go now.
    pub fn resumable(&self, bean_id: &str) -> bool {
        self.pending_teams.contains_key(bean_id)
            && self
                .agents
                .get(bean_id)
                .and_then(Agent::status)
                .is_some_and(|s| s.state == crate::status::AgentState::Idle)
    }

    /// Select a bean by id, showing DONE if that is where it is. False when
    /// the board has no such card.
    pub fn select_bean(&mut self, id: &str) -> bool {
        match self.board.section_of(id) {
            Some(section) => {
                self.selection.show_done |= section == SectionKind::Done;
                if self.selection.filter.is_some_and(|f| f != section) {
                    self.selection.filter = None;
                }
                let focus = self.selection.focus.clone();
                if focus.is_some_and(|f| !self.board.lineage(id).contains(&f)) {
                    self.selection.focus = None;
                }
                self.selection.selected = Some(id.to_string());
                true
            }
            None => false,
        }
    }

    /// The selected card and the section it sits in.
    pub fn selected_card(&self) -> Option<(&Card, SectionKind)> {
        let id = self.selection.selected.as_deref()?;
        self.board
            .sections
            .iter()
            .find_map(|s: &Section| s.cards.iter().find(|c| c.id == id).map(|c| (c, s.kind)))
    }

    pub fn notify(&mut self, text: impl Into<String>, tone: Tone, now: i64) {
        self.notice = Some(Notice {
            text: text.into(),
            tone,
            at: now,
        });
    }

    /// The notice to show now, if one is fresh.
    pub fn live_notice(&self, now: i64) -> Option<&Notice> {
        self.notice.as_ref().filter(|n| now - n.at < NOTICE_SECS)
    }

    /// Replace the agent list from a Rex poll (bean id → block id).
    /// Replace the agent tabs from a Rex listing.
    pub fn set_agents(&mut self, polled: Result<HashMap<String, Agent>, String>, now: i64) {
        match polled {
            Ok(map) => {
                self.agents = map;
                self.rex_error = None;
                self.rebuild(now);
            }
            // Keep the last known agents: an unreadable Rex is unknown, not "no agents".
            Err(e) => self.rex_error = Some(e),
        }
    }

    pub fn apply_outcome(&mut self, bean_id: &str, outcome: Outcome, now: i64) {
        let short = crate::board::short_id(bean_id, self.prefix.as_deref());
        match outcome {
            Outcome::Started { block_id, warning } => {
                self.agents.insert(bean_id.to_string(), Agent::new(block_id));
                self.log(now, Mark::Started, bean_id, "agent started");
                match warning {
                    Some(w) => self.notify(w, Tone::Warn, now),
                    None => self.notify(format!("Agent started for {short} · ⏎ jumps"), Tone::Info, now),
                }
            }
            Outcome::Jumped { warning: Some(w), .. } => self.notify(w, Tone::Warn, now),
            Outcome::Jumped { .. } => self.notify(format!("Jumped to {short}'s agent."), Tone::Info, now),
            Outcome::Launch { task } => {
                self.launching = Some(Launching {
                    bean: bean_id.to_string(),
                    task,
                    since: now,
                    cancelling: false,
                });
                self.log(now, Mark::Started, bean_id, "starting a team");
                self.notify(
                    format!("Starting a team for {short}… (up to 2 min · X X cancels)"),
                    Tone::Info,
                    now,
                );
            }
            Outcome::Refused(why) => self.notify(why, Tone::Warn, now),
            Outcome::Failed(why) => self.notify(format!("Could not start or reach the agent: {why}"), Tone::Bad, now),
        }
    }

    /// The agent `X X` closes on a card: its live one, else a team that never
    /// got as far as showing its worker.
    pub fn closable(&self, bean_id: &str) -> Option<Agent> {
        self.agents.get(bean_id).cloned().or_else(|| {
            let session = self.pending_teams.get(bean_id)?;
            Some(Agent::team("", session.clone(), crate::team::task_id(bean_id)?))
        })
    }

    /// The team to close when a cancelled start comes back. None when the
    /// start was not cancelled, or created nothing.
    pub fn cancelled_start(&mut self, bean_id: &str, started: &Started) -> Option<Agent> {
        self.launching.as_ref().filter(|l| l.cancelling && l.bean == bean_id)?;
        let (task, session, block) = match started {
            Started::Ready { task, session, block } => (task, session, block.as_str()),
            Started::Partial {
                task, session, block, ..
            } => (task, session, block.as_deref().unwrap_or("")),
            Started::Failed { .. } => return None,
        };
        self.launching = None;
        // Kept until the close works, so a failed one can be tried again.
        self.pending_teams.insert(bean_id.to_string(), session.clone());
        Some(Agent::team(block, session.clone(), task.clone()))
    }

    /// A background team start finished.
    pub fn apply_started(&mut self, bean_id: &str, started: Started, now: i64) {
        let short = crate::board::short_id(bean_id, self.prefix.as_deref());
        self.launching = None;
        match started {
            Started::Ready { task, session, block } => {
                self.pending_teams.remove(bean_id);
                self.agents
                    .insert(bean_id.to_string(), Agent::team(block, session, task));
                self.log(now, Mark::Working, bean_id, "team briefed");
                self.notify(format!("Team started for {short} · ⏎ jumps to it"), Tone::Info, now);
            }
            Started::Partial {
                task,
                session,
                block,
                error,
            } => {
                // Unbriefed until Enter resumes it once the worker is ready; a brief
                // whose delivery is unconfirmed may already sit in the worker, so it
                // is never sent again: the user checks the worker's tab instead.
                if error.code() != "delivery_unconfirmed" {
                    self.pending_teams.insert(bean_id.to_string(), session.clone());
                }
                if let Some(block) = block {
                    self.agents
                        .insert(bean_id.to_string(), Agent::team(block, session, task));
                }
                self.log(
                    now,
                    Mark::Blocked,
                    bean_id,
                    format!("team needs you · {}", error.code()),
                );
                self.notify(
                    format!("{short}'s team needs you: {error} ⏎ opens it."),
                    Tone::Warn,
                    now,
                );
            }
            Started::Failed { error } => {
                self.log(now, Mark::Error, bean_id, format!("team failed · {}", error.code()));
                self.notify(format!("Could not start a team for {short}: {error}"), Tone::Bad, now);
            }
        }
        self.rebuild(now);
    }

    /// A close (a team's `down`, or a tab's close) finished.
    pub fn apply_closed(&mut self, bean_id: &str, result: Result<(), crate::dispatch::CloseError>, now: i64) {
        use crate::dispatch::CloseError;
        let short = crate::board::short_id(bean_id, self.prefix.as_deref());
        match result {
            Err(CloseError::RetroRequired(_)) => {
                self.retro_needed.insert(bean_id.to_string());
                self.log(now, Mark::Blocked, bean_id, "lead wants a retro first");
                self.notify(
                    format!("{short}'s lead wants a retrospective first. X X again saves a closing note and closes."),
                    Tone::Warn,
                    now,
                );
            }
            Ok(()) => {
                self.agents.remove(bean_id);
                self.pending_teams.remove(bean_id);
                self.retro_needed.remove(bean_id);
                self.log(now, Mark::Closed, bean_id, "closed from trellis");
                self.notify(format!("Closed {short}'s agent."), Tone::Info, now);
                self.rebuild(now);
            }
            Err(CloseError::Other(e)) => {
                self.log(now, Mark::Error, bean_id, format!("close failed · {e}"));
                self.notify(format!("Could not close {short}'s agent: {e}"), Tone::Bad, now);
            }
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Option<Command> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('c') {
            return Some(Command::Quit);
        }
        if self.show_help {
            self.show_help = false;
            return (key.code == KeyCode::Char('q')).then_some(Command::Quit);
        }
        let half = (self.page / 2).max(1);
        let armed = self.close_armed.take();
        if key.code == KeyCode::Char('R') && self.load == Load::Ready {
            self.detail.rounds = !self.detail.rounds;
            self.detail.scroll = 0;
            self.detail.bean = None;
            return None;
        }
        if self.detail.rounds {
            let page = self.detail.page.max(1) as isize;
            match key.code {
                KeyCode::Char('q') => return Some(Command::Quit),
                KeyCode::Esc | KeyCode::Char(' ' | 'o') => self.detail.rounds = false,
                KeyCode::Up | KeyCode::Char('k') => self.detail.scroll_by(-1),
                KeyCode::Down | KeyCode::Char('j') => self.detail.scroll_by(1),
                KeyCode::PageDown | KeyCode::Char('d') => self.detail.scroll_by(page),
                KeyCode::PageUp | KeyCode::Char('u') => self.detail.scroll_by(-page),
                _ => {}
            }
            return None;
        }
        if self.detail.open {
            let dhalf = (self.detail.page / 2).max(1) as isize;
            let dpage = self.detail.page.max(1) as isize;
            match key.code {
                KeyCode::Esc | KeyCode::Char(' ' | 'o') => {
                    self.detail.open = false;
                    return None;
                }
                KeyCode::Char('d') if ctrl => {
                    self.detail.scroll_by(dhalf);
                    return None;
                }
                KeyCode::Char('u') if ctrl => {
                    self.detail.scroll_by(-dhalf);
                    return None;
                }
                KeyCode::PageDown => {
                    self.detail.scroll_by(dpage);
                    return None;
                }
                KeyCode::PageUp => {
                    self.detail.scroll_by(-dpage);
                    return None;
                }
                _ => {}
            }
        }
        let mv = match key.code {
            KeyCode::Char('X') => {
                let bean = self.selection.selected.clone()?;
                if let Some(l) = self.launching.as_mut().filter(|l| l.bean == bean) {
                    if armed.as_deref() == Some(bean.as_str()) {
                        l.cancelling = true;
                        return Some(Command::CancelStart);
                    }
                    self.close_armed = (!l.cancelling).then_some(bean);
                    return None;
                }
                if !self.agents.contains_key(&bean) && !self.pending_teams.contains_key(&bean) {
                    return None;
                }
                if armed.as_deref() == Some(bean.as_str()) {
                    return Some(Command::Close);
                }
                self.close_armed = Some(bean);
                return None;
            }
            KeyCode::Char('q') => return Some(Command::Quit),
            KeyCode::Char('r') => return Some(Command::Reload),
            KeyCode::Enter => {
                return (self.load == Load::Ready && self.selection.selected.is_some()).then_some(Command::Activate);
            }
            KeyCode::Char('?') => {
                self.show_help = true;
                return None;
            }
            KeyCode::Char(' ' | 'o') => {
                self.detail.open = self.load == Load::Ready && self.selection.selected.is_some();
                return None;
            }
            KeyCode::Char('n') => return (self.load == Load::Ready).then_some(Command::NextNeedsYou),
            KeyCode::Char('z') => {
                self.selection.toggle_done(&self.board);
                return None;
            }
            KeyCode::Char(d @ '1'..='6') => {
                let kind = SectionKind::ORDER[d as usize - '1' as usize];
                self.selection.toggle_filter(&self.board, kind);
                return None;
            }
            KeyCode::Esc if self.selection.focus.is_some() => {
                self.selection.focus = None;
                self.selection.reconcile(&self.board);
                return None;
            }
            KeyCode::Char('0') | KeyCode::Esc => {
                self.selection.set_filter(&self.board, None);
                return None;
            }
            KeyCode::Char('t') => {
                self.selection.toggle_tree(&self.board);
                return None;
            }
            KeyCode::Char('f') => {
                self.selection.toggle_focus(&self.board);
                return None;
            }
            KeyCode::Char('p') => {
                let id = self.selection.selected.clone()?;
                let parent = self.board.parents.get(&id)?.clone();
                self.select_bean(&parent);
                return None;
            }
            KeyCode::Up | KeyCode::Char('k') => Move::Up(1),
            KeyCode::Down | KeyCode::Char('j') => Move::Down(1),
            KeyCode::Char('u') if ctrl => Move::Up(half),
            KeyCode::Char('d') if ctrl => Move::Down(half),
            KeyCode::PageUp => Move::Up(self.page.max(1)),
            KeyCode::PageDown => Move::Down(self.page.max(1)),
            KeyCode::Home | KeyCode::Char('g') => Move::First,
            KeyCode::End | KeyCode::Char('G') => Move::Last,
            KeyCode::Tab => Move::NextSection,
            KeyCode::BackTab => Move::PrevSection,
            _ => return None,
        };
        self.selection.apply(&self.board, mv);
        None
    }

    /// A click on a count tile filters the board to that section (again
    /// clears it); the wheel moves the selection.
    pub fn on_mouse(&mut self, ev: MouseEvent) -> Option<Command> {
        if self.detail.rounds {
            match ev.kind {
                MouseEventKind::ScrollDown => self.detail.scroll_by(3),
                MouseEventKind::ScrollUp => self.detail.scroll_by(-3),
                _ => {}
            }
            return None;
        }
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if self.show_help {
                    self.show_help = false;
                    return None;
                }
                self.close_armed = None;
                if let Some(tile) = self.tiles.iter().find(|t| t.contains(ev.column, ev.row)) {
                    let kind = tile.kind;
                    self.selection.toggle_filter(&self.board, kind);
                    return None;
                }
                // A click only selects and opens: starting a team stays on Enter.
                let hit = self
                    .cards
                    .iter()
                    .find(|c| c.y == ev.row && (c.x..c.x + c.width).contains(&ev.column))?;
                self.selection.selected = Some(hit.bean.clone());
                self.detail.open = true;
            }
            MouseEventKind::ScrollDown if self.over_detail(&ev) => self.detail.scroll_by(3),
            MouseEventKind::ScrollUp if self.over_detail(&ev) => self.detail.scroll_by(-3),
            MouseEventKind::ScrollDown => self.selection.apply(&self.board, Move::Down(1)),
            MouseEventKind::ScrollUp => self.selection.apply(&self.board, Move::Up(1)),
            _ => {}
        }
        None
    }
}

impl App {
    fn over_detail(&self, ev: &MouseEvent) -> bool {
        self.detail.open && self.detail.area.is_some_and(|a| a.contains((ev.column, ev.row).into()))
    }
}

/// Show paths under the home directory with `~`.
fn tilde(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && path.starts_with(&home) => format!("~{}", &path[home.len()..]),
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Priority, Status};
    use std::path::PathBuf;

    fn project() -> Project {
        Project {
            root: PathBuf::from("/nowhere/demo"),
            beans_dir: PathBuf::from("/nowhere/demo/.beans"),
            prefix: Some("demo-".into()),
        }
    }

    fn bean(id: &str, status: &str) -> Bean {
        Bean {
            id: id.into(),
            title: id.into(),
            status: Status::parse(status),
            kind: Kind::Task,
            priority: Priority::Normal,
            tags: vec![],
            parent_id: None,
            blocked_by: vec![],
            created_at: 0,
            updated_at: 0,
            etag: String::new(),
            body: String::new(),
            checklist: (0, 0),
        }
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn first_failure_shows_an_error_and_later_failures_keep_the_board() {
        let mut app = App::new(&project());
        app.apply_load(
            Err(SourceError::Failed {
                message: "beans: boom".into(),
            }),
            10,
        );
        assert!(matches!(app.load, Load::Failed(_)));
        app.apply_load(Ok(vec![bean("demo-a", "todo")]), 20);
        assert_eq!(app.load, Load::Ready);
        assert_eq!(app.selection.selected.as_deref(), Some("demo-a"));
        app.apply_load(
            Err(SourceError::Failed {
                message: "beans: boom".into(),
            }),
            30,
        );
        assert_eq!(app.load, Load::Ready);
        assert_eq!(app.refresh_error, Some(("beans: boom Press r to retry.".into(), 30)));
        assert_eq!(app.board.counts.up_next, 1);
        app.apply_load(Ok(vec![bean("demo-a", "todo")]), 40);
        assert_eq!(app.refresh_error, None);
    }

    #[test]
    fn keys_map_to_commands_and_moves() {
        let mut app = App::new(&project());
        app.apply_load(
            Ok(vec![
                bean("demo-a", "todo"),
                bean("demo-b", "todo"),
                bean("demo-c", "completed"),
            ]),
            0,
        );
        assert_eq!(app.on_key(key(KeyCode::Char('q'))), Some(Command::Quit));
        assert_eq!(app.on_key(key(KeyCode::Char('r'))), Some(Command::Reload));
        assert_eq!(
            app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(Command::Quit)
        );
        app.on_key(key(KeyCode::Char('j')));
        assert_eq!(app.selection.selected.as_deref(), Some("demo-b"));
        app.on_key(key(KeyCode::Char('G')));
        assert_eq!(app.selection.selected.as_deref(), Some("demo-b"), "done is hidden");
        app.on_key(key(KeyCode::Char('z')));
        app.on_key(key(KeyCode::Char('G')));
        assert_eq!(app.selection.selected.as_deref(), Some("demo-c"));
        app.on_key(key(KeyCode::Char('g')));
        assert_eq!(app.selection.selected.as_deref(), Some("demo-a"));
    }

    #[test]
    fn enter_activates_only_with_a_selected_card() {
        let mut app = App::new(&project());
        assert_eq!(app.on_key(key(KeyCode::Enter)), None, "nothing loaded yet");
        app.apply_load(Ok(vec![bean("demo-a", "todo")]), 0);
        assert_eq!(app.on_key(key(KeyCode::Enter)), Some(Command::Activate));
        let (card, section) = app.selected_card().unwrap();
        assert_eq!((card.id.as_str(), section), ("demo-a", SectionKind::UpNext));
    }

    #[test]
    fn outcomes_become_notices_and_started_agents_show_at_once() {
        let mut app = App::new(&project());
        app.apply_load(Ok(vec![bean("demo-a", "todo")]), 0);
        app.apply_outcome(
            "demo-a",
            Outcome::Started {
                block_id: "block:1".into(),
                warning: None,
            },
            100,
        );
        assert_eq!(app.agents["demo-a"], Agent::new("block:1"));
        let n = app.live_notice(100).unwrap();
        assert_eq!((n.text.as_str(), n.tone), ("Agent started for a · ⏎ jumps", Tone::Info));
        assert!(app.live_notice(100 + NOTICE_SECS).is_none(), "notices expire");
        app.apply_outcome("demo-a", Outcome::Refused("a is done; nothing to start.".into()), 200);
        assert_eq!(app.live_notice(200).unwrap().tone, Tone::Warn);
        app.apply_outcome("demo-a", Outcome::Failed("rex: down".into()), 300);
        assert_eq!(
            app.live_notice(300).unwrap().text,
            "Could not start or reach the agent: rex: down"
        );
    }

    #[test]
    fn a_failed_agent_poll_keeps_the_last_known_agents() {
        let mut app = App::new(&project());
        app.set_agents(Ok(HashMap::from([("demo-a".to_string(), Agent::new("block:1"))])), 0);
        app.set_agents(Err("rex: server not running".into()), 0);
        assert_eq!(app.agents.len(), 1);
        assert_eq!(app.rex_error.as_deref(), Some("rex: server not running"));
        app.set_agents(Ok(HashMap::new()), 0);
        assert!(app.agents.is_empty());
        assert_eq!(app.rex_error, None);
    }

    fn status(state: &str) -> crate::status::ProgramStatus {
        crate::status::ProgramStatus {
            state: crate::status::AgentState::parse(state),
            kind: Some("permission".into()),
            msg: Some("Allow edits?".into()),
            app: None,
            updated_at: 0,
        }
    }

    #[test]
    fn status_events_move_beans_into_and_out_of_needs_you() {
        let mut app = App::new(&project());
        app.apply_load(Ok(vec![bean("demo-a", "in-progress"), bean("demo-b", "todo")]), 0);
        app.set_agents(Ok(HashMap::from([("demo-a".to_string(), Agent::new("block:1"))])), 0);
        let changed = |state: &str| RexEvent::StatusChanged {
            block_id: "block:1".into(),
            id: String::new(),
            status: status(state),
        };

        assert!(!app.on_rex_event(changed("working"), 1));
        assert_eq!(app.board.counts.needs_you, 0);
        app.on_rex_event(changed("blocked"), 2);
        assert_eq!(app.board.sections[0].kind, SectionKind::NeedsYou);
        assert_eq!(app.board.sections[0].cards[0].id, "demo-a");
        app.on_rex_event(
            RexEvent::StatusRemoved {
                block_id: "block:1".into(),
                ids: vec![String::new()],
            },
            3,
        );
        assert_eq!(app.board.counts.needs_you, 0);
        assert_eq!(app.board.counts.in_progress, 1);

        let other = RexEvent::StatusChanged {
            block_id: "block:9".into(),
            id: String::new(),
            status: status("error"),
        };
        assert!(!app.on_rex_event(other, 4), "unknown blocks are ignored");
        assert_eq!(app.board.counts.needs_you, 0);

        app.on_rex_event(changed("error"), 5);
        assert_eq!(app.board.counts.needs_you, 1);
        app.on_rex_event(
            RexEvent::BlockClosed {
                block_id: "block:1".into(),
            },
            6,
        );
        assert!(app.agents.is_empty());
        assert_eq!(app.board.counts.needs_you, 0);
        assert!(
            app.on_rex_event(
                RexEvent::ViewChanged {
                    session: "session:any".into()
                },
                7
            ),
            "view changes ask for a relist"
        );
    }

    #[test]
    fn the_events_log_records_state_changes_once_and_stays_bounded() {
        let mut app = App::new(&project());
        app.apply_load(Ok(vec![bean("demo-a", "todo")]), 0);
        app.apply_outcome(
            "demo-a",
            Outcome::Started {
                block_id: "block:1".into(),
                warning: None,
            },
            10,
        );
        let changed = |state: &str| RexEvent::StatusChanged {
            block_id: "block:1".into(),
            id: String::new(),
            status: status(state),
        };
        app.on_rex_event(changed("working"), 11);
        app.on_rex_event(changed("working"), 12);
        app.on_rex_event(changed("blocked"), 13);
        app.on_rex_event(
            RexEvent::BlockClosed {
                block_id: "block:1".into(),
            },
            14,
        );
        let log: Vec<(i64, Mark, &str)> = app.events.iter().map(|e| (e.at, e.mark, e.text.as_str())).collect();
        assert_eq!(
            log,
            [
                (10, Mark::Started, "agent started"),
                (11, Mark::Working, "working · Allow edits?"),
                (13, Mark::Blocked, "needs you · Allow edits?"),
                (14, Mark::Closed, "tab closed"),
            ]
        );
        assert_eq!(app.events[0].bean, "a");
        for i in 0..(EVENTS_KEPT + 5) {
            app.log(i as i64, Mark::Idle, "demo-a", "x");
        }
        assert_eq!(app.events.len(), EVENTS_KEPT);
    }

    #[test]
    fn n_cycles_through_agents_that_need_you() {
        let mut app = App::new(&project());
        app.apply_load(
            Ok(vec![
                bean("demo-a", "todo"),
                bean("demo-b", "todo"),
                bean("demo-c", "todo"),
            ]),
            0,
        );
        assert_eq!(app.next_needs_you(), None);
        let mut blocked = Agent::new("block:a");
        blocked.records.insert(String::new(), status("blocked"));
        let mut failed = Agent::new("block:c");
        failed.records.insert(String::new(), status("error"));
        app.set_agents(
            Ok(HashMap::from([
                ("demo-a".to_string(), blocked),
                ("demo-c".to_string(), failed),
            ])),
            0,
        );
        assert_eq!(app.on_key(key(KeyCode::Char('n'))), Some(Command::NextNeedsYou));
        // The selection starts on demo-a, itself waiting, so n moves past it.
        assert_eq!(app.selection.selected.as_deref(), Some("demo-a"));
        assert_eq!(app.next_needs_you().as_deref(), Some("block:c"));
        assert_eq!(app.selection.selected.as_deref(), Some("demo-c"));
        assert_eq!(app.next_needs_you().as_deref(), Some("block:a"), "wraps around");
        app.selection.selected = Some("demo-b".into());
        assert_eq!(
            app.next_needs_you().as_deref(),
            Some("block:a"),
            "from elsewhere, the first one"
        );
    }

    #[test]
    fn team_results_seat_agents_or_leave_them_needing_you() {
        use crate::team::{Started, TeamError};
        let mut app = App::new(&project());
        app.apply_load(
            Ok(vec![
                bean("demo-a", "todo"),
                bean("demo-b", "todo"),
                bean("demo-c", "todo"),
            ]),
            0,
        );
        app.apply_outcome(
            "demo-a",
            Outcome::Launch {
                task: "tr-demo-a".into(),
            },
            1,
        );
        assert_eq!(app.launching.as_ref().map(|l| l.task.as_str()), Some("tr-demo-a"));

        let ready = Started::Ready {
            task: "tr-demo-a".into(),
            session: "session:t".into(),
            block: "block:w".into(),
        };
        app.apply_started("demo-a", ready, 2);
        assert_eq!(app.launching, None);
        assert_eq!(app.agents["demo-a"], Agent::team("block:w", "session:t", "tr-demo-a"));

        let not_ready = TeamError::Failed {
            code: "not_ready".into(),
            message: "answer the dialog".into(),
        };
        let partial = Started::Partial {
            task: "tr-demo-b".into(),
            session: "session:u".into(),
            block: None,
            error: not_ready,
        };
        app.apply_started("demo-b", partial, 3);
        assert_eq!(app.pending_teams["demo-b"], "session:u");
        assert!(!app.resumable("demo-b"), "no worker seen yet");
        let mut seated = Agent::team("block:v", "session:u", "tr-demo-b");
        seated.records.insert(String::new(), status("idle"));
        app.agents.insert("demo-b".into(), seated);
        assert!(app.resumable("demo-b"), "a ready worker can take the brief now");
        assert_eq!(app.live_notice(3).unwrap().tone, Tone::Warn);

        let unconfirmed = Started::Partial {
            task: "tr-demo-c".into(),
            session: "session:w".into(),
            block: Some("block:x".into()),
            error: TeamError::Failed {
                code: "delivery_unconfirmed".into(),
                message: "check the tab".into(),
            },
        };
        app.apply_started("demo-c", unconfirmed, 4);
        assert!(
            !app.pending_teams.contains_key("demo-c"),
            "an unconfirmed brief is never resent"
        );
        assert!(app.agents.contains_key("demo-c"), "Enter jumps to the worker instead");
        app.agents.remove("demo-c");

        let failed = Started::Failed {
            error: TeamError::NotInstalled { bin: "/x".into() },
        };
        app.apply_started("demo-c", failed, 4);
        assert!(!app.agents.contains_key("demo-c"));
        assert_eq!(app.live_notice(4).unwrap().tone, Tone::Bad);
        assert_eq!(app.events.back().unwrap().mark, Mark::Error);
    }

    #[test]
    fn x_twice_closes_and_anything_between_disarms() {
        let mut app = App::new(&project());
        app.apply_load(Ok(vec![bean("demo-a", "todo"), bean("demo-b", "todo")]), 0);
        assert_eq!(app.on_key(key(KeyCode::Char('X'))), None, "no agent, nothing to close");
        assert_eq!(app.close_armed, None);
        app.set_agents(Ok(HashMap::from([("demo-a".to_string(), Agent::new("block:1"))])), 0);
        assert_eq!(app.on_key(key(KeyCode::Char('X'))), None);
        assert_eq!(app.close_armed.as_deref(), Some("demo-a"));
        app.on_key(key(KeyCode::Char('j')));
        app.on_key(key(KeyCode::Char('k')));
        assert_eq!(app.on_key(key(KeyCode::Char('X'))), None, "a move disarmed it");
        assert_eq!(app.on_key(key(KeyCode::Char('X'))), Some(Command::Close));
        app.apply_closed(
            "demo-a",
            Err(crate::dispatch::CloseError::RetroRequired("write one".into())),
            5,
        );
        assert!(app.retro_needed.contains("demo-a"));
        assert_eq!(app.events.back().unwrap().mark, Mark::Blocked);
        app.apply_closed("demo-a", Ok(()), 6);
        assert!(!app.retro_needed.contains("demo-a"));
        assert!(app.agents.is_empty());
    }

    #[test]
    fn x_twice_on_a_starting_team_cancels_it_and_keeps_what_is_left_to_close() {
        use crate::team::{Started, TeamError};
        let mut app = App::new(&project());
        app.apply_load(Ok(vec![bean("demo-a", "todo")]), 0);
        let launch = |app: &mut App| {
            let task = "tr-demo-a".to_string();
            app.apply_outcome("demo-a", Outcome::Launch { task }, 1);
        };
        let partial = || Started::Partial {
            task: "tr-demo-a".into(),
            session: "session:t".into(),
            block: None,
            error: TeamError::Failed {
                code: "cancelled".into(),
                message: "the start was cancelled".into(),
            },
        };
        launch(&mut app);
        assert_eq!(app.cancelled_start("demo-a", &partial()), None, "nobody cancelled it");
        assert_eq!(app.on_key(key(KeyCode::Char('X'))), None);
        assert_eq!(app.close_armed.as_deref(), Some("demo-a"));
        assert_eq!(app.on_key(key(KeyCode::Char('X'))), Some(Command::CancelStart));
        assert_eq!(app.on_key(key(KeyCode::Char('X'))), None, "already cancelling");
        assert_eq!(app.close_armed, None);
        let left = Agent::team("", "session:t", "tr-demo-a");
        assert_eq!(app.cancelled_start("demo-a", &partial()), Some(left.clone()));
        assert_eq!(app.launching, None);
        assert_eq!(app.closable("demo-a"), Some(left), "a failed close can be tried again");
        app.apply_closed("demo-a", Ok(()), 2);
        assert_eq!(app.closable("demo-a"), None);

        // The start won the race: the briefed team is closed all the same.
        launch(&mut app);
        app.launching.as_mut().unwrap().cancelling = true;
        let ready = Started::Ready {
            task: "tr-demo-a".into(),
            session: "session:t".into(),
            block: "block:w".into(),
        };
        assert_eq!(
            app.cancelled_start("demo-a", &ready),
            Some(Agent::team("block:w", "session:t", "tr-demo-a"))
        );
    }

    #[test]
    fn view_changes_matter_only_in_our_session_and_teams() {
        let mut app = App::new(&project());
        app.own_session = Some("session:own".into());
        let view = |s: &str| RexEvent::ViewChanged { session: s.into() };
        assert!(app.on_rex_event(view("session:own"), 0));
        assert!(!app.on_rex_event(view("session:elsewhere"), 0));
        app.agents
            .insert("demo-a".into(), Agent::team("block:w", "session:t", "tr-demo-a"));
        assert!(app.on_rex_event(view("session:t"), 0));
    }

    #[test]
    fn select_bean_picks_a_card_and_opens_done_for_it() {
        let mut app = App::new(&project());
        app.apply_load(Ok(vec![bean("demo-a", "todo"), bean("demo-b", "completed")]), 0);
        assert!(app.select_bean("demo-b"));
        assert!(app.selection.show_done);
        assert_eq!(app.selected_card().map(|(c, _)| c.id.as_str()), Some("demo-b"));
        assert!(!app.select_bean("demo-zz"));
        assert_eq!(app.selection.selected.as_deref(), Some("demo-b"));
    }

    #[test]
    fn help_overlay_swallows_the_next_key_except_quit() {
        let mut app = App::new(&project());
        app.on_key(key(KeyCode::Char('?')));
        assert!(app.show_help);
        assert_eq!(app.on_key(key(KeyCode::Char('r'))), None);
        assert!(!app.show_help);
        app.on_key(key(KeyCode::Char('?')));
        assert_eq!(app.on_key(key(KeyCode::Char('q'))), Some(Command::Quit));
    }
}
