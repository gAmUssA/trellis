//! The shell scripts trellis ships for demos and fixtures, run for real.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn script(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts").join(name)
}

fn run_fake_agent(with_key: bool) -> String {
    let mut cmd = Command::new(script("fake-agent.sh"));
    cmd.args(["demo-f9i0", "Enter", "dispatches"])
        .env("FAKE_AGENT_AUTO", "1")
        .env("FAKE_AGENT_STEP", "0");
    for key in trellis::dispatch::STRIPPED_KEYS {
        cmd.env_remove(key);
    }
    if with_key {
        cmd.env("ANTHROPIC_API_KEY", "sk-test-not-a-real-key");
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn fake_agent_reports_status_in_order_and_never_prints_key_values() {
    let out = run_fake_agent(true);
    assert!(out.contains("ANTHROPIC_API_KEY: set"));
    assert!(out.contains("OPENAI_API_KEY: unset"));
    assert!(!out.contains("sk-test-not-a-real-key"));
    let states: Vec<&str> = out
        .split("\u{1b}]7501;")
        .skip(1)
        .map(|s| s.split("\u{1b}\\").next().unwrap())
        .map(|body| body.split(":app=").next().unwrap())
        .collect();
    assert_eq!(
        states,
        [
            "state=working",
            "state=blocked:kind=permission",
            "state=working",
            "state=done"
        ]
    );
    // "Allow edits for demo-f9i0?" in standard base64.
    assert!(out.contains("msg=QWxsb3cgZWRpdHMgZm9yIGRlbW8tZjlpMD8="));
}

#[test]
fn fake_agent_launched_like_trellis_does_sees_no_api_keys() {
    let program = trellis::dispatch::AgentProgram::fake();
    let argv = trellis::dispatch::launch_argv(&program, "demo-a1", "Title");
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .env("FAKE_AGENT_AUTO", "1")
        .env("FAKE_AGENT_STEP", "0");
    for key in trellis::dispatch::STRIPPED_KEYS {
        cmd.env(key, "present-in-parent");
    }
    let out = String::from_utf8(cmd.output().unwrap().stdout).unwrap();
    for key in trellis::dispatch::STRIPPED_KEYS {
        assert!(out.contains(&format!("{key}: unset")), "{key} leaked:\n{out}");
    }
    assert!(!run_fake_agent(false).contains(": set"));
}

#[test]
fn fake_agent_without_a_bean_is_a_usage_error() {
    let out = Command::new(script("fake-agent.sh")).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage:"));
}

fn files(dir: &Path) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = walk(dir)
        .into_iter()
        .map(|p| {
            (
                p.strip_prefix(dir).unwrap().display().to_string(),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { out.extend(walk(&p)) } else { out.push(p) }
    }
    out
}

#[test]
fn make_fixture_reproduces_the_committed_fixtures_and_is_idempotent() {
    let tmp = std::env::temp_dir().join(format!("trellis-fixture-{}", std::process::id()));
    for _ in 0..2 {
        let st = Command::new(script("make-fixture.sh"))
            .env("TRELLIS_FIXTURE_ROOT", &tmp)
            .status()
            .unwrap();
        assert!(st.success());
    }
    let made_sample = files(&tmp.join("sample"));
    let made_empty = files(&tmp.join("empty"));
    std::fs::remove_dir_all(&tmp).unwrap();
    assert_eq!(made_sample, files(&common::fixture("sample")));
    assert_eq!(made_empty, files(&common::fixture("empty")));
    assert_eq!(made_sample.len(), 18, "17 beans and the config");
}

#[test]
fn fake_team_lead_answers_usage_and_missing_tasks_with_the_real_envelope() {
    let home = std::env::temp_dir().join(format!("trellis-fake-lead-{}", std::process::id()));
    let run = |args: &[&str]| {
        let out = Command::new(script("fake-rex-team.sh"))
            .args(args)
            .env("REX_TEAM_HOME", &home)
            .output()
            .unwrap();
        let err = trellis::team::parse_error(&String::from_utf8_lossy(&out.stderr), out.status.code());
        (out.status.code(), err.code().to_string())
    };
    assert_eq!(run(&["status", "--task", "Bad_Task"]), (Some(2), "usage".to_string()));
    assert_eq!(run(&["status", "--task", "tr-none"]), (Some(1), "no_task".to_string()));
    assert_eq!(
        run(&["up", "--task", "tr-x", "--repo", "/nonexistent"]),
        (Some(1), "not_a_repo".to_string())
    );
    assert_eq!(run(&["fly", "--task", "tr-x"]), (Some(2), "usage".to_string()));
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn team_fixture_is_a_marked_git_repo_outside_trellis_and_never_reused() {
    let dir = std::env::temp_dir().join(format!("trellis-team-fixture-test-{}", std::process::id()));
    let out = Command::new(script("make-team-fixture.sh")).arg(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(dir.join(trellis::team::THROWAWAY_MARKER).is_file());
    assert_eq!(trellis::team::project_refusal(&dir), None);
    let log = Command::new("git")
        .args(["-C"])
        .arg(&dir)
        .args(["log", "--oneline"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&log.stdout).lines().count(), 1);
    let again = Command::new(script("make-team-fixture.sh")).arg(&dir).output().unwrap();
    assert_eq!(again.status.code(), Some(1), "an existing directory is refused");
    std::fs::remove_dir_all(&dir).unwrap();
}

// Rex is a desktop app that CI runners cannot host; see "Platform-bound
// tests" in the README for running this one.
#[test]
#[ignore = "needs the Rex app; run with cargo test -- --include-ignored"]
fn rex_lua_loads_as_an_init_file() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let check = Command::new("rex")
        .args(["config", "check"])
        .arg(root.join("rex/example-init.lua"))
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&check.stdout);
    assert!(
        check.status.success(),
        "{report}{}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(report.contains("actions: 3"), "{report}");
    assert!(report.contains("bindings: 1"), "{report}");
    assert!(!report.to_lowercase().contains("error"), "{report}");
}

#[test]
fn rex_lua_finds_the_terminal_s_directory() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let probe = format!(
        "package.path = '{}/rex/?.lua;' .. package.path \
         local m = require('trellis') \
         assert(m.decode_pwd('file://host/Users/me/My%20Projects/lcars') == '/Users/me/My Projects/lcars') \
         assert(m.decode_pwd('/plain/path') == '/plain/path') \
         assert(m.pick_dir({{pwd = 'file://h/a%20b'}}, {{foreground = {{cwd = '/fg'}}}}) == '/a b') \
         assert(m.pick_dir({{}}, {{foreground = {{cwd = '/fg'}}, child = {{cwd = '/child'}}}}) == '/fg') \
         assert(m.pick_dir({{pwd = ''}}, {{child = {{cwd = '/child'}}}}) == '/child') \
         assert(m.pick_dir({{}}, {{home = '/home'}}) == nil) \
         assert(m.pick_dir(nil, nil) == nil) \
         print('ok')",
        root.display()
    );
    let lua = Command::new("lua").args(["-e", &probe]).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&lua.stdout).trim(),
        "ok",
        "{}",
        String::from_utf8_lossy(&lua.stderr)
    );
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trellis-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Load printed init.lua lines with a stand-in for Rex's API that prints the
/// command the board action runs, without its directory.
fn load_snippet(lines: &str) -> String {
    let probe = format!(
        "local actions = {{}} \
         rex = {{ \
           action = function(a) actions[a.name] = a end, \
           bind = function() error('the printed lines must not claim a key') end, \
           block = {{ call = function() return {{}} end }}, \
           session = {{ new_split = function(o) local c = o.layout.block.options.command; c[#c] = nil; print(table.concat(c, ' ')) end }}, \
         }}\n{lines}\nactions.trellis_board.run({{ block_id = 'b' }})"
    );
    let lua = Command::new("lua").args(["-e", &probe]).output().unwrap();
    assert!(
        lua.status.success(),
        "{lines}\n{}",
        String::from_utf8_lossy(&lua.stderr)
    );
    String::from_utf8(lua.stdout).unwrap().trim().to_string()
}

fn rex_snippet(bin: &Path) -> String {
    let out = Command::new(bin).arg("rex-snippet").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn rex_snippet_from_a_checkout_loads_and_opens_this_binary() {
    let bin = env!("CARGO_BIN_EXE_trellis");
    let lines = rex_snippet(Path::new(bin));
    assert_eq!(load_snippet(&lines), bin);
    let tree = lines.replace("-- tree = true", "tree = true");
    assert_eq!(load_snippet(&tree), format!("{bin} --tree"));
}

#[test]
fn rex_snippet_from_homebrew_prints_paths_that_outlive_an_upgrade() {
    use std::os::unix::fs::symlink;
    let brew = temp_dir("brew").canonicalize().unwrap();
    let keg = brew.join("Cellar/trellis/9.9.9");
    for dir in [
        keg.join("bin"),
        keg.join("share/trellis"),
        brew.join("bin"),
        brew.join("share"),
    ] {
        std::fs::create_dir_all(dir).unwrap();
    }
    // Copied by a child: a fork on another test thread could otherwise hold the
    // copy open for writing, and Linux would refuse to run it.
    let copied = Command::new("cp")
        .arg(env!("CARGO_BIN_EXE_trellis"))
        .arg(keg.join("bin/trellis"))
        .status()
        .unwrap();
    assert!(copied.success());
    let lua = Path::new(env!("CARGO_MANIFEST_DIR")).join("rex/trellis.lua");
    std::fs::copy(lua, keg.join("share/trellis/trellis.lua")).unwrap();
    symlink(keg.join("bin/trellis"), brew.join("bin/trellis")).unwrap();
    symlink(keg.join("share/trellis"), brew.join("share/trellis")).unwrap();

    let linked = rex_snippet(&brew.join("bin/trellis"));
    let direct = rex_snippet(&keg.join("bin/trellis"));
    let opens = load_snippet(&linked);
    std::fs::remove_dir_all(&brew).unwrap();

    assert_eq!(linked, direct);
    assert!(!linked.contains("Cellar"), "{linked}");
    assert!(
        linked.contains(&format!("{}/share/trellis/?.lua", brew.display())),
        "{linked}"
    );
    assert_eq!(Path::new(&opens), brew.join("bin/trellis"));
}

#[test]
fn package_packs_the_binary_with_the_lua_and_the_fake_agent() {
    let out = temp_dir("package");
    let run = Command::new(script("package.sh"))
        .args(["0.1.0", "aarch64-apple-darwin", env!("CARGO_BIN_EXE_trellis")])
        .arg(&out)
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    let archive = out.join("trellis-v0.1.0-aarch64-apple-darwin.tar.gz");
    assert_eq!(report["archive"], archive.to_string_lossy().as_ref());
    let listing = Command::new("tar").arg("-tvzf").arg(&archive).output().unwrap();
    let listing = String::from_utf8_lossy(&listing.stdout).into_owned();
    let missing_input = Command::new(script("package.sh"))
        .args(["0.1.0", "x", "/nonexistent/trellis"])
        .arg(&out)
        .output()
        .unwrap();
    let bad_version = Command::new(script("package.sh"))
        .args(["v0.1", "x", "y", "z"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&out).unwrap();
    for (mode, path) in [
        ("-rwxr-xr-x", "trellis-v0.1.0-aarch64-apple-darwin/bin/trellis"),
        (
            "-rwxr-xr-x",
            "trellis-v0.1.0-aarch64-apple-darwin/share/trellis/fake-agent.sh",
        ),
        (
            "-rw-r--r--",
            "trellis-v0.1.0-aarch64-apple-darwin/share/trellis/trellis.lua",
        ),
        ("-rw-r--r--", "trellis-v0.1.0-aarch64-apple-darwin/LICENSE"),
    ] {
        assert!(
            listing.lines().any(|l| l.starts_with(mode) && l.ends_with(path)),
            "{mode} {path} in:\n{listing}"
        );
    }
    assert_eq!(report["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(missing_input.status.code(), Some(1));
    assert_eq!(bad_version.status.code(), Some(2));
}

#[test]
fn formula_names_each_target_s_archive_and_refuses_a_missing_one() {
    let dir = temp_dir("formula");
    let targets = [
        ("aarch64-apple-darwin", 'a'),
        ("x86_64-apple-darwin", 'b'),
        ("aarch64-unknown-linux-gnu", 'c'),
        ("x86_64-unknown-linux-gnu", 'd'),
    ];
    let line = |t: &str, c: char| format!("{}  trellis-v0.2.0-{t}.tar.gz\n", c.to_string().repeat(64));
    let all: String = targets.iter().map(|(t, c)| line(t, *c)).collect();
    let partial: String = targets[..3].iter().map(|(t, c)| line(t, *c)).collect();
    std::fs::write(dir.join("all"), all).unwrap();
    std::fs::write(dir.join("partial"), partial).unwrap();
    let run = |sums: &str| {
        Command::new(script("formula.sh"))
            .arg("0.2.0")
            .arg(dir.join(sums))
            .output()
            .unwrap()
    };
    let (ok, missing) = (run("all"), run("partial"));
    let bad = Command::new(script("formula.sh"))
        .args(["v0.2.0", "all"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    let formula = String::from_utf8_lossy(&ok.stdout);
    assert!(formula.contains("class Trellis < Formula"));
    assert!(formula.contains("version \"0.2.0\""));
    for (t, c) in targets {
        let url =
            format!("url \"https://github.com/gAmUssA/trellis/releases/download/v0.2.0/trellis-v0.2.0-{t}.tar.gz\"");
        let sha = format!("sha256 \"{}\"", c.to_string().repeat(64));
        let at = formula.find(&url).unwrap_or_else(|| panic!("{url} in:\n{formula}"));
        assert!(
            formula[at..].trim_start_matches(&url).trim_start().starts_with(&sha),
            "{t}"
        );
    }
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("x86_64-unknown-linux-gnu"));
    assert_eq!(bad.status.code(), Some(2));
}
