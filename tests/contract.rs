//! Runs the real `beans` CLI against the fixture project, so a change in
//! beans' GraphQL output fails here instead of blanking the board.

mod common;

use trellis::model::{Priority, Status};
use trellis::source::{BeanSource, CliSource, Project, SourceError, parse_beans};

#[test]
fn real_beans_cli_matches_the_recorded_fixture_json() {
    let project = Project::discover(&common::fixture("sample")).unwrap();
    assert_eq!(project.prefix.as_deref(), Some("demo-"));
    let live = CliSource::new(project.clone())
        .load()
        .expect("beans graphql must run; install beans 0.4+");

    let recorded_path = common::fixture("sample.json");
    if common::updating() {
        let out = std::process::Command::new("beans")
            .args(["graphql", "--json", trellis::source::QUERY])
            .current_dir(&project.root)
            .output()
            .unwrap();
        // beans lists in no fixed order: sort by id so re-recording is diff-stable.
        let mut v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        v["beans"]
            .as_array_mut()
            .unwrap()
            .sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        std::fs::write(&recorded_path, serde_json::to_string_pretty(&v).unwrap() + "\n").unwrap();
    }
    let recorded = parse_beans(&std::fs::read_to_string(&recorded_path).unwrap()).unwrap();

    let sorted = |mut v: Vec<trellis::model::Bean>| {
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    };
    assert_eq!(sorted(live.clone()), sorted(recorded));
    assert_eq!(live.len(), 17);
    let odd = live.iter().find(|b| b.id == "demo-w3n0").unwrap();
    assert_eq!(odd.priority, Priority::Other("someday".into()));
    let blocked = live.iter().find(|b| b.id == "demo-f9i0").unwrap();
    assert_eq!(blocked.blocked_by, ["demo-t5e0"]);
    assert_eq!(blocked.status, Status::Todo);
}

#[test]
fn empty_project_loads_no_beans() {
    let project = Project::discover(&common::fixture("empty")).unwrap();
    assert_eq!(CliSource::new(project).load().unwrap(), vec![]);
}

#[test]
fn missing_binary_and_missing_project_are_reported() {
    let project = Project::discover(&common::fixture("sample")).unwrap();
    let mut src = CliSource::new(project);
    src.bin = "/nonexistent/beans".into();
    assert_eq!(
        src.load(),
        Err(SourceError::NotInstalled {
            bin: "/nonexistent/beans".into()
        })
    );

    let dir = std::env::temp_dir().join(format!("trellis-noproject-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let err = Project::discover(&dir).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(matches!(err, SourceError::NoProject { .. }), "{err:?}");
}

#[test]
fn beans_failures_surface_their_first_stderr_line() {
    let project = Project::discover(&common::fixture("sample")).unwrap();
    let broken = std::env::temp_dir().join(format!("trellis-broken-{}", std::process::id()));
    std::fs::create_dir_all(broken.join(".beans")).unwrap();
    std::fs::write(broken.join(".beans.yml"), "beans:\n    path: .beans\n").unwrap();
    std::fs::write(broken.join(".beans/bad--x.md"), "---\ntitle: a: b: c\n---\n").unwrap();
    let src = CliSource::new(Project {
        root: broken.clone(),
        beans_dir: broken.join(".beans"),
        prefix: project.prefix,
    });
    let err = src.load().unwrap_err();
    std::fs::remove_dir_all(&broken).unwrap();
    match err {
        SourceError::Failed { message } => assert!(message.starts_with("beans: loading beans"), "{message}"),
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn recorded_rex_list_blocks_parses() {
    let json = std::fs::read_to_string(common::fixture("rex/list_blocks.json")).unwrap();
    let blocks = trellis::rex::parse_list_blocks(&json).unwrap();
    assert!(
        blocks
            .iter()
            .any(|b| b.label == "shell" && b.block_id.starts_with("block:"))
    );
}

#[test]
fn bean_bodies_come_from_the_real_cli() {
    let project = Project::discover(&common::fixture("sample")).unwrap();
    let src = CliSource::new(project);
    assert_eq!(src.body("demo-f3c0").trim(), "Fixture bean for trellis tests.");
    assert_eq!(src.body("demo-nope\" } }"), "", "an odd id is data, never query text");
}

#[test]
fn the_real_rust_team_lead_s_error_envelope_parses() {
    // Recorded from coding-policy 2.4.0's rex-team.sh: `status --task tr-none` in an empty home.
    let stderr = std::fs::read_to_string(common::fixture("rex-team/status-no-task.stderr")).unwrap();
    let err = trellis::team::parse_error(&stderr, Some(1));
    assert_eq!(err.code(), "no_task");
    assert!(err.to_string().contains("run `team up --task tr-none` first"), "{err}");
}

#[test]
fn the_real_lead_s_status_names_each_worker_s_block() {
    // Recorded from coding-policy 2.6.0's rex-team.sh during scripts/prove-real-team.sh.
    let json = std::fs::read_to_string(common::fixture("rex-team/status-2.6.0.json")).unwrap();
    let status: trellis::team::StatusOut = trellis::team::parse_json(&json).unwrap();
    assert_eq!(status.task, "tr-demo-prov");
    let dev = &status.workers["dev"];
    assert_eq!(dev.block.as_deref(), Some("block:00000002-0000-7000-8000-000000000002"));
    assert_eq!(dev.state.as_deref(), Some("working"));
}
