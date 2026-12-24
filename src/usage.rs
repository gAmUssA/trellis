//! Agent subscription usage for the usage strip: from the team lead's
//! `board` (one reading per agent kind) or, without one, straight from
//! `openusage` (`openusage.limits.v2`). Data that is missing, stale or past
//! its expiry is unknown, never free capacity.

use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::time::parse_rfc3339;

/// One provider account, reduced to what the strip shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Provider {
    /// The account id, such as `claude@233f641d`.
    pub id: String,
    /// Short name for the strip.
    pub name: String,
    pub plan: Option<String>,
    /// The most used percent-measured limit, 0.0 to 1.0.
    pub used: Option<f64>,
    /// That limit's window: `5h`, `day`, `wk`, `mo`.
    pub window: Option<String>,
    pub resets_at: Option<i64>,
    pub stale: bool,
    /// After this the cached figure is no longer current.
    pub expires_at: Option<i64>,
    /// Freshness was already judged by the team lead, which reports only
    /// current figures as known.
    pub checked: bool,
    /// The lead's fixed name for why the figure is unknown, such as `stale`.
    pub reason: Option<String>,
}

impl Provider {
    /// The used share if it can be trusted at `now`; `None` is unknown.
    pub fn known(&self, now: i64) -> Option<f64> {
        if self.checked {
            return self.used;
        }
        if self.stale || self.expires_at.is_none_or(|e| e <= now) {
            return None;
        }
        self.used
    }
}

/// The strip's state: providers, or why there are none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    pub providers: Vec<Provider>,
    /// Why usage is unknown altogether (no openusage, nothing fetched yet).
    pub error: Option<String>,
    pub source: Source,
    pub rounds: crate::rounds::Rounds,
}

/// Where a reading came from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Source {
    /// The team lead's `board`.
    Lead,
    /// `openusage` itself.
    #[default]
    Openusage,
    /// `openusage`, after the lead's board failed with this code.
    OpenusageAfterLead(String),
    /// No answer: the read ran past its deadline or stopped without one.
    Unanswered,
}

/// Strip label for an account id: the part before `@`, with `cursor` shown
/// as Grok Build and `antigravity` as Gemini.
pub fn short_name(id: &str) -> String {
    let kind = id.split('@').next().unwrap_or(id);
    match kind {
        "cursor" => "grok build".into(),
        "antigravity" => "gemini".into(),
        other => other.into(),
    }
}

fn window_label(seconds: i64) -> String {
    match seconds {
        18_000 => "5h".into(),
        86_400 => "day".into(),
        604_800 => "wk".into(),
        2_592_000 => "mo".into(),
        s if s % 86_400 == 0 => format!("{}d", s / 86_400),
        s => format!("{}h", s / 3600),
    }
}

#[derive(Deserialize)]
struct RawDoc {
    providers: std::collections::BTreeMap<String, RawProvider>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawProvider {
    plan: Option<String>,
    #[serde(default)]
    stale: bool,
    expires_at: Option<String>,
    #[serde(default)]
    resources: std::collections::BTreeMap<String, RawResource>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawResource {
    kind: Option<String>,
    unit: Option<String>,
    utilization: Option<f64>,
    window_seconds: Option<i64>,
    resets_at: Option<String>,
}

/// Parse `openusage` output. Display names are dropped: they carry emails.
pub fn parse(json: &str) -> Result<Vec<Provider>, String> {
    let doc: RawDoc = serde_json::from_str(json).map_err(|e| format!("openusage output unreadable: {e}"))?;
    let mut out: Vec<Provider> = doc
        .providers
        .into_iter()
        .map(|(id, p)| {
            let top = p
                .resources
                .values()
                .filter(|r| r.kind.as_deref() == Some("consumption") && r.unit.as_deref() == Some("percent"))
                .filter_map(|r| r.utilization.map(|u| (u, r)))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            Provider {
                name: short_name(&id),
                id,
                plan: p.plan,
                used: top.map(|(u, _)| u.clamp(0.0, 1.0)),
                window: top.and_then(|(_, r)| r.window_seconds).map(window_label),
                resets_at: top.and_then(|(_, r)| r.resets_at.as_deref()).and_then(parse_rfc3339),
                stale: p.stale,
                expires_at: p.expires_at.as_deref().and_then(parse_rfc3339),
                checked: false,
                reason: None,
            }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(out)
}

/// Agent kinds the team lead reports usage for, besides `pi`, which runs
/// on a local model and has none. A kind the board omits is unknown.
pub const LEAD_KINDS: [&str; 5] = ["agy", "claude", "codex", "copilot", "grok"];

/// Strip label for one of the lead's window names.
fn lead_window(name: &str) -> String {
    match name {
        "session" | "geminiSession" => "sess".into(),
        "weekly" | "geminiWeekly" => "wk".into(),
        "totalUsage" => "total".into(),
        "requests" => "req".into(),
        "premiumCredits" => "premium".into(),
        "orgCredits" => "org".into(),
        other => other.into(),
    }
}

#[derive(Deserialize)]
struct RawBoard {
    schema_version: Option<i64>,
    #[serde(default)]
    usage: Option<std::collections::BTreeMap<String, RawLeadUsage>>,
}

#[derive(Deserialize)]
struct RawLeadUsage {
    state: String,
    used_percent: Option<f64>,
    window: Option<String>,
    resets_at: Option<String>,
    reason: Option<String>,
}

/// Parse the usage of the team lead's `board` JSON: one entry per agent
/// kind, sorted. A kind the usage omits is unknown; `not_applicable` kinds
/// are left out. The error is a short code: `malformed`, `board_schema`
/// (not version 1) or `no_usage` (a lead older than 2.5.0).
pub fn parse_board(json: &str) -> Result<Vec<Provider>, String> {
    let board: RawBoard = serde_json::from_str(json).map_err(|_| "malformed".to_string())?;
    if board.schema_version != Some(1) {
        return Err("board_schema".into());
    }
    let mut usage = board.usage.ok_or_else(|| "no_usage".to_string())?;
    for kind in LEAD_KINDS {
        usage.entry(kind.into()).or_insert(RawLeadUsage {
            state: "unknown".into(),
            used_percent: None,
            window: None,
            resets_at: None,
            reason: Some("missing".into()),
        });
    }
    Ok(usage
        .into_iter()
        .filter(|(_, u)| u.state != "not_applicable")
        .map(|(kind, u)| {
            let known = u.state == "known" && u.used_percent.is_some_and(|p| p.is_finite() && p >= 0.0);
            Provider {
                name: kind.clone(),
                id: kind,
                plan: None,
                used: known.then(|| (u.used_percent.unwrap_or(0.0) / 100.0).clamp(0.0, 1.0)),
                window: u.window.filter(|_| known).map(|w| lead_window(&w)),
                resets_at: u.resets_at.filter(|_| known).as_deref().and_then(parse_rfc3339),
                stale: u.reason.as_deref() == Some("stale"),
                expires_at: None,
                checked: true,
                reason: if known {
                    None
                } else {
                    Some(u.reason.unwrap_or_else(|| u.state.clone()))
                },
            }
        })
        .collect())
}

/// Read usage from the team lead's board, falling back to `openusage` when
/// the lead has no board or it fails.
pub fn read_via_lead(lead: &dyn crate::team::TeamLead, openusage_bin: &str) -> Usage {
    from_board(lead.board(), openusage_bin, None, false)
}

/// Keep access to the independent lead home read-only. A board call also supplies
/// the usage strip. Only read two homes when both have tasks to show.
pub fn read_project(
    lead: &dyn crate::team::TeamLead,
    other: Option<&dyn crate::team::TeamLead>,
    path: &std::path::Path,
    bin: &str,
) -> Usage {
    let Some(root) = crate::rounds::checkout(path) else {
        return read_via_lead(lead, bin);
    };
    if let Some(other) = other
        && lead.tasks().is_empty()
    {
        return from_board(other.board(), bin, Some(&root), true);
    }
    let mut snapshot = from_board(lead.board(), bin, Some(&root), false);
    if let Some(other) = other
        && let Ok(json) = other.board()
    {
        for (id, round) in crate::rounds::parse(&json, &root, true) {
            snapshot.rounds.entry(id).or_insert(round);
        }
    }
    snapshot
}

fn from_board(
    board: Result<String, crate::team::TeamError>,
    openusage_bin: &str,
    root: Option<&std::path::Path>,
    external: bool,
) -> Usage {
    let rounds = match (board.as_ref(), root) {
        (Ok(json), Some(root)) => crate::rounds::parse(json, root, external),
        _ => Default::default(),
    };
    let parsed = board.map_err(|e| e.code().to_string()).and_then(|j| parse_board(&j));
    let why = match parsed {
        Ok(providers) => {
            return Usage {
                providers,
                error: None,
                source: Source::Lead,
                rounds,
            };
        }
        // No lead installed is the plain openusage case, not a lead failure.
        Err(why) if why == "not_installed" => return read(openusage_bin),
        Err(why) => why,
    };
    Usage {
        source: Source::OpenusageAfterLead(why),
        rounds,
        ..read(openusage_bin)
    }
}

/// Read usage through the `openusage` CLI, which never refreshes or signs in.
pub fn read(bin: &str) -> Usage {
    let out = match Command::new(bin).output() {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Usage {
                providers: vec![],
                error: Some("openusage not found".into()),
                source: Source::Openusage,
                rounds: Default::default(),
            };
        }
        Err(e) => {
            return Usage {
                providers: vec![],
                error: Some(format!("openusage: {e}")),
                source: Source::Openusage,
                rounds: Default::default(),
            };
        }
    };
    match out.status.code() {
        Some(0) => match parse(&String::from_utf8_lossy(&out.stdout)) {
            Ok(providers) => Usage {
                providers,
                error: None,
                source: Source::Openusage,
                rounds: Default::default(),
            },
            Err(e) => Usage {
                providers: vec![],
                error: Some(e),
                source: Source::Openusage,
                rounds: Default::default(),
            },
        },
        Some(4) => Usage {
            providers: vec![],
            error: Some("openusage has fetched nothing yet".into()),
            source: Source::Openusage,
            rounds: Default::default(),
        },
        code => Usage {
            providers: vec![],
            error: Some(format!("openusage exited {code:?}")),
            source: Source::Openusage,
            rounds: Default::default(),
        },
    }
}

/// Runs usage reads on a thread of their own, one at a time, so a reader
/// that hangs never stalls the screen. A read still running past its
/// deadline reports usage as unknown; trellis starts no second read until
/// the first one ends.
#[derive(Default)]
pub struct Poller {
    rx: Option<mpsc::Receiver<Usage>>,
    started: Option<Instant>,
    timed_out: bool,
}

impl Poller {
    /// Start `read` unless a read is already running. False when one is.
    pub fn start(&mut self, now: Instant, read: impl FnOnce() -> Usage + Send + 'static) -> bool {
        if self.rx.is_some() {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // The poller may be gone by the time a slow read ends.
            let _ = tx.send(read());
        });
        self.rx = Some(rx);
        self.started = Some(now);
        self.timed_out = false;
        true
    }

    /// The finished reading, or, once per read, unknown usage when it has
    /// run past `deadline`. None while a read is in time or none runs.
    pub fn poll(&mut self, now: Instant, deadline: Duration) -> Option<Usage> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(usage) => {
                self.rx = None;
                Some(usage)
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                Some(Usage {
                    providers: vec![],
                    error: Some("usage read stopped without an answer".into()),
                    source: Source::Unanswered,
                    rounds: Default::default(),
                })
            }
            Err(mpsc::TryRecvError::Empty) => {
                let late = self.started.is_some_and(|t| now.duration_since(t) >= deadline);
                if late && !self.timed_out {
                    self.timed_out = true;
                    return Some(Usage {
                        providers: vec![],
                        error: Some(format!("usage read took over {} s", deadline.as_secs())),
                        source: Source::Unanswered,
                        rounds: Default::default(),
                    });
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_796_713_200; // 2026-12-08T07:00:00Z

    fn sample() -> Vec<Provider> {
        let json =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/openusage.json")).unwrap();
        parse(&json).unwrap()
    }

    #[test]
    fn a_reading_arrives_from_its_thread_and_only_one_runs_at_a_time() {
        let mut poller = Poller::default();
        let t0 = Instant::now();
        let (go_tx, go_rx) = mpsc::channel::<()>();
        assert!(poller.start(t0, move || {
            go_rx.recv().unwrap();
            Usage {
                error: Some("finished".into()),
                ..Usage::default()
            }
        }));
        assert!(!poller.start(t0, Usage::default), "a second read waits for the first");
        assert_eq!(poller.poll(t0, Duration::from_secs(20)), None, "still running, in time");
        go_tx.send(()).unwrap();
        let got = (0..200).find_map(|_| {
            std::thread::sleep(Duration::from_millis(5));
            poller.poll(t0, Duration::from_secs(20))
        });
        assert_eq!(got.and_then(|u| u.error).as_deref(), Some("finished"));
        assert!(poller.start(t0, Usage::default), "free again once the reading is in");
    }

    #[test]
    fn a_read_past_its_deadline_reports_unknown_once_and_blocks_a_second_read() {
        let mut poller = Poller::default();
        let t0 = Instant::now();
        let (_hold, wait) = mpsc::channel::<()>();
        poller.start(t0, move || {
            let _ = wait.recv();
            Usage::default()
        });
        let deadline = Duration::from_secs(20);
        let late = poller.poll(t0 + deadline, deadline).expect("a late read reports");
        assert!(late.providers.is_empty(), "late is unknown, never free");
        assert_eq!(late.error.as_deref(), Some("usage read took over 20 s"));
        assert_eq!(late.source, Source::Unanswered);
        assert_eq!(poller.poll(t0 + deadline * 2, deadline), None, "reported once");
        assert!(
            !poller.start(t0 + deadline * 2, Usage::default),
            "no pile of hung reads"
        );
    }

    #[test]
    fn parses_the_recorded_limits_and_picks_the_most_used_percent_limit() {
        let p = sample();
        let names: Vec<&str> = p.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["claude", "codex", "copilot", "gemini", "grok", "grok build"]);
        let claude = &p[0];
        assert_eq!(claude.used, Some(0.15), "weekly 15% beats fable 8%");
        assert_eq!(claude.window.as_deref(), Some("wk"));
        assert_eq!(claude.plan.as_deref(), Some("Plan"));
        assert_eq!(p[2].window.as_deref(), Some("mo"));
        assert_eq!(p[5].used, Some(0.28), "the usd limits are ignored");
    }

    #[test]
    fn stale_expired_or_missing_figures_are_unknown() {
        let p = sample();
        let gemini = p.iter().find(|p| p.name == "gemini").unwrap();
        assert!(gemini.stale);
        assert_eq!(gemini.known(NOW), None, "stale is unknown, never free");
        let claude = &p[0];
        assert_eq!(claude.known(NOW), Some(0.15));
        assert_eq!(claude.known(claude.expires_at.unwrap()), None, "past its expiry");
        let mut no_expiry = claude.clone();
        no_expiry.expires_at = None;
        assert_eq!(no_expiry.known(NOW), None);
        let mut no_figure = claude.clone();
        no_figure.used = None;
        assert_eq!(no_figure.known(NOW), None);
    }

    #[test]
    fn names_and_windows_read_well() {
        assert_eq!(short_name("cursor@1"), "grok build");
        assert_eq!(short_name("antigravity@1"), "gemini");
        assert_eq!(short_name("claude@1"), "claude");
        assert_eq!(window_label(18_000), "5h");
        assert_eq!(window_label(3 * 86_400), "3d");
        assert_eq!(window_label(7200), "2h");
    }

    #[test]
    fn unreadable_output_and_missing_cli_are_reported() {
        assert!(parse("{}").is_err());
        let u = read("/nonexistent/openusage");
        assert!(u.providers.is_empty());
        assert_eq!(u.error.as_deref(), Some("openusage not found"));
    }

    fn board_fixture() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/rex-team/board.json"
        ))
        .unwrap()
    }

    #[test]
    fn the_lead_s_board_gives_one_reading_per_agent_kind() {
        let p = parse_board(&board_fixture()).unwrap();
        let names: Vec<&str> = p.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["agy", "claude", "codex", "copilot", "grok"], "pi has no usage");
        let claude = &p[1];
        assert_eq!(claude.known(NOW), Some(0.15));
        assert_eq!(claude.window.as_deref(), Some("wk"));
        assert_eq!(claude.resets_at, parse_rfc3339("2026-12-14T14:59:59+00:00"));
        assert_eq!(p[3].window.as_deref(), Some("premium"));
        let agy = &p[0];
        assert_eq!(agy.known(NOW), None, "the lead's unknown is never free");
        assert_eq!(agy.reason.as_deref(), Some("stale"));
    }

    #[test]
    fn a_missing_kind_or_figure_reads_unknown() {
        let none = parse_board(r#"{"schema_version":1,"usage":{}}"#).unwrap();
        assert_eq!(none.len(), 5);
        assert!(
            none.iter()
                .all(|p| p.known(NOW).is_none() && p.reason.as_deref() == Some("missing"))
        );
        let odd = parse_board(
            r#"{"schema_version":1,"usage":{"claude":{"state":"known","used_percent":null,"window":"weekly","resets_at":null,"reason":null}}}"#,
        )
        .unwrap();
        let claude = odd.iter().find(|p| p.name == "claude").unwrap();
        assert_eq!(claude.known(NOW), None, "known without a figure is unknown");
        assert_eq!(claude.window, None);
        assert_eq!(parse_board("not json").unwrap_err(), "malformed");
    }

    #[test]
    fn a_board_without_usage_or_of_another_version_is_refused() {
        assert_eq!(
            parse_board(r#"{"schema_version":1,"projects":[]}"#).unwrap_err(),
            "no_usage"
        );
        assert_eq!(
            parse_board(r#"{"schema_version":2,"usage":{}}"#).unwrap_err(),
            "board_schema"
        );
        assert_eq!(parse_board(r#"{"usage":{}}"#).unwrap_err(), "board_schema");
    }

    /// Stands in for the rex-team CLI (a process boundary); only `board` is used.
    struct BoardLead(Option<String>);

    impl crate::team::TeamLead for BoardLead {
        fn up(&self, _: &str, _: &std::path::Path) -> Result<crate::team::UpOut, crate::team::TeamError> {
            unreachable!()
        }
        fn spawn(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &crate::team::Stop,
        ) -> Result<crate::team::SpawnOut, crate::team::TeamError> {
            unreachable!()
        }
        fn assign(
            &self,
            _: &str,
            _: &str,
            _: &std::path::Path,
            _: &crate::team::Stop,
        ) -> Result<(), crate::team::TeamError> {
            unreachable!()
        }
        fn status(&self, _: &str) -> Result<crate::team::StatusOut, crate::team::TeamError> {
            unreachable!()
        }
        fn down(&self, _: &str) -> Result<crate::team::DownOut, crate::team::TeamError> {
            unreachable!()
        }
        fn retro(&self, _: &str, _: &std::path::Path) -> Result<(), crate::team::TeamError> {
            unreachable!()
        }
        fn tasks(&self) -> Vec<String> {
            vec![]
        }
        fn board(&self) -> Result<String, crate::team::TeamError> {
            match &self.0 {
                Some(json) => Ok(json.clone()),
                None => Err(crate::team::TeamError::Failed {
                    code: "usage_error".into(),
                    message: "invalid choice: 'board'".into(),
                }),
            }
        }
    }

    #[test]
    fn a_read_only_lead_round_arrives_with_the_same_usage_poll() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let Some(main) = crate::rounds::checkout(root) else {
            return;
        };
        let json = serde_json::json!({"schema_version":1, "usage":{}, "projects":[{"repo":main,
            "tasks":[{"task":"fix45","stage":"needs-human"}]}]});
        let other = BoardLead(Some(json.to_string()));
        let result = read_project(&BoardLead(None), Some(&other), root, "/nonexistent/openusage");
        assert_eq!(result.source, Source::Lead);
        assert!(result.rounds["fix45"].needs_you);
        assert!(result.rounds["fix45"].detail[0].contains("read only"));
        let failed = read_project(&BoardLead(None), None, root, "/nonexistent/openusage");
        assert!(failed.rounds.is_empty());
    }

    #[test]
    fn usage_comes_from_the_lead_and_falls_back_to_openusage() {
        let missing = "/nonexistent/openusage";
        let lead = read_via_lead(&BoardLead(Some(board_fixture())), missing);
        assert_eq!(lead.source, Source::Lead);
        assert_eq!(lead.error, None);
        assert_eq!(lead.providers.len(), 5);
        let old = read_via_lead(&BoardLead(None), missing);
        assert_eq!(old.source, Source::OpenusageAfterLead("usage_error".into()));
        assert_eq!(old.error.as_deref(), Some("openusage not found"));
        let bad = read_via_lead(&BoardLead(Some("{".into())), missing);
        assert_eq!(bad.source, Source::OpenusageAfterLead("malformed".into()));
        let older = read_via_lead(
            &BoardLead(Some(r#"{"schema_version":1,"projects":[]}"#.into())),
            missing,
        );
        assert_eq!(older.source, Source::OpenusageAfterLead("no_usage".into()));
        assert_eq!(older.error.as_deref(), Some("openusage not found"));
    }

    #[test]
    fn with_no_lead_installed_usage_is_plain_openusage_not_a_lead_failure() {
        let absent = crate::team::CliTeam {
            bin: "/nonexistent/rex-team.sh".into(),
            home: std::env::temp_dir(),
            openusage: None,
            safe: true,
        };
        let usage = read_via_lead(&absent, "/nonexistent/openusage");
        assert_eq!(usage.source, Source::Openusage);
        assert_eq!(usage.error.as_deref(), Some("openusage not found"));
    }
}
