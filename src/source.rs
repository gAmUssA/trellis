//! Where beans come from: the `beans graphql --json` CLI (ADR 0002).

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use serde::Deserialize;

use crate::model::{Bean, Kind, Priority, Status};
use crate::time::parse_rfc3339;

/// Every field the board reads. Bodies come too: the board reloads only when
/// `.beans/` changes, and the detail view and checklist counts need them.
pub const QUERY: &str =
    "{ beans { id title status type priority tags parentId blockedByIds createdAt updatedAt etag body } }";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    /// The `beans` binary could not be started.
    NotInstalled { bin: String },
    /// No `.beans.yml` in the directory or any parent.
    NoProject { dir: PathBuf },
    /// `.beans.yml` is there but could not be read.
    BadConfig { path: PathBuf, detail: String },
    /// `beans` ran and exited non-zero; holds its first meaningful stderr line.
    Failed { message: String },
    /// `beans` printed something that is not the JSON trellis expects.
    BadOutput { detail: String },
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled { bin } => write!(
                f,
                "beans CLI not found ({bin}). Install beans 0.4 or later and put it on PATH, then press r."
            ),
            Self::NoProject { dir } => write!(
                f,
                "No beans project at {}. Run `beans init` there, or start trellis with a project path: trellis ~/src/my-project",
                dir.display()
            ),
            Self::BadConfig { path, detail } => write!(
                f,
                "Cannot read {} ({detail}). Make it a readable UTF-8 file, then press r.",
                path.display()
            ),
            Self::Failed { message } => write!(f, "{message} Press r to retry."),
            Self::BadOutput { detail } => write!(
                f,
                "beans returned output trellis cannot read ({detail}). trellis expects beans 0.4."
            ),
        }
    }
}

impl std::error::Error for SourceError {}

pub trait BeanSource {
    fn load(&self) -> Result<Vec<Bean>, SourceError>;
}

#[derive(Deserialize)]
struct Envelope {
    beans: Vec<RawBean>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBean {
    id: String,
    title: String,
    status: String,
    #[serde(rename = "type")]
    kind: String,
    priority: String,
    #[serde(default)]
    tags: Vec<String>,
    parent_id: Option<String>,
    #[serde(default)]
    blocked_by_ids: Vec<String>,
    created_at: String,
    updated_at: String,
    etag: String,
    #[serde(default)]
    body: String,
}

/// Parse the stdout of `beans graphql --json QUERY`.
pub fn parse_beans(json: &str) -> Result<Vec<Bean>, SourceError> {
    let env: Envelope = serde_json::from_str(json).map_err(|e| SourceError::BadOutput { detail: e.to_string() })?;
    env.beans
        .into_iter()
        .map(|r| {
            let ts = |s: &str| {
                parse_rfc3339(s).ok_or_else(|| SourceError::BadOutput {
                    detail: format!("bad timestamp {s:?} on {}", r.id),
                })
            };
            Ok(Bean {
                created_at: ts(&r.created_at)?,
                updated_at: ts(&r.updated_at)?,
                status: Status::parse(&r.status),
                kind: Kind::parse(&r.kind),
                priority: Priority::parse(&r.priority),
                parent_id: r.parent_id.filter(|p| !p.is_empty()),
                blocked_by: r.blocked_by_ids,
                tags: r.tags,
                id: r.id,
                title: r.title,
                etag: r.etag,
                checklist: crate::markdown::checklist(&r.body),
                body: r.body,
            })
        })
        .collect()
}

/// A beans project found on disk: where `.beans.yml` lives and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub root: PathBuf,
    /// Directory holding the bean files (`path:` in `.beans.yml`, default `.beans`).
    pub beans_dir: PathBuf,
    /// Id prefix (`prefix:` in `.beans.yml`), such as `lcars-`.
    pub prefix: Option<String>,
}

impl Project {
    /// Find `.beans.yml` in `dir` or the nearest parent, as beans itself does.
    pub fn discover(dir: &Path) -> Result<Self, SourceError> {
        let start = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        let mut cur = Some(start.as_path());
        while let Some(d) = cur {
            let cfg = d.join(".beans.yml");
            if cfg.is_file() {
                let text = std::fs::read_to_string(&cfg).map_err(|e| SourceError::BadConfig {
                    path: cfg.clone(),
                    detail: e.to_string(),
                })?;
                let path = config_value(&text, "path").unwrap_or_else(|| ".beans".to_string());
                return Ok(Self {
                    root: d.to_path_buf(),
                    beans_dir: d.join(path),
                    prefix: config_value(&text, "prefix"),
                });
            }
            cur = d.parent();
        }
        Err(SourceError::NoProject { dir: start })
    }

    pub fn name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.root.display().to_string())
    }

    /// Cheap change detector for refresh polling: file count and newest mtime.
    pub fn fingerprint(&self) -> Option<(usize, SystemTime)> {
        let mut count = 0;
        let mut newest = SystemTime::UNIX_EPOCH;
        for entry in std::fs::read_dir(&self.beans_dir).ok()?.flatten() {
            count += 1;
            if let Ok(m) = entry.metadata().and_then(|m| m.modified()) {
                newest = newest.max(m);
            }
        }
        Some((count, newest))
    }
}

/// Read a scalar `key: value` from the beans section of `.beans.yml`.
/// Only the flat keys trellis needs; quotes around the value are removed.
fn config_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(key)?.strip_prefix(':')?;
        let v = rest.trim().trim_matches(|c| c == '"' || c == '\'');
        (!v.is_empty()).then(|| v.to_string())
    })
}

/// Runs the real `beans` CLI in the project root.
pub struct CliSource {
    pub project: Project,
    pub bin: String,
}

impl CliSource {
    pub fn new(project: Project) -> Self {
        Self {
            project,
            bin: "beans".to_string(),
        }
    }
}

impl CliSource {
    /// A bean's markdown body, for a team brief. Empty when beans cannot say.
    pub fn body(&self, id: &str) -> String {
        let vars = serde_json::json!({ "id": id }).to_string();
        let out = Command::new(&self.bin)
            .args([
                "graphql",
                "--json",
                "-v",
                &vars,
                "query($id: ID!) { bean(id: $id) { body } }",
            ])
            .current_dir(&self.project.root)
            .output();
        out.ok()
            .filter(|o| o.status.success())
            .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
            .and_then(|v| v["bean"]["body"].as_str().map(String::from))
            .unwrap_or_default()
    }
}

impl BeanSource for CliSource {
    fn load(&self) -> Result<Vec<Bean>, SourceError> {
        let out = Command::new(&self.bin)
            .args(["graphql", "--json", QUERY])
            .current_dir(&self.project.root)
            .output()
            .map_err(|e| match e.kind() {
                ErrorKind::NotFound | ErrorKind::PermissionDenied => {
                    SourceError::NotInstalled { bin: self.bin.clone() }
                }
                _ => SourceError::Failed {
                    message: format!("Could not run {}: {e}.", self.bin),
                },
            })?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let first = stderr
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("beans exited with an error and no message.");
            let first = first.strip_prefix("Error: ").unwrap_or(first);
            return Err(SourceError::Failed {
                message: format!("beans: {first}"),
            });
        }
        parse_beans(&String::from_utf8_lossy(&out.stdout))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"{"beans":[{"id":"demo-a1b2","title":"Ship it","status":"todo","type":"chore",
        "priority":"high","tags":["x"],"parentId":"demo-p","blockedByIds":["demo-q"],
        "createdAt":"2026-12-01T00:00:00Z","updatedAt":"2026-12-02T00:00:00Z","etag":"abc",
        "body":"- [x] one\n- [ ] two\n"}]}"#;

    #[test]
    fn parses_graphql_json_into_beans() {
        let beans = parse_beans(ONE).unwrap();
        assert_eq!(beans.len(), 1);
        let b = &beans[0];
        assert_eq!(b.id, "demo-a1b2");
        assert_eq!(b.kind, Kind::Other("chore".into()));
        assert_eq!(b.priority, Priority::High);
        assert_eq!(b.parent_id.as_deref(), Some("demo-p"));
        assert_eq!(b.blocked_by, ["demo-q"]);
        assert_eq!(b.updated_at - b.created_at, 86_400);
        assert_eq!(b.checklist, (1, 2));
    }

    #[test]
    fn rejects_output_that_is_not_the_expected_json() {
        let colored = "\u{1b}[1m{\u{1b}[0m";
        assert!(matches!(parse_beans(colored), Err(SourceError::BadOutput { .. })));
        assert!(matches!(
            parse_beans(r#"{"data":[]}"#),
            Err(SourceError::BadOutput { .. })
        ));
        let bad_time = ONE.replace("2026-12-01T00:00:00Z", "soon");
        let err = parse_beans(&bad_time).unwrap_err();
        assert!(err.to_string().contains("bad timestamp \"soon\" on demo-a1b2"), "{err}");
    }

    #[test]
    fn a_config_that_cannot_be_read_is_an_error_naming_it() {
        let dir = std::env::temp_dir().join(format!("trellis-bad-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Not UTF-8, which fails the read for any user, root included.
        std::fs::write(dir.join(".beans.yml"), b"beans:\n  path: \xff\n").unwrap();
        let found = Project::discover(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        let says = found.unwrap_err().to_string();
        assert!(says.contains(".beans.yml"), "{says}");
        assert!(says.contains("UTF-8"), "{says}");
    }

    #[test]
    fn reads_flat_config_values() {
        let cfg = "beans:\n    path: .work\n    prefix: \"lcars-\"\n    id_length: 4\n";
        assert_eq!(config_value(cfg, "path").as_deref(), Some(".work"));
        assert_eq!(config_value(cfg, "prefix").as_deref(), Some("lcars-"));
        assert_eq!(config_value(cfg, "missing"), None);
    }

    #[test]
    fn error_messages_say_what_to_do() {
        let e = SourceError::NotInstalled { bin: "beans".into() };
        assert!(e.to_string().contains("Install beans 0.4"));
        let e = SourceError::NoProject { dir: "/tmp/x".into() };
        assert!(e.to_string().contains("Run `beans init` there"));
    }
}
