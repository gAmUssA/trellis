//! Agent teams through the Rex team lead CLI (`rex-team.sh`, ADR 0007).
//! trellis calls `up`, `spawn`, `assign`, `status` and `down`, reads one JSON
//! object from stdout, and the `{"error":{"code","message"}}` envelope from
//! stderr on failure. It keeps the ids those calls return, never labels.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::dispatch::STRIPPED_KEYS;

/// Prefix of every task trellis creates; it never touches another task.
pub const TASK_PREFIX: &str = "tr-";

/// Marks a fixture made by scripts/make-team-fixture.sh, so the proof scripts
/// delete only folders that carry it. trellis itself no longer requires it.
pub const THROWAWAY_MARKER: &str = ".trellis-throwaway";

/// The role trellis seats and briefs.
pub const ROLE: &str = "dev";

/// The rex-team task id for a bean: `tr-<bean id>`, if it fits the team
/// lead's `[a-z][a-z0-9-]{0,30}`.
pub fn task_id(bean_id: &str) -> Option<String> {
    let task = format!("{TASK_PREFIX}{bean_id}");
    let ok = task.len() <= 31
        && task
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    ok.then_some(task)
}

/// The bean a trellis task id stands for.
pub fn bean_of_task(task: &str) -> Option<&str> {
    task.strip_prefix(TASK_PREFIX).filter(|b| !b.is_empty())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamError {
    NotInstalled {
        bin: String,
    },
    /// The team lead answered with its error envelope.
    Failed {
        code: String,
        message: String,
    },
    BadOutput {
        detail: String,
    },
}

impl TeamError {
    pub fn code(&self) -> &str {
        match self {
            Self::NotInstalled { .. } => "not_installed",
            Self::Failed { code, .. } => code,
            Self::BadOutput { .. } => "bad_output",
        }
    }
}

impl fmt::Display for TeamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled { bin } => {
                write!(
                    f,
                    "no team lead at {bin}: set TRELLIS_TEAM_BIN to rex-team.sh, or run trellis --demo for a stand-in agent"
                )
            }
            Self::Failed { code, message } if code == "tier_mismatch" => write!(
                f,
                "team lead {code}: {message}. The worker already runs in the other mode (TRELLIS_TEAM_SAFE); close its team (X X), then press Enter again."
            ),
            Self::Failed { code, message } => write!(f, "team lead {code}: {message}"),
            Self::BadOutput { detail } => write!(f, "team lead returned output trellis cannot read ({detail})."),
        }
    }
}

impl std::error::Error for TeamError {}

/// `down`'s result. Leads before 2.6.0 name neither field.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
pub struct DownOut {
    /// The task's session, which `down` leaves open.
    #[serde(default)]
    pub session: Option<String>,
    /// Workers the lead still records, such as a checkout it could not remove.
    #[serde(default)]
    pub workers_left: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UpOut {
    pub task: String,
    pub session: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SpawnOut {
    pub block: String,
    #[serde(default)]
    pub worktree: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WorkerOut {
    #[serde(default)]
    pub state: Option<String>,
    /// Coming to `status` in the team lead; absent in older versions.
    #[serde(default)]
    pub block: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StatusOut {
    pub task: String,
    pub session: String,
    #[serde(default)]
    pub workers: BTreeMap<String, WorkerOut>,
}

pub trait TeamLead: Send + Sync {
    fn up(&self, task: &str, repo: &Path) -> Result<UpOut, TeamError>;
    /// `spawn` and `assign` end early, as `cancelled` or `timeout`, when `stop` says so.
    fn spawn(&self, task: &str, role: &str, agent: &str, stop: &Stop) -> Result<SpawnOut, TeamError>;
    fn assign(&self, task: &str, role: &str, brief: &Path, stop: &Stop) -> Result<(), TeamError>;
    fn status(&self, task: &str) -> Result<StatusOut, TeamError>;
    fn down(&self, task: &str) -> Result<DownOut, TeamError>;
    /// Save a retrospective note; `down` refuses (`retro_required`) without one
    /// after the latest assignment.
    fn retro(&self, task: &str, note: &Path) -> Result<(), TeamError>;
    /// Task ids the team lead holds state for under its home.
    fn tasks(&self) -> Vec<String>;
    /// The lead's `board` JSON, which carries live agent usage. A lead
    /// without one answers `unsupported`, and trellis reads openusage itself.
    fn board(&self) -> Result<String, TeamError> {
        Err(TeamError::Failed {
            code: "unsupported".into(),
            message: "this team lead has no board".into(),
        })
    }
}

pub fn parse_json<T: for<'de> Deserialize<'de>>(stdout: &str) -> Result<T, TeamError> {
    serde_json::from_str(stdout.trim()).map_err(|e| TeamError::BadOutput { detail: e.to_string() })
}

/// Read the team lead's stderr envelope; anything else becomes a generic failure.
pub fn parse_error(stderr: &str, exit: Option<i32>) -> TeamError {
    #[derive(Deserialize)]
    struct Envelope {
        error: Inner,
    }
    #[derive(Deserialize)]
    struct Inner {
        code: String,
        message: String,
    }
    let last = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    match serde_json::from_str::<Envelope>(last) {
        Ok(e) => TeamError::Failed {
            code: e.error.code,
            message: e.error.message,
        },
        Err(_) => TeamError::Failed {
            code: format!("exit_{}", exit.map_or("signal".to_string(), |c| c.to_string())),
            message: if last.is_empty() {
                "no message".into()
            } else {
                last.chars().take(200).collect()
            },
        },
    }
}

/// The real team lead, run as a CLI with its own state home.
pub struct CliTeam {
    pub bin: PathBuf,
    /// `REX_TEAM_HOME` for every call, so trellis's tasks never mix with a
    /// lead's own rounds.
    pub home: PathBuf,
    /// `REX_TEAM_OPENUSAGE_BIN` for the lead's usage readings; unset leaves
    /// the lead's own default.
    pub openusage: Option<PathBuf>,
    /// Spawn workers with `--safe`: the agent keeps its approval prompts,
    /// which trellis shows as needs you. Off (`TRELLIS_TEAM_SAFE=0`), the lead
    /// starts it allow-all. Leads before 2.9.0 let a bypass default win.
    pub safe: bool,
}

/// Where the team lead usually is, under `home`: a coding-policy checkout,
/// then its ACR install.
pub const LEAD_PLACES: [&str; 2] = [
    "projects/coding-policy/skills/rex-teamlead/rex-team.sh",
    ".codex/skills/acr__gamussa__coding-policy__rex-teamlead/rex-team.sh",
];

/// The team lead to run when `TRELLIS_TEAM_BIN` is unset: the first of
/// [`LEAD_PLACES`] that exists, else the ACR install's path, which then
/// fails as not installed with a message naming it.
pub fn default_lead(home: &Path) -> PathBuf {
    LEAD_PLACES
        .iter()
        .map(|p| home.join(p))
        .find(|p| p.is_file())
        .unwrap_or_else(|| home.join(LEAD_PLACES[1]))
}

/// Whether workers keep their approval prompts, from `TRELLIS_TEAM_SAFE`:
/// yes unless it is exactly `0`, the operator's explicit opt-out.
pub fn safe_setting(value: Option<&str>) -> bool {
    value != Some("0")
}

/// How long a lead call may run before trellis kills it and reports a
/// timeout. Quick reads run on the UI loop, so they get little: the lead's
/// own `status` answers in well under a second.
pub const QUICK_CALL: Duration = Duration::from_secs(5);
/// `down` closes worker tabs and may save state, so it gets longer.
pub const DOWN_CALL: Duration = Duration::from_secs(60);
/// `up` only opens a session. It is never cancelled, so trellis always knows
/// which session a cancelled start has to close.
pub const UP_CALL: Duration = Duration::from_secs(60);
/// A whole start: `spawn` and `assign` wait for the agent, and share what is left.
pub const START_LIMIT: Duration = Duration::from_secs(300);

/// Ends a team start early: at its deadline, or when the user cancels it.
#[derive(Debug)]
pub struct Stop {
    cancelled: std::sync::atomic::AtomicBool,
    began: Instant,
    limit: Duration,
}

impl Stop {
    pub fn after(limit: Duration) -> Self {
        Self {
            cancelled: std::sync::atomic::AtomicBool::new(false),
            began: Instant::now(),
            limit,
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn left(&self) -> Duration {
        self.limit.saturating_sub(self.began.elapsed())
    }
}

fn cancelled() -> TeamError {
    TeamError::Failed {
        code: "cancelled".into(),
        message: "the start was cancelled".into(),
    }
}

impl CliTeam {
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.bin);
        cmd.args(args).env("REX_TEAM_HOME", &self.home);
        if let Some(bin) = &self.openusage {
            cmd.env("REX_TEAM_OPENUSAGE_BIN", bin);
        }
        for key in STRIPPED_KEYS {
            cmd.env_remove(key);
        }
        cmd
    }

    /// Run one lead command and return its stdout, killing it once it runs
    /// past `deadline` (a `timeout` error), so a hung lead never holds up
    /// its caller.
    pub fn run_within(&self, args: &[&str], deadline: Duration) -> Result<String, TeamError> {
        self.run(args, deadline, None)
    }

    /// Run a step of a team start, until `stop` ends it.
    fn run_step(&self, args: &[&str], stop: &Stop) -> Result<String, TeamError> {
        if stop.is_cancelled() {
            return Err(cancelled());
        }
        self.run(args, stop.left(), Some(stop))
    }

    fn run(&self, args: &[&str], deadline: Duration, stop: Option<&Stop>) -> Result<String, TeamError> {
        use std::os::unix::process::CommandExt;
        let mut child = self
            .command(args)
            // Its own process group, so a timeout stops what it started too.
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => TeamError::NotInstalled {
                    bin: self.bin.display().to_string(),
                },
                _ => TeamError::Failed {
                    code: "spawn_failed".into(),
                    message: e.to_string(),
                },
            })?;
        let stdout = read_in_background(child.stdout.take());
        let stderr = read_in_background(child.stderr.take());
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if stop.is_some_and(Stop::is_cancelled) => {
                    stop_child(&mut child);
                    return Err(cancelled());
                }
                Ok(None) if started.elapsed() >= deadline => {
                    stop_child(&mut child);
                    return Err(TeamError::Failed {
                        code: "timeout".into(),
                        message: format!(
                            "{} {} gave no answer in {} s and was stopped; check the lead, then try again",
                            self.bin.display(),
                            args.first().unwrap_or(&""),
                            deadline.as_secs()
                        ),
                    });
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => {
                    return Err(TeamError::Failed {
                        code: "wait_failed".into(),
                        message: e.to_string(),
                    });
                }
            }
        };
        // A process the lead left behind may hold the pipes open; take what
        // arrived rather than wait for it.
        let collect = |rx: mpsc::Receiver<String>| rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
        let (out, err) = (collect(stdout), collect(stderr));
        if !status.success() {
            return Err(parse_error(&err, status.code()));
        }
        Ok(out)
    }
}

fn stop_child(child: &mut std::process::Child) {
    kill_group(child.id());
    // Reap it; a lead that is gone already is just as good.
    if child.kill().is_ok() {
        let _reaped = child.wait();
    }
}

/// SIGKILL every process in the group `pgid` leads (`--` so procps kill
/// reads the negative id as a group). A failure leaves the
/// lead itself to `Child::kill`, so it is reported, not fatal.
fn kill_group(pgid: u32) {
    match Command::new("kill").args(["-KILL", "--", &format!("-{pgid}")]).status() {
        Ok(s) if s.success() => {}
        Ok(s) => eprintln!("trellis: kill -KILL -{pgid} exited {s}; the lead's children may still run"),
        Err(e) => eprintln!("trellis: could not run kill for the lead's process group {pgid}: {e}"),
    }
}

/// Read a child's pipe to the end on a thread of its own.
fn read_in_background(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut pipe) = pipe {
            let mut bytes = vec![];
            // A read error leaves what arrived so far; the caller judges it.
            let _partial = pipe.read_to_end(&mut bytes);
            text = String::from_utf8_lossy(&bytes).into_owned();
        }
        // The caller may have stopped waiting.
        let _ = tx.send(text);
    });
    rx
}

impl TeamLead for CliTeam {
    fn up(&self, task: &str, repo: &Path) -> Result<UpOut, TeamError> {
        parse_json(&self.run_within(&["up", "--task", task, "--repo", &repo.to_string_lossy()], UP_CALL)?)
    }

    fn spawn(&self, task: &str, role: &str, agent: &str, stop: &Stop) -> Result<SpawnOut, TeamError> {
        let mut args = vec!["spawn", "--task", task, "--role", role, "--agent", agent];
        if self.safe {
            args.push("--safe");
        }
        parse_json(&self.run_step(&args, stop)?)
    }

    fn assign(&self, task: &str, role: &str, brief: &Path, stop: &Stop) -> Result<(), TeamError> {
        self.run_step(
            &[
                "assign",
                "--task",
                task,
                "--role",
                role,
                "--brief",
                &brief.to_string_lossy(),
            ],
            stop,
        )
        .map(|_| ())
        .map_err(|e| match e.code() {
            // Cut off mid-delivery, the brief may already sit in the worker: never resend it.
            "timeout" => TeamError::Failed {
                code: "delivery_unconfirmed".into(),
                message:
                    "the brief may or may not have reached the worker before the start ran out of time; check its tab"
                        .into(),
            },
            _ => e,
        })
    }

    fn status(&self, task: &str) -> Result<StatusOut, TeamError> {
        parse_json(&self.run_within(&["status", "--task", task], QUICK_CALL)?)
    }

    fn down(&self, task: &str) -> Result<DownOut, TeamError> {
        if !task.starts_with(TASK_PREFIX) {
            return Err(TeamError::Failed {
                code: "not_trellis".into(),
                message: format!("{task} is not a trellis task"),
            });
        }
        parse_json(&self.run_within(&["down", "--task", task], DOWN_CALL)?)
    }

    fn retro(&self, task: &str, note: &Path) -> Result<(), TeamError> {
        if !task.starts_with(TASK_PREFIX) {
            return Err(TeamError::Failed {
                code: "not_trellis".into(),
                message: format!("{task} is not a trellis task"),
            });
        }
        self.run_within(
            &["retro", "--task", task, "--note", &note.to_string_lossy()],
            QUICK_CALL,
        )
        .map(|_| ())
    }

    fn tasks(&self) -> Vec<String> {
        let Ok(dir) = std::fs::read_dir(&self.home) else {
            return vec![];
        };
        let mut out: Vec<String> = dir
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(String::from))
            .filter(|t| t.starts_with(TASK_PREFIX))
            .collect();
        out.sort();
        out
    }

    fn board(&self) -> Result<String, TeamError> {
        // This background read may also build the Rust helper on a cold start.
        self.run_within(&["board"], Duration::from_secs(9))
    }
}

/// What trellis briefs the developer with: the bean, and the team lead's
/// developer rules. The lead appends its own delivery section.
pub fn brief(task: &str, bean_id: &str, title: &str, body: &str) -> String {
    let body = body.trim();
    let body = if body.is_empty() {
        "(The bean has no description.)"
    } else {
        body
    };
    format!(
        "# Brief — developer\n\n\
         You are the developer on task `{task}` in a Rex team round started from trellis. \
         Your current directory is your worktree; work only here.\n\n\
         ## Task\n\n\
         Work on bean `{bean_id}`: {title}\n\n\
         {body}\n\n\
         ## Rules\n\n\
         - Work only inside this worktree; run no git command against any other checkout.\n\
         - Follow the repository's own rules (`CLAUDE.md`, `AGENTS.md`, `rules/`) for code, tests and commits.\n\
         - Commit on your branch. Do not push, open a pull request, or merge.\n\
         - No AI attribution in commits: no `Co-Authored-By`, `Claude-Session` or `Generated with` trailers.\n\
         - Do not create, move or remove worktrees, and do not dispatch subagents.\n\n\
         ## Report\n\n\
         - The candidate commit: `git rev-parse HEAD`.\n\
         - Each test or check you ran, with its command and result.\n\
         - Every decision you made on your own, and anything you could not do.\n"
    )
}

/// The retrospective trellis saves when the operator closes a team that the
/// lead will not `down` without one: facts only, no invented lessons.
pub fn closing_note(task: &str, bean_id: &str, title: &str, state: &str) -> String {
    format!(
        "# Retrospective — {task}\n\n\
         Closed from trellis at the operator's request (X X twice after the lead asked for a retrospective).\n\n\
         - Bean: `{bean_id}` — {title}\n\
         - Worker's last reported state: {state}\n\
         - No lessons were recorded; the worker's own report holds the details.\n"
    )
}

/// Why a project may not host a team, if it may not: the lead makes git
/// worktrees, so the project must sit in a git repository (a subdirectory or
/// a linked worktree counts).
pub fn project_refusal(root: &Path) -> Option<String> {
    let inside = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"true"));
    if inside {
        None
    } else {
        Some(format!(
            "The team lead needs a git repository; run git init in {} first.",
            root.display()
        ))
    }
}

/// The result of starting a team in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    /// The worker is seated and briefed.
    Ready {
        task: String,
        session: String,
        block: String,
    },
    /// `up` worked but the worker is not usable yet (a startup dialog, or a
    /// failed brief): the team exists and needs the user.
    Partial {
        task: String,
        session: String,
        block: Option<String>,
        error: TeamError,
    },
    /// Nothing was created.
    Failed { error: TeamError },
}

/// `up`, `spawn`, write the brief, `assign`: the whole start, run off the UI loop.
/// `stop` ends it early; what `up` opened is then left to the caller to close.
pub fn start(
    lead: &dyn TeamLead,
    task: &str,
    repo: &Path,
    agent: &str,
    brief_text: &str,
    brief_dir: &Path,
    stop: &Stop,
) -> Started {
    let up = match lead.up(task, repo) {
        Ok(up) => up,
        Err(error) => return Started::Failed { error },
    };
    let partial = |block: Option<String>, error| Started::Partial {
        task: task.to_string(),
        session: up.session.clone(),
        block,
        error,
    };
    let spawned = match lead.spawn(task, ROLE, agent, stop) {
        Ok(s) => s,
        Err(error) => return partial(None, error),
    };
    let path = brief_dir.join(format!("{task}.md"));
    if let Err(e) = std::fs::create_dir_all(brief_dir).and_then(|_| std::fs::write(&path, brief_text)) {
        let error = TeamError::Failed {
            code: "brief_write".into(),
            message: format!("{}: {e}", path.display()),
        };
        return partial(Some(spawned.block), error);
    }
    match lead.assign(task, ROLE, &path, stop) {
        Ok(()) => Started::Ready {
            task: task.to_string(),
            session: up.session,
            block: spawned.block,
        },
        Err(error) => partial(Some(spawned.block), error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Write an executable from a child process. Were it open for writing here,
    /// a fork on another test thread could keep it open, and Linux would then
    /// refuse to run it (`Text file busy`).
    fn write_program(path: &Path, text: &str) {
        let mut sh = Command::new("sh")
            .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(path)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut sh.stdin.take().unwrap(), text.as_bytes()).unwrap();
        assert!(sh.wait().unwrap().success(), "could not write {}", path.display());
    }
    use std::sync::Mutex;

    #[test]
    fn task_ids_map_beans_and_back_within_the_lead_s_rules() {
        assert_eq!(task_id("demo-f3c0").as_deref(), Some("tr-demo-f3c0"));
        assert_eq!(bean_of_task("tr-demo-f3c0"), Some("demo-f3c0"));
        assert_eq!(task_id("Demo-F3C0"), None, "uppercase is not allowed");
        assert_eq!(
            task_id("herdr-observatory-ab12345678").as_deref(),
            Some("tr-herdr-observatory-ab12345678"),
            "31 fits"
        );
        assert_eq!(task_id("herdr-observatory-ab123456789"), None, "longer than 31");
        assert_eq!(task_id("a_b"), None);
        assert_eq!(bean_of_task("lead-cutover"), None);
        assert_eq!(bean_of_task("tr-"), None);
    }

    #[test]
    fn parses_outputs_and_the_error_envelope() {
        let up: UpOut =
            parse_json(r#"{"task":"tr-x","session":"session:1","base":"abc","reused":false,"workers":[]}"#).unwrap();
        assert_eq!(up.session, "session:1");
        let sp: SpawnOut = parse_json(
            r#"{"task":"tr-x","role":"dev","block":"block:9","worktree":"/w","branch":"b","commit":"c","state":"idle","reused":false}"#,
        )
        .unwrap();
        assert_eq!((sp.block.as_str(), sp.state.as_deref()), ("block:9", Some("idle")));
        let st: StatusOut = parse_json(
            r#"{"task":"tr-x","session":"session:1","workers":{"dev":{"agent":"claude","state":"working"}}}"#,
        )
        .unwrap();
        assert_eq!(
            st.workers["dev"],
            WorkerOut {
                state: Some("working".into()),
                block: None
            }
        );
        assert!(matches!(parse_json::<UpOut>("nope"), Err(TeamError::BadOutput { .. })));

        let e = parse_error(
            "noise\n{\"error\":{\"code\":\"not_ready\",\"message\":\"answer the dialog\"}}\n",
            Some(1),
        );
        assert_eq!(
            e,
            TeamError::Failed {
                code: "not_ready".into(),
                message: "answer the dialog".into()
            }
        );
        assert_eq!(parse_error("Traceback boom", Some(1)).code(), "exit_1");
        assert_eq!(parse_error("", None).to_string(), "team lead exit_signal: no message");
    }

    #[test]
    fn down_names_its_session_from_2_6_0_and_nothing_before() {
        let now: DownOut = parse_json(
            r#"{"task":"tr-a","session":"session:t","closed":["dev"],"worktrees_removed":[],"worktrees_kept":["/w"],"workers_left":0}"#,
        )
        .unwrap();
        assert_eq!(now.session.as_deref(), Some("session:t"));
        assert_eq!(now.workers_left, Some(0));
        let before: DownOut =
            parse_json(r#"{"task":"tr-a","closed":["dev"],"worktrees_removed":[],"worktrees_kept":[]}"#).unwrap();
        assert_eq!(before, DownOut::default());
    }

    #[test]
    fn missing_binary_and_foreign_tasks_are_refused() {
        let lead = CliTeam {
            bin: "/nonexistent/rex-team.sh".into(),
            home: std::env::temp_dir(),
            openusage: None,
            safe: false,
        };
        let missing = lead.status("tr-x").unwrap_err();
        assert!(matches!(missing, TeamError::NotInstalled { .. }));
        let says = missing.to_string();
        assert!(
            says.contains("TRELLIS_TEAM_BIN") && says.contains("trellis --demo"),
            "{says}"
        );
        assert_eq!(lead.down("lead-cutover").unwrap_err().code(), "not_trellis");
    }

    #[test]
    fn tasks_lists_only_trellis_state_files() {
        let home = std::env::temp_dir().join(format!("trellis-team-home-{}", std::process::id()));
        std::fs::create_dir_all(home.join("tr-demo-a")).unwrap();
        for f in [
            "tr-demo-a.json",
            "tr-demo-b.json",
            "lead-cutover.json",
            "tr-demo-c.lock",
        ] {
            std::fs::write(home.join(f), "{}").unwrap();
        }
        let lead = CliTeam {
            bin: "/x".into(),
            home: home.clone(),
            openusage: None,
            safe: false,
        };
        let tasks = lead.tasks();
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(tasks, ["tr-demo-a", "tr-demo-b"]);
    }

    /// A lead script in its own temp home: `body` runs for every call.
    fn script_lead(tag: &str, body: &str) -> CliTeam {
        let home = std::env::temp_dir().join(format!("trellis-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let bin = home.join("lead.sh");
        write_program(&bin, &format!("#!/bin/sh\n{body}\n"));
        CliTeam {
            bin,
            home,
            openusage: None,
            safe: false,
        }
    }

    #[test]
    fn a_lead_that_hangs_is_stopped_at_its_deadline() {
        // The deadline under test, and a bound well past it plus process start-up.
        const DEADLINE: Duration = Duration::from_millis(300);
        const BOUND: Duration = Duration::from_millis(300 * 4 + 2000);
        let lead = script_lead(
            "hang",
            "sleep 30 & echo $! > \"$REX_TEAM_HOME/child\"; echo $$ > \"$REX_TEAM_HOME/pid\"; wait",
        );
        let started = Instant::now();
        let err = lead
            .run_within(&["status", "--task", "tr-demo-a"], DEADLINE)
            .unwrap_err();
        let took = started.elapsed();
        // Running means listed and not a zombie: a killed orphan stays a
        // zombie until init reaps it, which on Linux can lag the kill.
        let alive = |file: &str| {
            let pid = std::fs::read_to_string(lead.home.join(file)).unwrap();
            let ps = Command::new("ps")
                .args(["-o", "stat=", "-p", pid.trim()])
                .output()
                .unwrap();
            let stat = String::from_utf8_lossy(&ps.stdout).trim().to_string();
            !stat.is_empty() && !stat.starts_with('Z')
        };
        let (lead_alive, child_alive) = (alive("pid"), alive("child"));
        std::fs::remove_dir_all(&lead.home).unwrap();
        assert_eq!(err.code(), "timeout");
        assert!(err.to_string().contains("status gave no answer in 0 s"), "{err}");
        assert!(took < BOUND, "stopped after {took:?}");
        assert!(!lead_alive, "the hung lead was killed");
        assert!(!child_alive, "and what it started");
    }

    /// A lead whose `up` answers at once and whose `$1` step hangs; `mark` is
    /// written when that step begins.
    fn hanging_at(tag: &str, step: &str) -> CliTeam {
        script_lead(
            tag,
            &format!(
                r#"case $1 in
{step}) echo begun > "$REX_TEAM_HOME/mark"; sleep 30 ;;
up) echo '{{"task":"tr-a","session":"session:t"}}' ;;
spawn) echo '{{"block":"block:w"}}' ;;
esac"#
            ),
        )
    }

    fn start_with(lead: &CliTeam, stop: &Stop) -> Started {
        start(lead, "tr-a", Path::new("/repo"), "claude", "brief", &lead.home, stop)
    }

    // Far below the 30 s a hanging step sleeps, far above process start-up.
    const STOPPED_WITHIN: Duration = Duration::from_secs(8);

    #[test]
    fn cancelling_a_start_stops_the_lead_and_names_the_session_to_close() {
        let lead = hanging_at("cancel", "spawn");
        let stop = Stop::after(START_LIMIT);
        let began = Instant::now();
        let out = std::thread::scope(|s| {
            let running = s.spawn(|| start_with(&lead, &stop));
            while !lead.home.join("mark").is_file() && began.elapsed() < STOPPED_WITHIN {
                std::thread::sleep(Duration::from_millis(10));
            }
            stop.cancel();
            running.join().unwrap()
        });
        let took = began.elapsed();
        std::fs::remove_dir_all(&lead.home).unwrap();
        assert!(
            matches!(&out, Started::Partial { session, error, .. } if session == "session:t" && error.code() == "cancelled"),
            "{out:?}"
        );
        assert!(took < STOPPED_WITHIN, "stopped after {took:?}");
    }

    #[test]
    fn one_deadline_covers_the_start_and_a_cut_off_brief_is_unconfirmed() {
        const LIMIT: Duration = Duration::from_secs(1);
        for (step, code) in [("spawn", "timeout"), ("assign", "delivery_unconfirmed")] {
            let lead = hanging_at(&format!("limit-{step}"), step);
            let began = Instant::now();
            let out = start_with(&lead, &Stop::after(LIMIT));
            let took = began.elapsed();
            std::fs::remove_dir_all(&lead.home).unwrap();
            assert!(
                matches!(&out, Started::Partial { error, .. } if error.code() == code),
                "{step}: {out:?}"
            );
            assert!(took < STOPPED_WITHIN, "{step} stopped after {took:?}");
        }
    }

    #[test]
    fn a_lead_that_answers_in_time_is_read_and_its_error_envelope_kept() {
        let lead = script_lead(
            "answer",
            r#"case "$1" in status) echo '{"task":"tr-demo-a","session":"session:s","workers":{}}' ;; *) echo '{"error":{"code":"no_task","message":"nothing"}}' >&2; exit 1 ;; esac"#,
        );
        let status = lead.status("tr-demo-a");
        let down = lead.down("tr-demo-a");
        std::fs::remove_dir_all(&lead.home).unwrap();
        assert_eq!(status.unwrap().session, "session:s");
        assert_eq!(down.unwrap_err().code(), "no_task");
    }

    #[test]
    fn safe_mode_asks_the_lead_to_keep_the_agent_s_prompts() {
        let home = std::env::temp_dir().join(format!("trellis-safe-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let bin = home.join("lead.sh");
        write_program(
            &bin,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$REX_TEAM_HOME/calls\"\necho '{\"block\":\"block:w\"}'\n",
        );
        for safe in [true, false] {
            let lead = CliTeam {
                bin: bin.clone(),
                home: home.clone(),
                openusage: None,
                safe,
            };
            assert_eq!(
                lead.spawn("tr-demo-a", "dev", "claude", &Stop::after(START_LIMIT))
                    .unwrap()
                    .block,
                "block:w"
            );
        }
        let calls = std::fs::read_to_string(home.join("calls")).unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(
            calls,
            "spawn --task tr-demo-a --role dev --agent claude --safe\nspawn --task tr-demo-a --role dev --agent claude\n"
        );
    }

    #[test]
    fn the_default_lead_prefers_a_checkout_then_the_acr_install() {
        let home = std::env::temp_dir().join(format!("trellis-lead-home-{}", std::process::id()));
        let place = |i: usize| home.join(LEAD_PLACES[i]);
        assert_eq!(default_lead(&home), place(1), "neither exists");
        for i in [1, 0] {
            std::fs::create_dir_all(place(i).parent().unwrap()).unwrap();
            std::fs::write(place(i), "").unwrap();
        }
        let both = default_lead(&home);
        std::fs::remove_file(place(0)).unwrap();
        let acr_only = default_lead(&home);
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(both, place(0));
        assert_eq!(acr_only, place(1));
    }

    #[test]
    fn workers_keep_their_prompts_unless_the_operator_sets_0() {
        assert!(safe_setting(None), "unset keeps prompts");
        assert!(safe_setting(Some("")));
        assert!(safe_setting(Some("1")));
        assert!(safe_setting(Some("no")));
        assert!(!safe_setting(Some("0")), "only 0 turns them off");
    }

    #[test]
    fn a_tier_mismatch_says_how_to_restart_the_worker() {
        let e = TeamError::Failed {
            code: "tier_mismatch".into(),
            message: "dev runs allow-all; --safe asked".into(),
        };
        let text = e.to_string();
        assert!(text.contains("dev runs allow-all"), "{text}");
        assert!(text.contains("close its team (X X)"), "{text}");
        let other = TeamError::Failed {
            code: "x".into(),
            message: "m".into(),
        }
        .to_string();
        assert_eq!(other, "team lead x: m");
    }

    #[test]
    fn any_git_project_may_host_a_team_but_not_a_plain_folder() {
        let dir = std::env::temp_dir().join(format!("trellis-gate-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let plain = project_refusal(&dir);
        let git = Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["init", "-q"])
            .status()
            .unwrap();
        assert!(git.success());
        let top = project_refusal(&dir);
        let sub = project_refusal(&dir.join("sub"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(plain.unwrap().contains("git init"));
        assert_eq!(top, None);
        assert_eq!(sub, None, "a beans root below the repo top");
    }

    #[test]
    fn the_closing_note_states_facts_only() {
        let n = closing_note("tr-demo-a", "demo-a", "Fix it", "done");
        assert!(n.starts_with("# Retrospective — tr-demo-a"));
        assert!(n.contains("- Bean: `demo-a` — Fix it"));
        assert!(n.contains("last reported state: done"));
        let lead = CliTeam {
            bin: "/x".into(),
            home: std::env::temp_dir(),
            openusage: None,
            safe: false,
        };
        assert_eq!(
            lead.retro("lead-cutover", Path::new("/n")).unwrap_err().code(),
            "not_trellis"
        );
    }

    #[test]
    fn the_brief_carries_the_bean_and_the_rules() {
        let b = brief("tr-demo-a", "demo-a", "Fix the thing", "\nDetails here.\n");
        assert!(b.contains("task `tr-demo-a`"));
        assert!(b.contains("Work on bean `demo-a`: Fix the thing\n\nDetails here."));
        assert!(b.contains("Do not push"));
        assert!(brief("t", "b", "x", "  ").contains("(The bean has no description.)"));
    }

    /// Stands in for the rex-team CLI (a process boundary).
    #[derive(Default)]
    struct FakeLead {
        fail_at: Option<&'static str>,
        calls: Mutex<Vec<String>>,
    }

    impl FakeLead {
        fn step(&self, name: &str) -> Result<(), TeamError> {
            self.calls.lock().unwrap().push(name.to_string());
            match self.fail_at {
                Some(f) if f == name => Err(TeamError::Failed {
                    code: format!("{name}_failed"),
                    message: "boom".into(),
                }),
                _ => Ok(()),
            }
        }
    }

    impl TeamLead for FakeLead {
        fn up(&self, task: &str, _repo: &Path) -> Result<UpOut, TeamError> {
            self.step("up").map(|_| UpOut {
                task: task.into(),
                session: "session:t".into(),
            })
        }
        fn spawn(&self, _task: &str, _role: &str, _agent: &str, _stop: &Stop) -> Result<SpawnOut, TeamError> {
            self.step("spawn").map(|_| SpawnOut {
                block: "block:w".into(),
                worktree: None,
                branch: None,
                state: Some("idle".into()),
            })
        }
        fn assign(&self, _task: &str, _role: &str, brief: &Path, _stop: &Stop) -> Result<(), TeamError> {
            assert!(brief.is_file(), "the brief is written before assign");
            self.step("assign")
        }
        fn status(&self, _task: &str) -> Result<StatusOut, TeamError> {
            unreachable!()
        }
        fn down(&self, _task: &str) -> Result<DownOut, TeamError> {
            unreachable!()
        }
        fn retro(&self, _task: &str, _note: &Path) -> Result<(), TeamError> {
            unreachable!()
        }
        fn tasks(&self) -> Vec<String> {
            vec![]
        }
    }

    #[test]
    fn start_runs_up_spawn_assign_and_reports_partial_teams() {
        let dir = std::env::temp_dir().join(format!("trellis-briefs-{}", std::process::id()));
        let run = |fail_at| {
            let lead = FakeLead {
                fail_at,
                ..Default::default()
            };
            let out = start(
                &lead,
                "tr-a",
                Path::new("/repo"),
                "claude",
                "brief",
                &dir,
                &Stop::after(START_LIMIT),
            );
            (out, lead.calls.into_inner().unwrap())
        };
        let (ok, calls) = run(None);
        assert_eq!(
            ok,
            Started::Ready {
                task: "tr-a".into(),
                session: "session:t".into(),
                block: "block:w".into()
            }
        );
        assert_eq!(calls, ["up", "spawn", "assign"]);
        assert_eq!(std::fs::read_to_string(dir.join("tr-a.md")).unwrap(), "brief");

        let (failed, calls) = run(Some("up"));
        assert!(matches!(failed, Started::Failed { .. }));
        assert_eq!(calls, ["up"]);

        let (not_ready, _) = run(Some("spawn"));
        assert!(matches!(not_ready, Started::Partial { block: None, ref session, .. } if session == "session:t"));

        let (unbriefed, _) = run(Some("assign"));
        assert!(matches!(unbriefed, Started::Partial { block: Some(ref b), .. } if b == "block:w"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
