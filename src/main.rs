use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event};
use trellis::app::{Agent, App, Command, Load, Tone};
use trellis::cli::{Cli, RunArgs};
use trellis::dispatch::{AgentProgram, Dispatcher, Outcome, TeamCfg};
use trellis::rex::{CliRex, EventStream};
use trellis::source::{BeanSource, CliSource, Project};
use trellis::team::{self, CliTeam, Started, Stop};
use trellis::time::now_epoch;
use trellis::ui;

const USAGE: &str = "trellis — a board for a beans project

Usage: trellis [--demo] [--tree] [--select BEAN_ID] [PROJECT_DIR]
       trellis rex-snippet

PROJECT_DIR defaults to the current directory; trellis looks for .beans.yml
there and in its parents, as beans does.

Enter on a bean starts an agent team through the Rex team lead, in any
project inside a git repository; Enter again jumps to it. Settings:
  TRELLIS_TEAM_BIN    team lead CLI (default: coding-policy's rex-team.sh, from
                      ~/projects/coding-policy or its Codex ACR install)
  TRELLIS_TEAM_HOME   its state home (default ~/.local/state/trellis/rex-team)
  TRELLIS_ROUND_HOME  read-only lead board (default ~/.rex-team, empty disables)
  TRELLIS_TEAM_SAFE   0 starts workers allow-all, with no approval prompts
                      (default: they keep their prompts, shown as NEEDS YOU)
  TRELLIS_TEAM_AGENT  the developer's agent (default claude)

--demo            Enter opens a stand-in agent that calls no model, to try
                  trellis without agents.
--tree            start in the tree by parent (milestone, epic, task); t switches.
--select BEAN_ID  start with that bean selected.
--team            accepted for older bindings; teams are the default.

rex-snippet       print the lines that add trellis to Rex's command palette,
                  for you to put in ~/.config/rex/init.lua.

Keys: arrows or j/k move, Enter start/jump, n next waiting, X X close agent,
Tab next section, 1-6 or a tile click filter, z show done, r reload, ? keys, q quit.";

/// How often trellis checks the bean files for changes.
const POLL: Duration = Duration::from_secs(1);
/// How long the intro animation runs.
const INTRO: Duration = Duration::from_millis(700);
/// How often trellis re-reads `openusage` (which only reads its own cache).
const USAGE_EVERY: Duration = Duration::from_secs(60);
/// How long a usage read may run before the strip says usage is unknown.
const USAGE_DEADLINE: Duration = Duration::from_secs(20);
/// How often trellis retries the Rex event stream after it ends.
const RETRY: Duration = Duration::from_secs(10);

/// Local UTC offset in seconds from `date +%z`, or 0 if it cannot be read.
fn local_offset() -> i64 {
    let out = std::process::Command::new("date").arg("+%z").output();
    let text = out
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    text.as_deref().and_then(trellis::time::parse_utc_offset).unwrap_or(0)
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Turn mouse reporting on or off. A failure only costs clicks, so it is
/// reported and trellis carries on.
fn set_mouse(on: bool) {
    use ratatui::crossterm::{
        event::{DisableMouseCapture, EnableMouseCapture},
        execute,
    };
    let mut out = std::io::stdout();
    let done = if on {
        execute!(out, EnableMouseCapture)
    } else {
        execute!(out, DisableMouseCapture)
    };
    if let Err(e) = done {
        eprintln!(
            "trellis: could not switch mouse reporting {}: {e}",
            if on { "on" } else { "off" }
        );
    }
}

fn team_home() -> PathBuf {
    std::env::var_os("TRELLIS_TEAM_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/state/trellis/rex-team"))
}

fn team_client(state: PathBuf) -> CliTeam {
    CliTeam {
        bin: std::env::var_os("TRELLIS_TEAM_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| team::default_lead(&home())),
        home: state,
        openusage: std::env::var_os("TRELLIS_OPENUSAGE_BIN").map(PathBuf::from),
        safe: team::safe_setting(std::env::var("TRELLIS_TEAM_SAFE").ok().as_deref()),
    }
}

fn team_cfg() -> TeamCfg {
    let state = team_home();
    let agent = std::env::var("TRELLIS_TEAM_AGENT").unwrap_or_else(|_| "claude".into());
    TeamCfg {
        lead: Arc::new(team_client(state.clone())),
        agent,
        brief_dir: state.join("briefs"),
    }
}

fn rex_snippet() -> ExitCode {
    let lines = std::env::current_exe()
        .map_err(|e| format!("could not find the running trellis: {e}"))
        .and_then(|exe| trellis::snippet::snippet(&exe, Path::new(env!("CARGO_MANIFEST_DIR"))));
    match lines {
        Ok(lines) => {
            print!("{lines}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("trellis rex-snippet: {message}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let RunArgs {
        demo,
        tree,
        select,
        dir,
    } = match trellis::cli::parse(std::env::args().skip(1)) {
        Ok(Cli::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Cli::Version) => {
            println!("trellis {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Cli::RexSnippet) => return rex_snippet(),
        Ok(Cli::Run(run)) => run,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    if !dir.is_dir() {
        eprintln!(
            "{} is not a directory. Pass a beans project directory, such as trellis ~/src/my-project.",
            dir.display()
        );
        return ExitCode::from(2);
    }

    let mut terminal = ratatui::init();
    // Clicks on the count tiles filter the board. A panic must give the mouse
    // back too, or the shell receives mouse reports as text.
    let restore_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        set_mouse(false);
        restore_hook(info);
    }));
    set_mouse(true);
    let result = run(&mut terminal, &dir, (!demo).then(team_cfg), tree, select);
    set_mouse(false);
    ratatui::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("trellis stopped: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(
    terminal: &mut ratatui::DefaultTerminal,
    dir: &Path,
    team: Option<TeamCfg>,
    tree: bool,
    mut select: Option<String>,
) -> std::io::Result<()> {
    let theme = trellis::theme::Theme::detect();
    let tz_offset = local_offset();
    let open = |dir: &Path| {
        let (mut app, src) = match Project::discover(dir) {
            Ok(project) => (App::new(&project), Some(CliSource::new(project))),
            Err(e) => (App::without_project(&dir.display().to_string(), e), None),
        };
        app.theme = theme;
        app.tz_offset = tz_offset;
        app.selection.tree = tree;
        (app, src)
    };
    let (mut app, mut source) = open(dir);
    // Dispatch needs Rex; outside it the board still works.
    let dispatcher = |src: &Option<CliSource>| {
        let root = src.as_ref()?.project.root.clone();
        Some(Dispatcher::new(
            CliRex::from_env()?,
            AgentProgram::fake(),
            root,
            team.clone(),
        ))
    };
    let mut dispatch = dispatcher(&source);
    app.own_session = dispatch.as_ref().and_then(|d| d.rex.own_session().ok());
    terminal.draw(|f| ui::render(f, &mut app, now_epoch()))?;

    let mut fingerprint = None;
    let mut last_poll: Option<Instant> = None;
    let mut reload = true;
    // Agent status streams from `rex events --all`; while the stream is down,
    // agents are polled each POLL and the stream is retried each RETRY.
    let mut stream: Option<EventStream> = None;
    let mut last_stream_try: Option<Instant> = None;
    let mut relist = true;
    // A team starts off the UI loop: `spawn` can wait minutes for the agent.
    let (started_tx, started_rx) = mpsc::channel::<(String, Started)>();
    let mut starting: Option<Arc<Stop>> = None;
    // The counts and the bar grow in over INTRO after the first good load.
    let mut intro: Option<Instant> = None;
    let usage_bin = std::env::var("TRELLIS_OPENUSAGE_BIN").unwrap_or_else(|_| "openusage".into());
    let mut last_usage: Option<Instant> = None;
    // Usage is read off the UI loop: a lead or openusage that hangs must not
    // freeze the screen.
    let mut usage_reads = trellis::usage::Poller::default();
    let other_home = std::env::var_os("TRELLIS_ROUND_HOME")
        .or_else(|| std::env::var_os("REX_TEAM_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".rex-team"));
    let other =
        (other_home != team_home() && !other_home.as_os_str().is_empty()).then(|| Arc::new(team_client(other_home)));
    let interval = if team.is_some() {
        Duration::from_secs(10)
    } else {
        USAGE_EVERY
    };
    loop {
        let now = now_epoch();
        if last_usage.is_none_or(|t| t.elapsed() >= interval) {
            let bin = usage_bin.clone();
            let started = match &team {
                Some(cfg) => {
                    let lead = cfg.lead.clone();
                    let root = source
                        .as_ref()
                        .map(|s| s.project.root.clone())
                        .unwrap_or_else(|| dir.to_path_buf());
                    let other = other.clone();
                    usage_reads.start(Instant::now(), move || {
                        trellis::usage::read_project(
                            lead.as_ref(),
                            other
                                .as_deref()
                                .filter(|c| c.home.is_dir())
                                .map(|c| c as &dyn team::TeamLead),
                            &root,
                            &bin,
                        )
                    })
                }
                None => usage_reads.start(Instant::now(), move || trellis::usage::read(&bin)),
            };
            if started {
                last_usage = Some(Instant::now());
            }
        }
        if let Some(usage) = usage_reads.poll(Instant::now(), USAGE_DEADLINE) {
            let was = app.usage.as_ref().map(|u| u.source.clone());
            if was.as_ref() != Some(&usage.source) {
                let line = match &usage.source {
                    trellis::usage::Source::OpenusageAfterLead(code) => Some((
                        trellis::app::Mark::Error,
                        format!("usage: team board failed ({code}), read openusage"),
                    )),
                    trellis::usage::Source::Unanswered => Some((
                        trellis::app::Mark::Error,
                        format!("usage unknown: {}", usage.error.as_deref().unwrap_or("no answer")),
                    )),
                    trellis::usage::Source::Lead if team.is_some() => {
                        Some((trellis::app::Mark::Idle, "usage: from the team board".to_string()))
                    }
                    _ => None,
                };
                if let Some((mark, text)) = line {
                    app.log(now, mark, "", text);
                }
            }
            app.usage = Some(usage);
            app.rebuild(now);
        }
        if intro.is_none() && app.load == Load::Ready {
            intro = Some(Instant::now());
        }
        app.anim = intro.map_or(0.0, |i| (i.elapsed().as_secs_f32() / INTRO.as_secs_f32()).min(1.0));
        while let Ok((bean, started)) = started_rx.try_recv() {
            starting = None;
            relist = true;
            if let Some(agent) = app.cancelled_start(&bean, &started) {
                if let Some(d) = &dispatch {
                    close_agent(d, &mut app, &bean, &agent, now);
                }
                continue;
            }
            if let (
                Some(d),
                Started::Ready { task, session, block }
                | Started::Partial {
                    task,
                    session,
                    block: Some(block),
                    ..
                },
            ) = (&dispatch, &started)
            {
                d.remember(task, session, block);
            }
            app.apply_started(&bean, started, now);
        }
        if let Some(d) = &dispatch {
            if stream.is_none() && last_stream_try.is_none_or(|t| t.elapsed() >= RETRY) {
                last_stream_try = Some(Instant::now());
                stream = EventStream::spawn(&d.rex.events_argv()).ok();
                relist = true;
            }
            if let Some(s) = &stream {
                loop {
                    match s.rx.try_recv() {
                        Ok(ev) => relist |= app.on_rex_event(ev, now),
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            stream = None;
                            break;
                        }
                    }
                }
            }
        }
        if let Some(src) = &source {
            if last_poll.is_none_or(|t| t.elapsed() >= POLL) {
                last_poll = Some(Instant::now());
                relist |= stream.is_none();
                let fp = src.project.fingerprint();
                if fp != fingerprint {
                    fingerprint = fp;
                    reload = true;
                } else {
                    app.confirm_fresh(now);
                }
            }
            if reload {
                reload = false;
                app.apply_load(src.load(), now);
                if let Some(id) = select.take() {
                    app.select_bean(&id);
                }
            }
        }
        if relist && let Some(d) = &dispatch {
            relist = false;
            app.set_agents(d.agent_tabs(), now);
        }
        terminal.draw(|f| ui::render(f, &mut app, now_epoch()))?;
        let tick = if app.anim < 1.0 {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(250)
        };
        if event::poll(tick)?
            && let Some(command) = match event::read()? {
                Event::Key(key) => Some(app.on_key(key)),
                Event::Mouse(mouse) => Some(app.on_mouse(mouse)),
                _ => None,
            }
        {
            let now = now_epoch();
            match command {
                Some(Command::Quit) => return Ok(()),
                Some(Command::Reload) if source.is_none() => {
                    (app, source) = open(dir);
                    dispatch = dispatcher(&source);
                    app.own_session = dispatch.as_ref().and_then(|d| d.rex.own_session().ok());
                    stream = None;
                    relist = true;
                }
                Some(Command::Reload) => {
                    reload = true;
                    relist = true;
                }
                Some(Command::Activate) => match (&dispatch, app.selected_card()) {
                    (Some(d), Some((card, section))) => {
                        let id = card.id.clone();
                        let title = card.title.clone();
                        let outcome = if app.resumable(&id) && app.launching.is_none() {
                            // A partial team whose worker is ready now: run the start again;
                            // the lead reuses the session and the worker, and sends the brief.
                            match team::task_id(&id) {
                                Some(task) => Outcome::Launch { task },
                                None => Outcome::Refused(format!("{id} does not fit a team task name.")),
                            }
                        } else if let Some(session) = app.pending_teams.get(&id).cloned() {
                            match app.agents.get(&id) {
                                Some(agent) => d.jump(agent),
                                None => match d.show_team(&session) {
                                    Ok(()) => Outcome::Jumped {
                                        block_id: String::new(),
                                        warning: None,
                                    },
                                    Err(e) => Outcome::Failed(format!("Could not open the team's session: {e}")),
                                },
                            }
                        } else {
                            d.activate(card, section, app.launching.is_some())
                        };
                        if let (Outcome::Launch { task }, Some(cfg), Some(src)) = (&outcome, &d.team, &source) {
                            let brief = team::brief(task, &id, &title, &src.body(&id));
                            let (cfg, task, root, tx, bean) =
                                (cfg.clone(), task.clone(), d.cwd.clone(), started_tx.clone(), id.clone());
                            let stop = Arc::new(Stop::after(team::START_LIMIT));
                            starting = Some(stop.clone());
                            std::thread::spawn(move || {
                                let started = team::start(
                                    cfg.lead.as_ref(),
                                    &task,
                                    &root,
                                    &cfg.agent,
                                    &brief,
                                    &cfg.brief_dir,
                                    &stop,
                                );
                                // The UI may have quit; a closed channel has no one to tell.
                                let _ignored = tx.send((bean, started));
                            });
                        }
                        app.apply_outcome(&id, outcome, now);
                        relist = true;
                    }
                    (None, _) => app.notify("Starting agents needs Rex: run trellis in a Rex pane.", Tone::Warn, now),
                    (_, None) => {}
                },
                Some(Command::NextNeedsYou) => {
                    let target = app.next_needs_you();
                    let agent = target.and_then(|block| app.agents.values().find(|a| a.block_id == block).cloned());
                    match (&dispatch, agent) {
                        (_, None)
                            if app
                                .selection
                                .selected
                                .as_ref()
                                .and_then(|id| app.round(id))
                                .is_some_and(|r| r.needs_you) =>
                        {
                            app.detail.open = true;
                            app.detail.scroll = 0;
                        }
                        (Some(d), Some(agent)) => {
                            let bean = app.selection.selected.clone().unwrap_or_default();
                            let outcome = d.jump(&agent);
                            app.apply_outcome(&bean, outcome, now);
                        }
                        (None, _) => app.notify("Agents need Rex: run trellis in a Rex pane.", Tone::Warn, now),
                        (_, None) => app.notify("No agent needs you.", Tone::Info, now),
                    }
                }
                Some(Command::Close) => {
                    let bean = app.selection.selected.clone().unwrap_or_default();
                    if let (Some(d), Some(agent)) = (&dispatch, app.closable(&bean)) {
                        close_agent(d, &mut app, &bean, &agent, now);
                    }
                    relist = true;
                }
                Some(Command::CancelStart) => {
                    if let Some(stop) = &starting {
                        stop.cancel();
                    }
                    app.notify("Cancelling the start, then closing what it opened…", Tone::Info, now);
                }
                None => {}
            }
        }
    }
}

/// Close an agent, saving a closing note first when the lead asked for one.
fn close_agent(d: &Dispatcher<CliRex>, app: &mut App, bean: &str, agent: &Agent, now: i64) {
    let result = if app.retro_needed.contains(bean) {
        let title = app.selected_card().map(|(c, _)| c.title.clone()).unwrap_or_default();
        let state = agent
            .status()
            .map_or_else(|| "unknown".to_string(), |s| format!("{:?}", s.state).to_lowercase());
        let task = agent.task.clone().unwrap_or_default();
        d.close_with_retro(agent, &team::closing_note(&task, bean, &title, &state))
    } else {
        d.close(agent)
    };
    app.apply_closed(bean, result, now);
}
