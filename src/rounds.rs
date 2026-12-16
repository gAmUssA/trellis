//! Project-scoped display data from the lead. Nothing here drives a team command.
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

pub type Rounds = HashMap<String, Round>;

#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    pub stage: String,
    pub needs_you: bool,
    pub budget: String,
    pub detail: Vec<String>,
    pub at: Option<i64>,
}

fn label(v: &Value) -> String {
    v.as_str()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(96)
        .collect()
}

fn entries(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten().take(64)
}

fn short(v: &Value) -> String {
    label(v).chars().take(8).collect()
}

impl Round {
    pub fn summary(&self) -> String {
        if self.budget.is_empty() {
            self.stage.clone()
        } else {
            format!("{} · {} fixes", self.stage, self.budget)
        }
    }

    fn read(row: &Value, external: bool) -> Option<Self> {
        if !row["error"].is_null() {
            return None;
        }
        let data = &row["round"];
        let data = if data["version"] == 1 { data } else { &Value::Null };
        let events = &data["observations"];
        let latest = |kind: &str| entries(events).find(|e| e["kind"] == kind);
        let release = latest("release");
        let waiting = |kind: &str, result: &str| latest(kind).is_some_and(|e| e["result"] == result);
        let stage = match row["stage"].as_str()? {
            "needs-human" => "needs you",
            _ if waiting("jev", "approval") => "image approval",
            _ if waiting("lead", "needs-human") => "needs you",
            _ if waiting("release", "failed") => "release failed",
            _ if waiting("release", "pending") => "PR pending",
            _ if waiting("release", "published") => "published",
            _ if waiting("release", "merged") => "merged",
            s @ ("develop" | "review" | "check" | "test" | "gate") => s,
            _ if !data["checks"].is_null() && entries(&data["checks"]).next().is_some() => "last check",
            _ => return None,
        }
        .to_string();
        let needs_you = matches!(stage.as_str(), "needs you" | "image approval" | "release failed");
        let budget = match (data["repairs"].as_u64(), data["allowance"].as_u64()) {
            (Some(n), Some(limit)) => format!("{n}/{limit}"),
            _ => String::new(),
        };
        let mut detail = Vec::new();
        if external {
            detail.push("Lead round · read only".into());
        }
        let attention = entries(&data["attention"]).map(label).collect::<Vec<_>>();
        if !attention.is_empty() {
            detail.push(format!("Open  {}", attention.join(", ")));
        }
        let branch = label(&data["branch"]);
        let sha = if data["candidate"].as_str().is_some_and(|s| !s.is_empty()) {
            short(&data["candidate"])
        } else {
            short(&row["check_candidate"])
        };
        if !branch.is_empty() || !sha.is_empty() {
            detail.push(format!("Checked  {branch}  {sha}"));
        }
        if let Some(event) = release {
            let pr = event["pr"].as_u64().map_or(String::new(), |n| format!("PR #{n}  "));
            detail.push(format!("Release  {pr}{}", label(&event["result"])));
        }
        for k in ["check", "review", "test"] {
            if row[k].as_str().is_some_and(|s| !s.is_empty()) {
                detail.push(format!("{k}  {}", label(&row[k])));
            }
        }
        for w in entries(&data["workers"]) {
            let mut who = ["role", "agent", "model", "effort"]
                .iter()
                .map(|k| label(&w[k]))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            let n = w["assignments"].as_u64().unwrap_or_default();
            who.push(if n == 0 {
                "seated".into()
            } else {
                format!("assigned ×{n}")
            });
            detail.push(who.join(" · "));
            let b = label(&w["branch"]);
            if !b.is_empty() && b != branch {
                detail.push(format!("Branch  {b}"));
            }
        }
        for (i, r) in entries(&data["checks"]).enumerate() {
            let Some(seconds) = r["seconds"].as_f64().filter(|n| *n >= 0.0) else {
                continue;
            };
            detail.push(format!(
                "{}. {}  {}  {:.1}s",
                i + 1,
                label(&r["tool"]),
                label(&r["verdict"]),
                seconds
            ));
        }
        for e in entries(events).filter(|e| e["kind"] != "release") {
            detail.push(format!("Decision  {} · {}", label(&e["kind"]), label(&e["result"])));
        }
        for h in entries(&data["history"]) {
            detail.push(format!(
                "{}  {}  {}",
                short(&h["candidate"]),
                label(&h["role"]),
                label(&h["verdict"])
            ));
        }
        let at = entries(events)
            .next()
            .and_then(|e| e["at"].as_str())
            .or_else(|| row["stage_at"].as_str())
            .and_then(crate::time::parse_rfc3339);
        Some(Self {
            stage,
            needs_you,
            budget,
            detail,
            at,
        })
    }
}

/// Resolve the same main checkout as Rex, even in a linked worktree.
pub fn checkout(path: &Path) -> Option<std::path::PathBuf> {
    let out = std::process::Command::new("git")
        .current_dir(path)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .args(["worktree", "list", "--porcelain", "-z"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let root = std::str::from_utf8(out.stdout.split(|b| *b == 0).next()?)
        .ok()?
        .strip_prefix("worktree ")?;
    Path::new(root).canonicalize().ok()
}

pub fn parse(json: &str, root: &Path, external: bool) -> Rounds {
    let mut result = Rounds::new();
    let Ok(board) = serde_json::from_str::<Value>(json) else {
        return result;
    };
    if board["schema_version"] != 1 {
        return result;
    }
    let Some(project) = board["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["repo"].as_str().is_some_and(|s| Path::new(s) == root))
    else {
        return result;
    };
    for row in project["tasks"].as_array().into_iter().flatten() {
        let Some(task) = row["task"].as_str() else { continue };
        if task.is_empty()
            || task.len() > 31
            || !task
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            continue;
        }
        let id = crate::team::bean_of_task(task).unwrap_or(task);
        if let Some(round) = Round::read(row, external) {
            result.insert(id.to_owned(), round);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn isolates_projects_and_handles_partial_boards() {
        let root = Path::new("/one");
        let board = json!({"schema_version":1,"projects":[
            {"repo":"/two","tasks":[{"task":"tr-b","stage":"needs-human"}]},
            {"repo":null,"tasks":[{"task":"wrong","stage":"needs-human"}]},
            {"repo":"/one","tasks":[
                {"task":"tr-b","stage":"review"},
                {"task":"old","stage":"test","round":{"version":99,"observations":[{"kind":"jev","result":"approval"}]}},
                {"task":"bad","stage":"test","error":{"code":"corrupt"}},
                {"task":"unreadable","stage":"unknown"},
            ]}
        ]});
        let rows = parse(&board.to_string(), root, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows["b"].summary(), "review");
        assert!(!rows["old"].needs_you);
        assert!(parse("not json", root, true).is_empty());
        assert!(parse(&board.to_string(), Path::new("/three"), true).is_empty());
    }

    #[test]
    fn latest_observation_per_kind_wins_and_uses_no_terminal_controls() {
        let row = json!({"task":"task","stage":"gate","round":{"version":1,"branch":"name\u{1b}\n\u{202e}",
            "repairs":2,"allowance":2,"observations":[
                {"kind":"jev","result":"cancelled"},{"kind":"jev","result":"approval"},
                {"kind":"release","result":"merged"},{"kind":"release","result":"failed"}]}});
        let r = Round::read(&row, true).unwrap();
        assert!(!r.needs_you);
        assert_eq!(r.summary(), "merged · 2/2 fixes");
        assert!(r.detail.iter().all(|l| !l.contains(['\u{1b}', '\n', '\u{202e}'])));
    }
}
