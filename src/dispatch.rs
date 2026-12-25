//! Starting agent work from a bean, and finding it again. The record of
//! which tab works on which bean is the Rex block label `trellis:<bean id>`
//! (ADR 0003): no state file, and a tab that exits drops out by itself.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::board::{Card, SectionKind};
use crate::model::Kind;
use crate::rex::{Rex, TabSpec};
use crate::status::Agent;
use crate::team::{ROLE, TeamLead, bean_of_task, project_refusal, task_id};

pub const LABEL_PREFIX: &str = "trellis:";

/// Agents run on subscriptions, never API keys: these are removed from the
/// environment of every program trellis launches.
pub const STRIPPED_KEYS: [&str; 6] = [
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "XAI_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_AI_API_KEY",
];

pub fn label_for(bean_id: &str) -> String {
    format!("{LABEL_PREFIX}{bean_id}")
}

/// The program an agent tab runs, before the bean id and title are appended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProgram {
    pub argv: Vec<String>,
}

impl AgentProgram {
    /// The fake agent that ships with trellis (scripts/fake-agent.sh).
    pub fn fake() -> Self {
        let script = fake_agent_path(
            std::env::current_exe().ok().as_deref(),
            Path::new(env!("CARGO_MANIFEST_DIR")),
        );
        Self {
            argv: vec![script.to_string_lossy().into_owned()],
        }
    }
}

/// Where the fake agent is: `share/trellis/fake-agent.sh` beside an installed
/// binary's `bin`, else the source tree trellis was built from.
pub fn fake_agent_path(exe: Option<&Path>, source: &Path) -> PathBuf {
    let installed = exe
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(|prefix| prefix.join("share/trellis/fake-agent.sh"));
    match installed {
        Some(path) if path.is_file() => path,
        _ => source.join("scripts/fake-agent.sh"),
    }
}

/// Full argv for a tab: `env -u KEY…` around the agent program.
pub fn launch_argv(program: &AgentProgram, bean_id: &str, title: &str) -> Vec<String> {
    let mut argv = vec!["env".to_string()];
    for key in STRIPPED_KEYS {
        argv.push("-u".into());
        argv.push(key.into());
    }
    argv.extend(program.argv.iter().cloned());
    argv.push(bean_id.into());
    argv.push(title.into());
    argv
}

/// Why Enter does not start work on a card, if it doesn't.
pub fn refusal(card: &Card, section: SectionKind) -> Option<String> {
    match section {
        SectionKind::Done => Some(format!("{} is done; nothing to start.", card.short_id)),
        SectionKind::Draft => Some(format!(
            "{} is a draft; move it to todo before starting work.",
            card.short_id
        )),
        SectionKind::Blocked => Some(format!(
            "{} is blocked by {}; finish that first.",
            card.short_id,
            card.blocker.as_deref().unwrap_or("another bean")
        )),
        _ if matches!(card.kind, Kind::Milestone | Kind::Epic) => {
            let article = if card.kind == Kind::Epic { "an" } else { "a" };
            Some(format!(
                "{} is {article} {}; start work on one of its beans instead.",
                card.short_id,
                card.kind.label()
            ))
        }
        _ => None,
    }
}

/// Why an agent could not be closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseError {
    /// The lead wants a retrospective before `down`.
    RetroRequired(String),
    Other(String),
}

impl std::fmt::Display for CloseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RetroRequired(m) | Self::Other(m) => f.write_str(m),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Started {
        block_id: String,
        warning: Option<String>,
    },
    /// Focused the agent; `warning` when the app could not be switched to it.
    Jumped {
        block_id: String,
        warning: Option<String>,
    },
    /// Start a team for the bean in the background (`team::start`).
    Launch {
        task: String,
    },
    Refused(String),
    Failed(String),
}

/// Team mode: Enter starts a team through the team lead instead of a tab.
#[derive(Clone)]
pub struct TeamCfg {
    pub lead: Arc<dyn TeamLead>,
    /// The agent the developer seat runs, such as `claude`.
    pub agent: String,
    /// Where briefs are written before `assign`.
    pub brief_dir: PathBuf,
}

pub struct Dispatcher<R: Rex> {
    pub rex: R,
    pub program: AgentProgram,
    pub cwd: PathBuf,
    pub team: Option<TeamCfg>,
    /// Task → (session, block) from `up` and `spawn`, until `status` reports blocks.
    pub seated: RefCell<HashMap<String, (String, String)>>,
}

impl<R: Rex> Dispatcher<R> {
    pub fn new(rex: R, program: AgentProgram, cwd: PathBuf, team: Option<TeamCfg>) -> Self {
        Self {
            rex,
            program,
            cwd,
            team,
            seated: RefCell::new(HashMap::new()),
        }
    }

    /// Bean id → block id for every live agent tab in trellis's own session.
    pub fn agents(&self) -> Result<HashMap<String, String>, String> {
        let blocks = self.rex.list_blocks().map_err(|e| e.to_string())?;
        Ok(blocks
            .into_iter()
            .filter_map(|b| {
                b.label
                    .strip_prefix(LABEL_PREFIX)
                    .map(|id| (id.to_string(), b.block_id.clone()))
            })
            .collect())
    }

    /// The live developer worker of each trellis team: the block from
    /// `status` when it reports one, else the one `spawn` returned, else the
    /// worker label the team lead sets. A worker whose block is gone is skipped.
    fn team_agents(&self) -> HashMap<String, Agent> {
        let Some(team) = &self.team else { return HashMap::new() };
        let mut out = HashMap::new();
        // The lead's state layout is private: tasks seated in this run count
        // even when its home does not list them.
        let mut tasks = team.lead.tasks();
        for task in self.seated.borrow().keys() {
            if !tasks.contains(task) {
                tasks.push(task.clone());
            }
        }
        for task in tasks {
            let Some(bean) = bean_of_task(&task) else { continue };
            let status = match team.lead.status(&task) {
                Ok(status) => status,
                // A lead that timed out once would time out again for every
                // other task; this refresh stops asking.
                Err(e) if e.code() == "timeout" => break,
                Err(_) => continue,
            };
            let Some(worker) = status.workers.get(ROLE) else {
                continue;
            };
            let Ok(blocks) = self.rex.list_blocks_in(Some(&status.session)) else {
                continue;
            };
            let seated = self
                .seated
                .borrow()
                .get(&task)
                .filter(|(s, _)| *s == status.session)
                .map(|(_, b)| b.clone());
            let label = format!("{task}-{ROLE}");
            let block = worker
                .block
                .clone()
                .or(seated)
                .or_else(|| blocks.iter().find(|b| b.label == label).map(|b| b.block_id.clone()));
            let Some(block) = block.filter(|b| blocks.iter().any(|x| &x.block_id == b)) else {
                continue;
            };
            let records = self
                .rex
                .program_status(Some(&status.session), &block)
                .unwrap_or_default();
            let agent = Agent {
                block_id: block,
                records,
                session: Some(status.session.clone()),
                task: Some(task.clone()),
            };
            out.insert(bean.to_string(), agent);
        }
        out
    }

    /// Every live agent, tabs and team workers, with its current status. An
    /// agent whose status cannot be read is kept with no records (unknown, not idle).
    pub fn agent_tabs(&self) -> Result<HashMap<String, Agent>, String> {
        let mut out: HashMap<String, Agent> = self
            .agents()?
            .into_iter()
            .map(|(bean, block_id)| {
                let records = self.rex.program_status(None, &block_id).unwrap_or_default();
                (
                    bean,
                    Agent {
                        block_id,
                        records,
                        ..Default::default()
                    },
                )
            })
            .collect();
        out.extend(self.team_agents());
        Ok(out)
    }

    /// Remember a team worker `spawn` seated, until `status` reports its block.
    pub fn remember(&self, task: &str, session: &str, block: &str) {
        self.seated
            .borrow_mut()
            .insert(task.to_string(), (session.to_string(), block.to_string()));
    }

    /// Focus an agent, switching the app to its session when it is a team's.
    pub fn jump(&self, agent: &Agent) -> Outcome {
        if let Err(e) = self.rex.focus(agent.session.as_deref(), &agent.block_id) {
            return Outcome::Failed(e.to_string());
        }
        let warning = agent
            .session
            .as_deref()
            .and_then(|s| self.rex.show_session(s).err())
            .map(|e| format!("Focused the team's tab, but could not switch the app to it: {e}"));
        Outcome::Jumped {
            block_id: agent.block_id.clone(),
            warning,
        }
    }

    /// Show a team's session when its worker is not known yet (a startup dialog).
    pub fn show_team(&self, session: &str) -> Result<(), String> {
        self.rex.show_session(session).map_err(|e| e.to_string())
    }

    /// Close an agent. A team: `down` (its writer worktree stays), then its
    /// Rex session, which the lead leaves open. A tab: close its block.
    pub fn close(&self, agent: &Agent) -> Result<(), CloseError> {
        match (&agent.task, &self.team) {
            (Some(task), Some(team)) => {
                let down = team.lead.down(task).map_err(|e| match e.code() {
                    "retro_required" => CloseError::RetroRequired(e.to_string()),
                    _ => CloseError::Other(e.to_string()),
                })?;
                // The lead leaves the session open; it is ours to close once no
                // worker is left in it. Its id comes from `down`, else the card.
                if let Some(n @ 1..) = down.workers_left {
                    return Err(CloseError::Other(format!(
                        "the lead still holds {n} worker(s) of {task}; its session stays open. Run down again."
                    )));
                }
                let session = down.session.or_else(|| agent.session.clone());
                match session.as_deref().filter(|s| !s.is_empty()) {
                    Some(session) => self
                        .rex
                        .destroy_session(session)
                        .map_err(|e| CloseError::Other(format!("the team is down, but its session stays open: {e}"))),
                    None => Ok(()),
                }
            }
            (Some(task), None) => Err(CloseError::Other(format!("{task} is a team, but team mode is off"))),
            (None, _) => self
                .rex
                .close(&agent.block_id)
                .map_err(|e| CloseError::Other(e.to_string())),
        }
    }

    /// Close a team the lead will not `down` without a retrospective: save
    /// `note` as its retro first. Only after the operator asked twice.
    pub fn close_with_retro(&self, agent: &Agent, note: &str) -> Result<(), CloseError> {
        let (Some(task), Some(team)) = (&agent.task, &self.team) else {
            return self.close(agent);
        };
        let path = team.brief_dir.join(format!("{task}-retro.md"));
        std::fs::create_dir_all(&team.brief_dir)
            .and_then(|_| std::fs::write(&path, note))
            .map_err(|e| CloseError::Other(format!("could not write the retrospective {}: {e}", path.display())))?;
        team.lead
            .retro(task, &path)
            .map_err(|e| CloseError::Other(e.to_string()))?;
        self.close(agent)
    }

    /// Enter on a card: jump to its agent if one runs, otherwise start one.
    /// The lookup is live, so an agent that exited is simply started again.
    /// `launching` holds while a team is starting in the background.
    pub fn activate(&self, card: &Card, section: SectionKind, launching: bool) -> Outcome {
        let agents = match self.agent_tabs() {
            Ok(a) => a,
            Err(e) => return Outcome::Failed(e),
        };
        if let Some(agent) = agents.get(&card.id) {
            return self.jump(agent);
        }
        if launching {
            return Outcome::Refused("A team is still starting; Enter again once it shows on its card.".into());
        }
        if let Some(why) = refusal(card, section) {
            return Outcome::Refused(why);
        }
        if self.team.is_some() {
            if let Some(why) = project_refusal(&self.cwd) {
                return Outcome::Refused(why);
            }
            if let Some((bean, _)) = agents.iter().find(|(_, a)| a.task.is_some()) {
                let short = bean.rsplit('-').next().unwrap_or(bean);
                return Outcome::Refused(format!(
                    "One team at a time: close {short}'s team first (X on its card)."
                ));
            }
            return match task_id(&card.id) {
                Some(task) => Outcome::Launch { task },
                None => Outcome::Refused(format!(
                    "{} does not fit a team task name ([a-z0-9-], 28 characters).",
                    card.id
                )),
            };
        }
        let spec = TabSpec {
            label: label_for(&card.id),
            window_label: format!("{} {}", card.short_id, card.title),
            cwd: self.cwd.clone(),
            argv: launch_argv(&self.program, &card.id, &card.title),
        };
        match self.rex.open_tab(&spec) {
            Ok(opened) => Outcome::Started {
                block_id: opened.block_id,
                warning: opened.warning,
            },
            Err(e) => Outcome::Failed(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Priority;
    use crate::rex::{BlockInfo, Opened, RexError};
    use crate::status::{Records, parse_program_status};
    use crate::team::DownOut;
    use crate::team::{SpawnOut, StatusOut, Stop, TeamError, UpOut, WorkerOut};
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::sync::Mutex;

    fn block(id: &str, label: &str) -> BlockInfo {
        BlockInfo {
            block_id: id.into(),
            label: label.into(),
            window_id: None,
        }
    }

    /// Stands in for the rex CLI (a process boundary): sessions of blocks in memory.
    #[derive(Default)]
    struct FakeRex {
        blocks: RefCell<Vec<BlockInfo>>,
        /// Other sessions' blocks, by session id.
        sessions: RefCell<HashMap<String, Vec<BlockInfo>>>,
        opened: RefCell<Vec<TabSpec>>,
        focused: RefCell<Vec<(Option<String>, String)>>,
        shown: RefCell<Vec<String>>,
        closed: RefCell<Vec<String>>,
        statuses: RefCell<HashMap<String, Records>>,
        destroyed: RefCell<Vec<String>>,
        down: bool,
        no_switch: bool,
    }

    impl Rex for FakeRex {
        fn list_blocks_in(&self, session: Option<&str>) -> Result<Vec<BlockInfo>, RexError> {
            if self.down {
                return Err(RexError::Failed {
                    message: "server not running".into(),
                });
            }
            Ok(match session {
                None => self.blocks.borrow().clone(),
                Some(s) => self.sessions.borrow().get(s).cloned().unwrap_or_default(),
            })
        }
        fn open_tab(&self, spec: &TabSpec) -> Result<Opened, RexError> {
            let id = format!("block:{}", self.opened.borrow().len() + 1);
            self.opened.borrow_mut().push(spec.clone());
            self.blocks.borrow_mut().push(block(&id, &spec.label));
            Ok(Opened {
                block_id: id,
                warning: None,
            })
        }
        fn focus(&self, session: Option<&str>, block_id: &str) -> Result<(), RexError> {
            self.focused
                .borrow_mut()
                .push((session.map(String::from), block_id.into()));
            Ok(())
        }
        fn show_session(&self, session_id: &str) -> Result<(), RexError> {
            if self.no_switch {
                return Err(RexError::Failed {
                    message: "no app on this session can switch sessions".into(),
                });
            }
            self.shown.borrow_mut().push(session_id.into());
            Ok(())
        }
        fn program_status(&self, _session: Option<&str>, block_id: &str) -> Result<Records, RexError> {
            self.statuses
                .borrow()
                .get(block_id)
                .cloned()
                .ok_or_else(|| RexError::Failed {
                    message: "no such block".into(),
                })
        }
        fn close(&self, block_id: &str) -> Result<(), RexError> {
            self.closed.borrow_mut().push(block_id.into());
            Ok(())
        }
        fn destroy_session(&self, session_id: &str) -> Result<(), RexError> {
            self.destroyed.borrow_mut().push(session_id.into());
            Ok(())
        }
    }

    /// Stands in for the rex-team CLI (a process boundary).
    #[derive(Default)]
    struct FakeLead {
        status: Mutex<BTreeMap<String, StatusOut>>,
        downed: Mutex<Vec<String>>,
        /// Like the released lead: `down` refuses until a retro is saved.
        wants_retro: Mutex<bool>,
        /// What `down` answers; the default is a lead before 2.6.0.
        down_out: Mutex<DownOut>,
        retros: Mutex<Vec<(String, String)>>,
        /// Tasks whose `status` times out, like a hung lead.
        hung: Mutex<Vec<String>>,
        /// Every task `status` was asked about, in order.
        asked: Mutex<Vec<String>>,
    }

    impl TeamLead for FakeLead {
        fn up(&self, _task: &str, _repo: &Path) -> Result<UpOut, TeamError> {
            unreachable!("activate never starts a team itself")
        }
        fn spawn(&self, _task: &str, _role: &str, _agent: &str, _stop: &Stop) -> Result<SpawnOut, TeamError> {
            unreachable!()
        }
        fn assign(&self, _task: &str, _role: &str, _brief: &Path, _stop: &Stop) -> Result<(), TeamError> {
            unreachable!()
        }
        fn status(&self, task: &str) -> Result<StatusOut, TeamError> {
            self.asked.lock().unwrap().push(task.into());
            if self.hung.lock().unwrap().iter().any(|t| t == task) {
                return Err(TeamError::Failed {
                    code: "timeout".into(),
                    message: format!("status for {task} gave no answer"),
                });
            }
            self.status.lock().unwrap().get(task).cloned().ok_or(TeamError::Failed {
                code: "no_task".into(),
                message: task.into(),
            })
        }
        fn down(&self, task: &str) -> Result<DownOut, TeamError> {
            if *self.wants_retro.lock().unwrap() {
                return Err(TeamError::Failed {
                    code: "retro_required".into(),
                    message: "write one".into(),
                });
            }
            self.downed.lock().unwrap().push(task.into());
            Ok(self.down_out.lock().unwrap().clone())
        }
        fn retro(&self, task: &str, note: &Path) -> Result<(), TeamError> {
            self.retros
                .lock()
                .unwrap()
                .push((task.into(), std::fs::read_to_string(note).unwrap()));
            *self.wants_retro.lock().unwrap() = false;
            Ok(())
        }
        fn tasks(&self) -> Vec<String> {
            let mut t: Vec<String> = self.status.lock().unwrap().keys().cloned().collect();
            t.push("lead-cutover".into());
            t
        }
    }

    fn card(id: &str, kind: Kind) -> Card {
        Card {
            id: id.into(),
            short_id: id.rsplit('-').next().unwrap().into(),
            title: "Do the thing".into(),
            kind,
            priority: Priority::Normal,
            blocker: None,
            parent: None,
            age: "1d".into(),
            odd_status: None,
            milestone: None,
            checklist: None,
        }
    }

    fn dispatcher(rex: FakeRex) -> Dispatcher<FakeRex> {
        Dispatcher::new(
            rex,
            AgentProgram {
                argv: vec!["/x/fake-agent.sh".into()],
            },
            "/proj".into(),
            None,
        )
    }

    fn worker(block: Option<&str>) -> BTreeMap<String, WorkerOut> {
        BTreeMap::from([(
            "dev".to_string(),
            WorkerOut {
                state: Some("working".into()),
                block: block.map(String::from),
            },
        )])
    }

    fn team_dispatcher(rex: FakeRex, lead: Arc<FakeLead>, cwd: &Path) -> Dispatcher<FakeRex> {
        let cfg = TeamCfg {
            lead,
            agent: "claude".into(),
            brief_dir: cwd.join("briefs"),
        };
        Dispatcher::new(rex, AgentProgram::fake(), cwd.to_path_buf(), Some(cfg))
    }

    fn git_project(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("trellis-dispatch-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let init = std::process::Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["init", "-q"])
            .status()
            .unwrap();
        assert!(init.success());
        dir
    }

    #[test]
    fn launch_argv_strips_every_api_key() {
        let argv = launch_argv(
            &AgentProgram {
                argv: vec!["agent".into(), "--flag".into()],
            },
            "demo-a1",
            "Title here",
        );
        assert_eq!(
            argv,
            [
                "env",
                "-u",
                "ANTHROPIC_API_KEY",
                "-u",
                "OPENAI_API_KEY",
                "-u",
                "XAI_API_KEY",
                "-u",
                "GEMINI_API_KEY",
                "-u",
                "GOOGLE_API_KEY",
                "-u",
                "GOOGLE_AI_API_KEY",
                "agent",
                "--flag",
                "demo-a1",
                "Title here"
            ]
        );
    }

    #[test]
    fn enter_starts_a_labelled_tab_then_jumps_to_it() {
        let d = dispatcher(FakeRex::default());
        let c = card("demo-a1", Kind::Task);
        let first = d.activate(&c, SectionKind::UpNext, false);
        assert_eq!(
            first,
            Outcome::Started {
                block_id: "block:1".into(),
                warning: None
            }
        );
        let spec = d.rex.opened.borrow()[0].clone();
        assert_eq!(spec.label, "trellis:demo-a1");
        assert_eq!(spec.window_label, "a1 Do the thing");
        assert_eq!(spec.cwd, PathBuf::from("/proj"));
        assert_eq!(
            &spec.argv[spec.argv.len() - 3..],
            ["/x/fake-agent.sh", "demo-a1", "Do the thing"]
        );

        let second = d.activate(&c, SectionKind::UpNext, false);
        assert_eq!(
            second,
            Outcome::Jumped {
                block_id: "block:1".into(),
                warning: None
            }
        );
        assert_eq!(d.rex.opened.borrow().len(), 1, "no second tab");
        assert_eq!(*d.rex.focused.borrow(), [(None, "block:1".to_string())]);
        assert!(
            d.rex.shown.borrow().is_empty(),
            "a tab in our own session needs no switch"
        );
    }

    #[test]
    fn a_tab_that_exited_is_started_again() {
        let d = dispatcher(FakeRex::default());
        let c = card("demo-a1", Kind::Task);
        d.activate(&c, SectionKind::InProgress, false);
        d.rex.blocks.borrow_mut().clear();
        assert_eq!(
            d.activate(&c, SectionKind::InProgress, false),
            Outcome::Started {
                block_id: "block:2".into(),
                warning: None
            }
        );
    }

    #[test]
    fn done_draft_blocked_and_container_cards_are_refused() {
        let d = dispatcher(FakeRex::default());
        let mut blocked = card("demo-b2", Kind::Task);
        blocked.blocker = Some("c3".into());
        let cases = [
            (
                card("demo-a1", Kind::Task),
                SectionKind::Done,
                "a1 is done; nothing to start.",
            ),
            (
                card("demo-a1", Kind::Task),
                SectionKind::Draft,
                "a1 is a draft; move it to todo before starting work.",
            ),
            (blocked, SectionKind::Blocked, "b2 is blocked by c3; finish that first."),
            (
                card("demo-e1", Kind::Epic),
                SectionKind::UpNext,
                "e1 is an epic; start work on one of its beans instead.",
            ),
        ];
        for (c, section, why) in cases {
            assert_eq!(d.activate(&c, section, false), Outcome::Refused(why.into()));
        }
        assert!(d.rex.opened.borrow().is_empty());
    }

    #[test]
    fn a_refused_card_with_a_live_agent_still_jumps() {
        let rex = FakeRex::default();
        rex.blocks.borrow_mut().push(block("block:7", "trellis:demo-a1"));
        let d = dispatcher(rex);
        assert_eq!(
            d.activate(&card("demo-a1", Kind::Task), SectionKind::Done, false),
            Outcome::Jumped {
                block_id: "block:7".into(),
                warning: None
            }
        );
    }

    #[test]
    fn agent_tabs_carry_status_and_unreadable_status_is_empty() {
        let rex = FakeRex::default();
        rex.blocks
            .borrow_mut()
            .extend([block("block:1", "trellis:demo-a1"), block("block:2", "trellis:demo-b2")]);
        let recorded = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/rex/program_status_blocked.json"
        ))
        .unwrap();
        rex.statuses
            .borrow_mut()
            .insert("block:1".into(), parse_program_status(&recorded).unwrap());
        let tabs = dispatcher(rex).agent_tabs().unwrap();
        assert!(tabs["demo-a1"].needs_you());
        assert_eq!(tabs["demo-a1"].status().unwrap().kind.as_deref(), Some("permission"));
        assert_eq!(tabs["demo-b2"], Agent::new("block:2"));
    }

    #[test]
    fn agents_map_only_trellis_labels_and_rex_failures_surface() {
        let rex = FakeRex::default();
        rex.blocks
            .borrow_mut()
            .extend([block("block:1", "shell"), block("block:2", "trellis:demo-z9")]);
        let d = dispatcher(rex);
        assert_eq!(
            d.agents().unwrap(),
            HashMap::from([("demo-z9".to_string(), "block:2".to_string())])
        );

        let d = dispatcher(FakeRex {
            down: true,
            ..Default::default()
        });
        assert_eq!(
            d.activate(&card("demo-a1", Kind::Task), SectionKind::UpNext, false),
            Outcome::Failed("rex: server not running".into())
        );
    }

    #[test]
    fn the_fake_agent_comes_from_share_beside_an_installed_binary() {
        let prefix = std::env::temp_dir().join(format!("trellis-prefix-{}", std::process::id()));
        let exe = prefix.join("bin/trellis");
        let source = Path::new("/src/trellis");
        assert_eq!(
            fake_agent_path(Some(&exe), source),
            source.join("scripts/fake-agent.sh")
        );
        std::fs::create_dir_all(prefix.join("share/trellis")).unwrap();
        std::fs::write(prefix.join("share/trellis/fake-agent.sh"), "").unwrap();
        let found = fake_agent_path(Some(&exe), source);
        std::fs::remove_dir_all(&prefix).unwrap();
        assert_eq!(found, prefix.join("share/trellis/fake-agent.sh"));
        assert_eq!(fake_agent_path(None, source), source.join("scripts/fake-agent.sh"));
    }

    #[test]
    fn team_mode_launches_only_in_git_projects() {
        let lead = Arc::new(FakeLead::default());
        let plain = std::env::temp_dir().join(format!("trellis-dispatch-plain-{}", std::process::id()));
        std::fs::create_dir_all(&plain).unwrap();
        let d = team_dispatcher(FakeRex::default(), lead.clone(), &plain);
        let c = card("demo-a1", Kind::Task);
        assert!(
            matches!(d.activate(&c, SectionKind::UpNext, false), Outcome::Refused(why) if why.contains("git init"))
        );
        std::fs::remove_dir_all(&plain).unwrap();

        let dir = git_project("launch");
        let d = team_dispatcher(FakeRex::default(), lead, &dir);
        assert_eq!(
            d.activate(&c, SectionKind::UpNext, false),
            Outcome::Launch {
                task: "tr-demo-a1".into()
            }
        );
        assert!(
            matches!(d.activate(&c, SectionKind::UpNext, true), Outcome::Refused(why) if why.contains("still starting"))
        );
        let odd = card("demo-A1", Kind::Task);
        assert!(
            matches!(d.activate(&odd, SectionKind::UpNext, false), Outcome::Refused(why) if why.contains("task name"))
        );
        assert!(d.rex.opened.borrow().is_empty(), "team mode opens no tab of its own");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_status_timeout_stops_the_refresh_from_asking_the_hung_lead_again() {
        let lead = Arc::new(FakeLead::default());
        for task in ["tr-demo-a1", "tr-demo-b2"] {
            lead.status.lock().unwrap().insert(
                task.into(),
                StatusOut {
                    task: task.into(),
                    session: "session:t".into(),
                    workers: worker(None),
                },
            );
        }
        lead.hung.lock().unwrap().push("tr-demo-a1".into());
        let dir = git_project("hung");
        let d = team_dispatcher(FakeRex::default(), lead.clone(), &dir);
        let tabs = d.agent_tabs().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(tabs.is_empty(), "nothing is known about a hung lead's workers");
        assert_eq!(*lead.asked.lock().unwrap(), ["tr-demo-a1"], "b2 was never asked");
    }

    #[test]
    fn team_workers_are_found_by_id_and_jumped_to_across_sessions() {
        let lead = Arc::new(FakeLead::default());
        lead.status.lock().unwrap().insert(
            "tr-demo-a1".into(),
            StatusOut {
                task: "tr-demo-a1".into(),
                session: "session:t".into(),
                workers: worker(None),
            },
        );
        let rex = FakeRex::default();
        rex.sessions
            .borrow_mut()
            .insert("session:t".into(), vec![block("block:w", "renamed by the agent")]);
        let dir = git_project("jump");
        let d = team_dispatcher(rex, lead.clone(), &dir);
        assert!(
            d.agent_tabs().unwrap().is_empty(),
            "no block from status, spawn or label yet"
        );

        d.remember("tr-demo-a1", "session:t", "block:w");
        let tabs = d.agent_tabs().unwrap();
        assert_eq!(tabs["demo-a1"], Agent::team("block:w", "session:t", "tr-demo-a1"));
        assert!(
            !tabs.contains_key("lead-cutover"),
            "tasks without the tr- prefix are not ours"
        );

        let c = card("demo-a1", Kind::Task);
        assert_eq!(
            d.activate(&c, SectionKind::UpNext, false),
            Outcome::Jumped {
                block_id: "block:w".into(),
                warning: None
            }
        );
        assert_eq!(
            *d.rex.focused.borrow(),
            [(Some("session:t".to_string()), "block:w".to_string())]
        );
        assert_eq!(*d.rex.shown.borrow(), ["session:t"]);

        let other = card("demo-b2", Kind::Task);
        assert!(
            matches!(d.activate(&other, SectionKind::UpNext, false), Outcome::Refused(why) if why.contains("One team at a time"))
        );

        d.close(&tabs["demo-a1"]).unwrap();
        assert_eq!(*lead.downed.lock().unwrap(), ["tr-demo-a1"]);
        assert_eq!(
            *d.rex.destroyed.borrow(),
            ["session:t"],
            "the lead leaves the session; trellis closes it"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_seated_team_counts_even_when_the_lead_s_home_lists_no_tasks() {
        /// A lead whose home lists nothing, as a different state layout would.
        struct Unlisted(FakeLead);
        impl TeamLead for Unlisted {
            fn up(&self, t: &str, r: &Path) -> Result<UpOut, TeamError> {
                self.0.up(t, r)
            }
            fn spawn(&self, t: &str, r: &str, a: &str, s: &Stop) -> Result<SpawnOut, TeamError> {
                self.0.spawn(t, r, a, s)
            }
            fn assign(&self, t: &str, r: &str, b: &Path, s: &Stop) -> Result<(), TeamError> {
                self.0.assign(t, r, b, s)
            }
            fn status(&self, t: &str) -> Result<StatusOut, TeamError> {
                self.0.status(t)
            }
            fn down(&self, t: &str) -> Result<DownOut, TeamError> {
                self.0.down(t)
            }
            fn retro(&self, t: &str, n: &Path) -> Result<(), TeamError> {
                self.0.retro(t, n)
            }
            fn tasks(&self) -> Vec<String> {
                vec![]
            }
        }
        let inner = FakeLead::default();
        inner.status.lock().unwrap().insert(
            "tr-demo-a1".into(),
            StatusOut {
                task: "tr-demo-a1".into(),
                session: "session:t".into(),
                workers: worker(None),
            },
        );
        let rex = FakeRex::default();
        rex.sessions
            .borrow_mut()
            .insert("session:t".into(), vec![block("block:w", "x")]);
        let dir = git_project("unlisted");
        let cfg = TeamCfg {
            lead: Arc::new(Unlisted(inner)),
            agent: "claude".into(),
            brief_dir: dir.join("b"),
        };
        let d = Dispatcher::new(rex, AgentProgram::fake(), dir.clone(), Some(cfg));
        assert!(d.agent_tabs().unwrap().is_empty());
        d.remember("tr-demo-a1", "session:t", "block:w");
        assert_eq!(d.agent_tabs().unwrap()["demo-a1"].block_id, "block:w");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn status_blocks_win_and_gone_blocks_are_skipped() {
        let lead = Arc::new(FakeLead::default());
        lead.status.lock().unwrap().insert(
            "tr-demo-a1".into(),
            StatusOut {
                task: "tr-demo-a1".into(),
                session: "session:t".into(),
                workers: worker(Some("block:s")),
            },
        );
        let rex = FakeRex::default();
        rex.sessions.borrow_mut().insert(
            "session:t".into(),
            vec![block("block:s", "x"), block("block:l", "tr-demo-a1-dev")],
        );
        let dir = git_project("ids");
        let d = team_dispatcher(rex, lead.clone(), &dir);
        assert_eq!(d.agent_tabs().unwrap()["demo-a1"].block_id, "block:s");

        lead.status.lock().unwrap().get_mut("tr-demo-a1").unwrap().workers = worker(None);
        assert_eq!(
            d.agent_tabs().unwrap()["demo-a1"].block_id,
            "block:l",
            "the label is the last resort"
        );

        d.rex.sessions.borrow_mut().clear();
        assert!(
            d.agent_tabs().unwrap().is_empty(),
            "a session that is gone has no worker"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_jump_that_cannot_switch_the_app_still_focuses_and_says_so() {
        let lead = Arc::new(FakeLead::default());
        let dir = git_project("noswitch");
        let d = team_dispatcher(
            FakeRex {
                no_switch: true,
                ..Default::default()
            },
            lead,
            &dir,
        );
        let out = d.jump(&Agent::team("block:w", "session:t", "tr-demo-a1"));
        assert!(matches!(out, Outcome::Jumped { warning: Some(ref w), .. } if w.contains("could not switch")));
        assert_eq!(d.rex.focused.borrow().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_lead_that_wants_a_retro_gets_one_only_through_close_with_retro() {
        let lead = Arc::new(FakeLead::default());
        *lead.wants_retro.lock().unwrap() = true;
        let dir = git_project("retro");
        let d = team_dispatcher(FakeRex::default(), lead.clone(), &dir);
        let agent = Agent::team("block:w", "session:t", "tr-demo-a1");
        assert!(matches!(d.close(&agent), Err(CloseError::RetroRequired(_))));
        assert!(
            lead.retros.lock().unwrap().is_empty(),
            "a plain close never writes a retro"
        );
        assert!(
            d.rex.destroyed.borrow().is_empty(),
            "nothing closes while the lead refuses"
        );

        d.close_with_retro(&agent, "# Retrospective — tr-demo-a1\n").unwrap();
        let retros = lead.retros.lock().unwrap().clone();
        assert_eq!(
            retros,
            [("tr-demo-a1".to_string(), "# Retrospective — tr-demo-a1\n".to_string())]
        );
        assert_eq!(*lead.downed.lock().unwrap(), ["tr-demo-a1"]);
        assert_eq!(*d.rex.destroyed.borrow(), ["session:t"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn close_uses_the_session_down_names_and_keeps_it_while_workers_remain() {
        let lead = Arc::new(FakeLead::default());
        *lead.down_out.lock().unwrap() = DownOut {
            session: Some("session:from-down".into()),
            workers_left: Some(0),
        };
        let dir = git_project("down-session");
        let d = team_dispatcher(FakeRex::default(), lead.clone(), &dir);
        let agent = Agent::team("block:w", "session:t", "tr-demo-a1");
        d.close(&agent).unwrap();
        assert_eq!(*d.rex.destroyed.borrow(), ["session:from-down"]);

        *lead.down_out.lock().unwrap() = DownOut {
            session: Some("session:from-down".into()),
            workers_left: Some(1),
        };
        let kept = FakeRex::default();
        let d = team_dispatcher(kept, lead.clone(), &dir);
        match d.close(&agent) {
            Err(CloseError::Other(why)) => assert!(why.contains("1 worker(s)"), "{why}"),
            other => panic!("expected the session kept, got {other:?}"),
        }
        assert!(
            d.rex.destroyed.borrow().is_empty(),
            "a session with workers left stays open"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn closing_a_tab_closes_its_block() {
        let d = dispatcher(FakeRex::default());
        d.close(&Agent::new("block:3")).unwrap();
        assert_eq!(*d.rex.closed.borrow(), ["block:3"]);
        assert!(
            d.close(&Agent::team("block:w", "s", "tr-x"))
                .unwrap_err()
                .to_string()
                .contains("team mode is off")
        );
    }
}
