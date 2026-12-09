//! Agent status from Rex's Program Status Protocol (OSC 7501): records read
//! with the `program_status` block method and kept current by the
//! `program_status_changed` / `program_status_removed` events.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::time::parse_rfc3339;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentState {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
}

impl AgentState {
    /// Unknown states read as idle, as the protocol asks.
    pub fn parse(s: &str) -> Self {
        match s {
            "working" => Self::Working,
            "done" => Self::Done,
            "blocked" => Self::Blocked,
            "error" => Self::Error,
            _ => Self::Idle,
        }
    }

    /// Blocked and failed agents need the user.
    pub fn needs_you(&self) -> bool {
        matches!(self, Self::Blocked | Self::Error)
    }
}

/// One status record, as trellis uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramStatus {
    pub state: AgentState,
    /// What a blocked program waits for: permission, question or auth.
    pub kind: Option<String>,
    pub msg: Option<String>,
    pub app: Option<String>,
    /// Epoch seconds by the Rex server's clock; 0 when missing.
    pub updated_at: i64,
}

#[derive(Deserialize)]
struct RawRecord {
    #[serde(default)]
    id: String,
    state: Option<String>,
    kind: Option<String>,
    msg: Option<String>,
    effective_app: Option<String>,
    app: Option<String>,
    updated_at: Option<String>,
}

impl RawRecord {
    fn into_status(self) -> (String, ProgramStatus) {
        let kind = self
            .kind
            .filter(|k| matches!(k.as_str(), "permission" | "question" | "auth"));
        let status = ProgramStatus {
            state: AgentState::parse(self.state.as_deref().unwrap_or("idle")),
            kind,
            msg: self.msg.filter(|m| !m.is_empty()),
            app: self.effective_app.or(self.app),
            updated_at: self.updated_at.as_deref().and_then(parse_rfc3339).unwrap_or(0),
        };
        (self.id, status)
    }
}

/// A block's status records by id (`""` is the root record).
pub type Records = BTreeMap<String, ProgramStatus>;

/// Parse the `program_status` block method result.
pub fn parse_program_status(json: &str) -> Result<Records, String> {
    #[derive(Deserialize)]
    struct Result {
        records: Vec<RawRecord>,
    }
    let r: Result = serde_json::from_str(json).map_err(|e| format!("unreadable program_status: {e}"))?;
    Ok(r.records.into_iter().map(RawRecord::into_status).collect())
}

/// The one status a card shows: a record that needs the user wins, then the
/// root record, then the most recently updated one.
pub fn effective(records: &Records) -> Option<&ProgramStatus> {
    records
        .values()
        .filter(|s| s.state.needs_you())
        .max_by_key(|s| s.updated_at)
        .or_else(|| records.get(""))
        .or_else(|| records.values().max_by_key(|s| s.updated_at))
}

/// An agent tab working on a bean, with its latest status records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Agent {
    pub block_id: String,
    pub records: Records,
    /// The team's Rex session, for an agent that is a team worker; `None`
    /// for a tab in trellis's own session.
    pub session: Option<String>,
    /// The team lead's task id, for a team worker.
    pub task: Option<String>,
}

impl Agent {
    pub fn new(block_id: impl Into<String>) -> Self {
        Self {
            block_id: block_id.into(),
            ..Default::default()
        }
    }

    pub fn team(block_id: impl Into<String>, session: impl Into<String>, task: impl Into<String>) -> Self {
        Self {
            block_id: block_id.into(),
            records: Records::new(),
            session: Some(session.into()),
            task: Some(task.into()),
        }
    }

    pub fn status(&self) -> Option<&ProgramStatus> {
        effective(&self.records)
    }

    pub fn needs_you(&self) -> bool {
        self.status().is_some_and(|s| s.state.needs_you())
    }
}

/// The session events trellis acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RexEvent {
    StatusChanged {
        block_id: String,
        id: String,
        status: ProgramStatus,
    },
    StatusRemoved {
        block_id: String,
        ids: Vec<String>,
    },
    BlockClosed {
        block_id: String,
    },
    /// Windows or blocks changed in a session: re-list the agent tabs if it matters.
    ViewChanged {
        session: String,
    },
}

/// Parse one line of `rex events -s SESSION --json`. Lines trellis does not
/// act on (clients joining, output, other block events) give `None`.
pub fn parse_event_line(line: &str) -> Option<RexEvent> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v["type"] != "session_event" {
        return None;
    }
    let event = &v["payload"]["event"];
    let payload = &event["payload"];
    match event["type"].as_str()? {
        "block_event" => {
            let block_id = payload["block_id"].as_str()?.to_string();
            let inner = &payload["payload"];
            match payload["name"].as_str()? {
                "program_status_changed" => {
                    let raw: RawRecord = serde_json::from_value(inner["record"].clone()).ok()?;
                    let (_, status) = raw.into_status();
                    let id = inner["id"].as_str().unwrap_or("").to_string();
                    Some(RexEvent::StatusChanged { block_id, id, status })
                }
                "program_status_removed" => {
                    let ids = inner["ids"]
                        .as_array()?
                        .iter()
                        .filter_map(|i| i.as_str().map(String::from))
                        .collect();
                    Some(RexEvent::StatusRemoved { block_id, ids })
                }
                _ => None,
            }
        }
        "block_closed" => Some(RexEvent::BlockClosed {
            block_id: payload["block_id"].as_str()?.to_string(),
        }),
        "session_view_changed" | "window_created" | "window_closed" | "block_created" => Some(RexEvent::ViewChanged {
            session: v["payload"]["session_id"].as_str().unwrap_or("").to_string(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(state: &str, at: i64) -> ProgramStatus {
        ProgramStatus {
            state: AgentState::parse(state),
            kind: None,
            msg: None,
            app: None,
            updated_at: at,
        }
    }

    #[test]
    fn parses_the_program_status_method_result() {
        let json = r#"{"records":[{"state":"blocked","kind":"permission","app":"fake-agent","effective_app":"fake-agent",
            "msg":"Allow edits for demo-f3c0?","updated_at":"2026-12-08T02:30:01.509463-05:00","owner":{"pid":1,"name":"bash"}},
            {"id":"build/test","state":"thinking","kind":"telepathy","updated_at":"2026-12-08T07:30:02Z"}]}"#;
        let r = parse_program_status(json).unwrap();
        let root = &r[""];
        assert_eq!(root.state, AgentState::Blocked);
        assert_eq!(root.kind.as_deref(), Some("permission"));
        assert_eq!(root.msg.as_deref(), Some("Allow edits for demo-f3c0?"));
        assert_eq!(root.updated_at, parse_rfc3339("2026-12-08T07:30:01Z").unwrap());
        let child = &r["build/test"];
        assert_eq!(child.state, AgentState::Idle, "unknown state reads as idle");
        assert_eq!(child.kind, None, "unknown kind reads as missing");
        assert!(parse_program_status("{}").is_err());
    }

    #[test]
    fn effective_status_prefers_needs_you_then_root_then_latest() {
        let mut r = Records::new();
        assert_eq!(effective(&r), None);
        r.insert("a".into(), status("working", 5));
        r.insert("b".into(), status("done", 9));
        assert_eq!(effective(&r).unwrap().state, AgentState::Done);
        r.insert("".into(), status("working", 1));
        assert_eq!(effective(&r).unwrap().updated_at, 1);
        r.insert("c".into(), status("error", 2));
        assert_eq!(effective(&r).unwrap().state, AgentState::Error);
    }

    #[test]
    fn ignores_events_trellis_does_not_use() {
        assert_eq!(parse_event_line("not json"), None);
        assert_eq!(parse_event_line(r#"{"type":"client_joined","payload":{}}"#), None);
        let output = r#"{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"block_id":"block:1","name":"title_changed","payload":{}}}}}"#;
        assert_eq!(parse_event_line(output), None);
    }

    #[test]
    fn parses_status_removed_events() {
        let line = r#"{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"block_id":"block:1","name":"program_status_removed","payload":{"ids":[""],"reason":"child_exited"}}}}}"#;
        assert_eq!(
            parse_event_line(line),
            Some(RexEvent::StatusRemoved {
                block_id: "block:1".into(),
                ids: vec!["".into()]
            })
        );
    }
}
