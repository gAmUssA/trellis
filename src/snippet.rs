//! `trellis rex-snippet`: the init.lua lines that load trellis's Rex actions
//! from wherever this trellis is installed. trellis prints; it never edits
//! init.lua.

use std::path::{Component, Path, PathBuf};

const LUA: &str = "trellis.lua";

/// The two paths the lines need.
#[derive(Debug, PartialEq, Eq)]
struct Install {
    lua_dir: PathBuf,
    bin: PathBuf,
}

/// The Lua lines for the trellis at `exe`, or, when nothing is installed
/// beside it, for the `source` tree it was built from.
///
/// # Errors
///
/// The message to print when no `trellis.lua` is found, or when Lua's
/// `package.path` cannot express where it is.
pub fn snippet(exe: &Path, source: &Path) -> Result<String, String> {
    let found = locate(exe, source).ok_or_else(|| {
        format!(
            "found no {LUA} for {}: looked in share/trellis beside its bin folder and in {}. \
             Reinstall trellis with Homebrew, or run it from its release folder or source checkout.",
            exe.display(),
            source.join("rex").display()
        )
    })?;
    let dir = utf8(&found.lua_dir)?;
    if dir.contains([';', '?']) {
        return Err(format!(
            "Lua cannot load from {dir}: package.path gives ; and ? a meaning. Move trellis to a folder without them."
        ));
    }
    Ok(format!(
        "-- trellis actions for Rex: add to ~/.config/rex/init.lua, then run `rex config reload`.\n\
         package.path = package.path .. {}\n\
         require(\"trellis\").setup{{\n  \
           bin = {},\n  \
           -- key = \"ctrl+space>b\",   -- optional: a key that opens the board\n  \
           -- tree = true,            -- optional: open in the tree by parent\n\
         }}\n",
        quote(&format!(";{dir}/?.lua")),
        quote(utf8(&found.bin)?),
    ))
}

fn locate(exe: &Path, source: &Path) -> Option<Install> {
    // As it was run first, so a stable link is kept; then where links lead.
    let as_run = std::path::absolute(exe)
        .ok()
        .filter(|p| !p.components().any(|c| c == Component::ParentDir));
    let resolved = exe.canonicalize().ok();
    if let Some(found) = [&as_run, &resolved].into_iter().flatten().find_map(|p| installed(p)) {
        return Some(found);
    }
    let lua_dir = source.join("rex");
    lua_dir.join(LUA).is_file().then_some(Install {
        lua_dir,
        bin: as_run.or(resolved)?,
    })
}

/// The install whose `bin` folder holds `exe`. For a versioned Homebrew keg,
/// the links that outlive an upgrade.
fn installed(exe: &Path) -> Option<Install> {
    let name = exe.file_name()?;
    let root = exe.parent()?.parent()?;
    let prefixes = match homebrew_prefix(root) {
        Some(brew) => vec![brew.to_path_buf(), brew.join("opt/trellis")],
        None => vec![root.to_path_buf()],
    };
    prefixes.into_iter().find_map(|prefix| {
        let found = Install {
            lua_dir: prefix.join("share/trellis"),
            bin: prefix.join("bin").join(name),
        };
        (found.lua_dir.join(LUA).is_file() && found.bin.is_file()).then_some(found)
    })
}

/// `/opt/homebrew` for the keg `/opt/homebrew/Cellar/trellis/0.4.0`.
fn homebrew_prefix(keg: &Path) -> Option<&Path> {
    let cellar = keg.parent()?.parent()?;
    (cellar.file_name()? == "Cellar").then(|| cellar.parent())?
}

fn utf8(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| format!("{} is not UTF-8, so it cannot go in init.lua.", path.display()))
}

/// A Lua string literal.
fn quote(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("trellis-snippet-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir.canonicalize().unwrap())
        }

        fn file(&self, path: &str) -> PathBuf {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            path
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_release_folder_uses_its_own_share_even_through_a_link() {
        let dir = Dir::new("release");
        let exe = dir.file("trellis-v1/bin/trellis");
        dir.file("trellis-v1/share/trellis/trellis.lua");
        let link = dir.0.join("trellis-link");
        std::os::unix::fs::symlink(&exe, &link).unwrap();
        let want = Some(Install {
            lua_dir: dir.0.join("trellis-v1/share/trellis"),
            bin: exe.clone(),
        });
        assert_eq!(locate(&exe, Path::new("/none")), want);
        assert_eq!(locate(&link, Path::new("/none")), want);
    }

    #[test]
    fn an_unlinked_keg_uses_opt() {
        let dir = Dir::new("opt");
        let exe = dir.file("Cellar/trellis/1.0.0/bin/trellis");
        dir.file("Cellar/trellis/1.0.0/share/trellis/trellis.lua");
        std::fs::create_dir_all(dir.0.join("opt")).unwrap();
        std::os::unix::fs::symlink(dir.0.join("Cellar/trellis/1.0.0"), dir.0.join("opt/trellis")).unwrap();
        assert_eq!(
            locate(&exe, Path::new("/none")),
            Some(Install {
                lua_dir: dir.0.join("opt/trellis/share/trellis"),
                bin: dir.0.join("opt/trellis/bin/trellis"),
            })
        );
    }

    #[test]
    fn a_checkout_uses_its_rex_folder_and_a_lone_binary_is_an_error() {
        let dir = Dir::new("source");
        let exe = dir.file("target/release/trellis");
        let error = snippet(&exe, &dir.0).unwrap_err();
        assert!(error.contains("found no trellis.lua"), "{error}");
        dir.file("rex/trellis.lua");
        assert_eq!(
            locate(&exe, &dir.0),
            Some(Install {
                lua_dir: dir.0.join("rex"),
                bin: exe,
            })
        );
    }

    #[test]
    fn paths_are_escaped_and_ones_lua_cannot_search_are_refused() {
        assert_eq!(quote("a\\b\"c\nd"), "\"a\\\\b\\\"c\\nd\"");
        let dir = Dir::new("odd");
        let exe = dir.file("a;b/bin/trellis");
        dir.file("a;b/share/trellis/trellis.lua");
        assert!(snippet(&exe, Path::new("/none")).unwrap_err().contains("package.path"));
    }
}
