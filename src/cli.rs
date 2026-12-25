//! Command-line arguments. Enter starts an agent team by default; `--demo`
//! swaps in the stand-in fake agent (ADR 0013).

use std::path::PathBuf;

/// What the command line asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cli {
    Help,
    Version,
    /// Print the init.lua lines that load trellis in Rex.
    RexSnippet,
    Run(RunArgs),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunArgs {
    /// Enter runs the stand-in fake agent instead of a team.
    pub demo: bool,
    /// Open in the tree by parent instead of the status sections.
    pub tree: bool,
    pub select: Option<String>,
    pub dir: PathBuf,
}

/// Parse the arguments after the program name. An error is the message to
/// print before exiting with usage status 2.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut demo = false;
    let mut team = false;
    let mut tree = false;
    let mut select = None;
    let mut dir = None;
    let mut args = args.into_iter().peekable();
    // Only as the first word; ./rex-snippet still names a directory.
    if args.next_if(|arg| arg == "rex-snippet").is_some() {
        return match args.next().as_deref() {
            None => Ok(Cli::RexSnippet),
            Some("-h" | "--help") => Ok(Cli::Help),
            Some(extra) => Err(format!("trellis rex-snippet takes no arguments, got {extra}.")),
        };
    }
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Cli::Help),
            "-V" | "--version" => return Ok(Cli::Version),
            "--demo" => demo = true,
            "--tree" => tree = true,
            // Teams are the default; the flag stays for scripts and old bindings.
            "--team" => team = true,
            "--select" => match args.next() {
                Some(id) if !id.starts_with('-') => select = Some(id),
                _ => return Err("--select needs a bean id, such as --select demo-f3c0.".into()),
            },
            flag if flag.starts_with('-') => {
                return Err(format!("trellis has no option {flag}. Run trellis --help for usage."));
            }
            path if dir.is_none() => dir = Some(PathBuf::from(path)),
            _ => return Err("trellis takes at most one PROJECT_DIR. Run trellis --help for usage.".into()),
        }
    }
    if demo && team {
        return Err("--demo and --team ask for different agents; pass one.".into());
    }
    Ok(Cli::Run(RunArgs {
        demo,
        tree,
        select,
        dir: dir.unwrap_or_else(|| PathBuf::from(".")),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Cli, String> {
        parse(args.iter().map(|s| s.to_string()))
    }

    fn args(demo: bool, select: Option<&str>, dir: &str) -> Cli {
        Cli::Run(RunArgs {
            demo,
            tree: false,
            select: select.map(String::from),
            dir: PathBuf::from(dir),
        })
    }

    #[test]
    fn teams_are_the_default_and_demo_swaps_in_the_stand_in() {
        assert_eq!(run(&[]), Ok(args(false, None, ".")));
        assert_eq!(
            run(&["--team", "proj"]),
            Ok(args(false, None, "proj")),
            "--team is still accepted"
        );
        assert_eq!(run(&["--demo"]), Ok(args(true, None, ".")));
        assert_eq!(
            run(&["proj", "--select", "demo-f3c0", "--demo"]),
            Ok(args(true, Some("demo-f3c0"), "proj"))
        );
        assert_eq!(run(&["-V"]), Ok(Cli::Version));
        assert_eq!(run(&["x", "--help"]), Ok(Cli::Help));
    }

    #[test]
    fn tree_opens_the_tree_with_any_other_option() {
        let Ok(Cli::Run(got)) = run(&["--tree", "--demo", "proj"]) else {
            panic!("--tree is an option of a run");
        };
        assert!(got.tree && got.demo);
        assert_eq!(got.dir, PathBuf::from("proj"));
    }

    #[test]
    fn rex_snippet_is_a_command_only_as_the_first_word() {
        assert_eq!(run(&["rex-snippet"]), Ok(Cli::RexSnippet));
        assert_eq!(run(&["rex-snippet", "--help"]), Ok(Cli::Help));
        assert_eq!(run(&["./rex-snippet"]), Ok(args(false, None, "./rex-snippet")));
        assert_eq!(run(&["--demo", "rex-snippet"]), Ok(args(true, None, "rex-snippet")));
        assert!(run(&["rex-snippet", "x"]).unwrap_err().contains("takes no arguments"));
    }

    #[test]
    fn bad_arguments_say_what_to_do() {
        assert!(run(&["--demo", "--team"]).unwrap_err().contains("pass one"));
        assert!(run(&["--select"]).unwrap_err().contains("needs a bean id"));
        assert!(run(&["--select", "--demo"]).unwrap_err().contains("needs a bean id"));
        assert!(run(&["--teams"]).unwrap_err().contains("no option --teams"));
        assert!(run(&["a", "b"]).unwrap_err().contains("at most one PROJECT_DIR"));
    }
}
