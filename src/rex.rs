//! Rex, reached through its CLI. Everything trellis asks of Rex goes through
//! the `Rex` trait so tests run a fake; `CliRex` is the real one.

use std::fmt;
use std::path::PathBuf;
use std::process::Command;

use serde::Deserialize;

use crate::status::{Records, RexEvent, parse_event_line, parse_program_status};

/// Per-call deadline for the rex CLI; a hung server must not freeze the board.
pub const REX_TIMEOUT: &str = "3s";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockInfo {
    pub block_id: String,
    pub label: String,
    pub window_id: Option<String>,
}

/// A new tab (Rex window) running one program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabSpec {
    /// Block label: how trellis finds the tab again.
    pub label: String,
    /// Window label: what the user sees on the tab.
    pub window_label: String,
    pub cwd: PathBuf,
    pub argv: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub block_id: String,
    /// Set when the tab opened but a cosmetic step (its label) failed.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RexError {
    NotInstalled,
    Failed { message: String },
    BadOutput { detail: String },
}

impl fmt::Display for RexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => write!(f, "rex CLI not found on PATH. Run trellis inside Rex."),
            Self::Failed { message } => write!(f, "rex: {message}"),
            Self::BadOutput { detail } => write!(f, "rex returned output trellis cannot read ({detail})."),
        }
    }
}

impl std::error::Error for RexError {}

/// Rex calls take `session: None` for trellis's own session, or a team's
/// session id: a block in another session is only reachable through it.
pub trait Rex {
    /// Blocks in a session.
    fn list_blocks_in(&self, session: Option<&str>) -> Result<Vec<BlockInfo>, RexError>;
    /// Blocks in trellis's own session.
    fn list_blocks(&self) -> Result<Vec<BlockInfo>, RexError> {
        self.list_blocks_in(None)
    }
    /// Open a tab without taking focus; returns the new block.
    fn open_tab(&self, spec: &TabSpec) -> Result<Opened, RexError>;
    /// Focus a block and make its window active within its session.
    fn focus(&self, session: Option<&str>, block_id: &str) -> Result<(), RexError>;
    /// Ask the app showing trellis to show another session.
    fn show_session(&self, session_id: &str) -> Result<(), RexError>;
    /// A block's current Program Status records.
    fn program_status(&self, session: Option<&str>, block_id: &str) -> Result<Records, RexError>;
    /// Close a block in trellis's own session.
    fn close(&self, block_id: &str) -> Result<(), RexError>;
    /// Close a whole session: a team's, once its lead has run `down`.
    fn destroy_session(&self, session_id: &str) -> Result<(), RexError>;
}

#[derive(Deserialize)]
struct ListBlocks {
    blocks: Vec<RawBlock>,
}

#[derive(Deserialize)]
struct RawBlock {
    block_id: String,
    #[serde(default)]
    label: String,
    window_id: Option<String>,
}

pub fn parse_list_blocks(json: &str) -> Result<Vec<BlockInfo>, RexError> {
    let v: ListBlocks = serde_json::from_str(json).map_err(|e| RexError::BadOutput { detail: e.to_string() })?;
    Ok(v.blocks
        .into_iter()
        .map(|b| BlockInfo {
            block_id: b.block_id,
            label: b.label,
            window_id: b.window_id,
        })
        .collect())
}

#[derive(Deserialize)]
struct RunResult {
    window_id: String,
    block_ids: Vec<String>,
}

/// Parse `rex run --json`: the new window and its single block.
pub fn parse_run(json: &str) -> Result<(String, String), RexError> {
    let v: RunResult = serde_json::from_str(json).map_err(|e| RexError::BadOutput { detail: e.to_string() })?;
    let block = v.block_ids.into_iter().next().ok_or_else(|| RexError::BadOutput {
        detail: "no block_ids".into(),
    })?;
    Ok((v.window_id, block))
}

/// The real Rex, anchored on trellis's own pane (`REX_BLOCK`) so every call
/// targets the session trellis runs in.
pub struct CliRex {
    pub anchor: String,
    pub bin: String,
}

impl CliRex {
    /// `None` outside Rex: the board still works, dispatch does not.
    pub fn from_env() -> Option<Self> {
        let anchor = std::env::var("REX_BLOCK").ok().filter(|v| !v.is_empty())?;
        Some(Self {
            anchor,
            bin: "rex".into(),
        })
    }

    fn run(&self, args: &[&str]) -> Result<String, RexError> {
        self.run_in(None, args)
    }

    fn run_in(&self, session: Option<&str>, args: &[&str]) -> Result<String, RexError> {
        let mut full = vec!["-s", session.unwrap_or(&self.anchor)];
        full.extend_from_slice(args);
        self.run_bare(&full)
    }

    /// A rex call with no session flag: `client inspect` and `block inspect` refuse `-s`.
    fn run_bare(&self, args: &[&str]) -> Result<String, RexError> {
        let out = Command::new(&self.bin)
            .args(["--autostart=false", "--timeout", REX_TIMEOUT])
            .args(args)
            .output()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => RexError::NotInstalled,
                _ => RexError::Failed { message: e.to_string() },
            })?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let first = err
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("failed with no message");
            return Err(RexError::Failed {
                message: first.strip_prefix("Error: ").unwrap_or(first).to_string(),
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn api(&self, method: &str, args: serde_json::Value) -> Result<String, RexError> {
        self.api_in(None, method, args)
    }

    fn api_in(&self, session: Option<&str>, method: &str, args: serde_json::Value) -> Result<String, RexError> {
        self.run_in(session, &["api", "call", method, &args.to_string()])
    }

    /// The clients to ask for `session.select`: the owner of trellis's own
    /// block when it can, otherwise every client on trellis's session that can.
    fn selecting_clients(&self) -> Result<Vec<String>, RexError> {
        let can_select = |client: &str| {
            self.run_bare(&["client", "inspect", client, "--json"])
                .ok()
                .and_then(|out| serde_json::from_str::<serde_json::Value>(&out).ok())
                .is_some_and(|v| declares_action(&v, "session.select"))
        };
        let inspect = self.run_bare(&["block", "inspect", &self.anchor, "--json"])?;
        let owner = serde_json::from_str::<serde_json::Value>(&inspect)
            .ok()
            .and_then(|v| v["block"]["owner"].as_str().map(String::from));
        if let Some(owner) = owner.filter(|o| can_select(o)) {
            return Ok(vec![owner]);
        }
        let listed = self.api("session.list_clients", serde_json::json!({}))?;
        let v: serde_json::Value =
            serde_json::from_str(&listed).map_err(|e| RexError::BadOutput { detail: e.to_string() })?;
        Ok(v["clients"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["client_id"].as_str().map(String::from))
            .filter(|c| can_select(c))
            .collect())
    }
}

/// Whether a `client inspect --json` result lists `action`.
pub fn declares_action(inspect: &serde_json::Value, action: &str) -> bool {
    inspect["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|a| a["name"] == action)
}

impl Rex for CliRex {
    fn list_blocks_in(&self, session: Option<&str>) -> Result<Vec<BlockInfo>, RexError> {
        parse_list_blocks(&self.api_in(session, "session.list_blocks", serde_json::json!({}))?)
    }

    fn open_tab(&self, spec: &TabSpec) -> Result<Opened, RexError> {
        let cwd = spec.cwd.to_string_lossy();
        let mut args = vec![
            "run",
            "--json",
            "--focus=false",
            "--label",
            &spec.label,
            "--cwd",
            &cwd,
            "--",
        ];
        args.extend(spec.argv.iter().map(String::as_str));
        let (window_id, block_id) = parse_run(&self.run(&args)?)?;
        let warning = self
            .api(
                "session.set_window_label",
                serde_json::json!({ "window_id": window_id, "label": spec.window_label }),
            )
            .err()
            .map(|e| format!("tab opened, but naming it failed: {e}"));
        Ok(Opened { block_id, warning })
    }

    fn focus(&self, session: Option<&str>, block_id: &str) -> Result<(), RexError> {
        self.api_in(
            session,
            "session.focus_block",
            serde_json::json!({ "block_id": block_id }),
        )
        .map(|_| ())
    }

    fn show_session(&self, session_id: &str) -> Result<(), RexError> {
        let clients = self.selecting_clients()?;
        if clients.is_empty() {
            return Err(RexError::Failed {
                message: "no app on this session can switch sessions".into(),
            });
        }
        for client in clients {
            let args = serde_json::json!({
                "client_id": client,
                "action": "session.select",
                "args": { "session_id": session_id },
                "origin": "api",
            });
            self.api("client.perform", args)?;
        }
        Ok(())
    }

    fn program_status(&self, session: Option<&str>, block_id: &str) -> Result<Records, RexError> {
        let out = self.run_in(session, &["block", "call", "-b", block_id, "program_status"])?;
        parse_program_status(&out).map_err(|detail| RexError::BadOutput { detail })
    }

    fn close(&self, block_id: &str) -> Result<(), RexError> {
        self.run(&["block", "close", block_id]).map(|_| ())
    }

    fn destroy_session(&self, session_id: &str) -> Result<(), RexError> {
        self.api_in(
            Some(session_id),
            "session.destroy",
            serde_json::json!({ "session_id": session_id }),
        )
        .map(|_| ())
    }
}

impl CliRex {
    /// argv for the event stream that keeps agent status live. `--all`
    /// carries every session's block events, teams' sessions included.
    /// trellis's own session id.
    pub fn own_session(&self) -> Result<String, RexError> {
        let view = self.api("session.view", serde_json::json!({}))?;
        serde_json::from_str::<serde_json::Value>(&view)
            .ok()
            .and_then(|v| v["session_id"].as_str().map(String::from))
            .ok_or_else(|| RexError::BadOutput {
                detail: "session.view has no session_id".into(),
            })
    }

    pub fn events_argv(&self) -> Vec<String> {
        [
            &self.bin,
            "--autostart=false",
            "--timeout",
            REX_TIMEOUT,
            "events",
            "--all",
            "--json",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    }
}

/// A running `rex events` process whose parsed events arrive on a channel.
/// The channel disconnects when the stream ends; dropping this kills the process.
pub struct EventStream {
    child: std::process::Child,
    pub rx: std::sync::mpsc::Receiver<RexEvent>,
}

impl EventStream {
    pub fn spawn(argv: &[String]) -> std::io::Result<Self> {
        use std::io::BufRead;
        let (program, args) = argv
            .split_first()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no event command to run"))?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("rex events has no stdout"))?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Some(ev) = parse_event_line(&line)
                    && tx.send(ev).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self { child, rx })
    }
}

impl Drop for EventStream {
    fn drop(&mut self) {
        // The process may already have exited; either way nothing is left running.
        if self.child.kill().is_ok() {
            let _reaped = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_list_blocks_and_run_results() {
        let list = r#"{"blocks":[{"block_id":"block:a","label":"shell","window_id":"window:1","owner":"c"},
            {"block_id":"block:b","label":"trellis:demo-x","placement":"placed"},{"block_id":"block:c"}]}"#;
        let blocks = parse_list_blocks(list).unwrap();
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[1].label, "trellis:demo-x");
        assert_eq!(blocks[1].window_id, None);
        assert_eq!(blocks[2].label, "");
        let run = r#"{"window_id":"window:9","block_ids":["block:z"],"revision":77}"#;
        assert_eq!(parse_run(run).unwrap(), ("window:9".to_string(), "block:z".to_string()));
    }

    #[test]
    fn rejects_unexpected_output() {
        assert!(matches!(parse_list_blocks("[]"), Err(RexError::BadOutput { .. })));
        assert!(matches!(
            parse_run(r#"{"window_id":"w","block_ids":[]}"#),
            Err(RexError::BadOutput { .. })
        ));
    }

    #[test]
    fn an_empty_event_command_is_an_error() {
        let err = EventStream::spawn(&[]).err().expect("nothing to run");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    }

    #[test]
    fn event_stream_delivers_parsed_events_then_disconnects() {
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rex/events.jsonl");
        let stream = EventStream::spawn(&["cat".to_string(), fixture.to_string()]).unwrap();
        let events: Vec<RexEvent> = stream.rx.iter().collect();
        let kinds: Vec<&str> = events
            .iter()
            .map(|e| match e {
                RexEvent::StatusChanged { status, .. } if status.state == crate::status::AgentState::Working => {
                    "working"
                }
                RexEvent::StatusChanged { .. } => "changed",
                RexEvent::StatusRemoved { .. } => "removed",
                RexEvent::BlockClosed { .. } => "closed",
                RexEvent::ViewChanged { .. } => "view",
            })
            .collect();
        assert_eq!(kinds, ["working", "changed", "view", "view", "closed"]);
    }

    #[test]
    fn finds_declared_actions_in_client_inspect_output() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"client":{},"actions":[{"name":"pane.split"},{"name":"session.select","args":{}}]}"#,
        )
        .unwrap();
        assert!(declares_action(&v, "session.select"));
        assert!(!declares_action(&v, "session.next"));
        assert!(!declares_action(&serde_json::json!({}), "session.select"));
    }

    #[test]
    fn missing_rex_binary_is_reported() {
        let rex = CliRex {
            anchor: "block:x".into(),
            bin: "/nonexistent/rex".into(),
        };
        assert_eq!(rex.list_blocks(), Err(RexError::NotInstalled));
    }
}
