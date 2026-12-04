//! The few places where Linux, macOS and Windows differ: where the user's folders are and which
//! file names an executable can have. Everything takes its environment as an argument so the
//! tests need no process state.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Unix,
    Windows,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) { Os::Windows } else { Os::Unix }
    }
}

/// The user's home directory: `HOME` on Linux and macOS, `USERPROFILE` on Windows.
pub fn home() -> Option<PathBuf> {
    std::env::home_dir().filter(|p| !p.as_os_str().is_empty())
}

/// Where a user-level `igris.toml` lives: `~/.config/igris/igris.toml`, or on Windows
/// `%APPDATA%\igris\igris.toml` (falling back to `~\AppData\Roaming`).
pub fn user_config_file(os: Os, home: &Path, appdata: Option<&Path>) -> PathBuf {
    match os {
        Os::Unix => home.join(".config").join("igris").join("igris.toml"),
        Os::Windows => appdata
            .map(Path::to_path_buf)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("igris")
            .join("igris.toml"),
    }
}

/// `user_config_file` for the platform this program runs on.
pub fn user_config_file_here(home: &Path) -> PathBuf {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    user_config_file(Os::current(), home, appdata.as_deref())
}

/// The file names an executable called `name` can have: just `name` on Unix; on Windows also `name`
/// with each extension of `PATHEXT` (`.EXE;.CMD;...`), because `claude` is `claude.cmd` there.
pub fn executable_names(os: Os, name: &str, pathext: Option<&str>) -> Vec<String> {
    match os {
        Os::Unix => vec![name.to_string()],
        Os::Windows => {
            let mut v = vec![name.to_string()];
            let ext = pathext.unwrap_or(".COM;.EXE;.BAT;.CMD");
            v.extend(
                ext.split(';')
                    .filter(|e| e.starts_with('.'))
                    .map(|e| format!("{name}{}", e.to_ascii_lowercase())),
            );
            v
        }
    }
}

/// `executable_names` for the platform this program runs on.
pub fn executable_names_here(name: &str) -> Vec<String> {
    let pathext = std::env::var("PATHEXT").ok();
    executable_names(Os::current(), name, pathext.as_deref())
}

/// The program to start for the bare name `name`. `Command` finds only `name.exe` on Windows, but
/// npm installs `claude` and `codex` as `.cmd` files; so there the first `PATHEXT` match in `dirs`
/// is returned. The extensionless file npm puts beside it is a shell script Windows cannot start,
/// so it never counts. On Unix, and when nothing matches, the name itself comes back and the spawn
/// error names it.
pub fn program(
    os: Os,
    name: &str,
    dirs: &[PathBuf],
    pathext: Option<&str>,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    if os == Os::Unix || name.contains(['/', '\\']) {
        return PathBuf::from(name);
    }
    let names = if Path::new(name).extension().is_some() {
        vec![name.to_string()]
    } else {
        // Only what `Command` can start: a `.ps1` or `.vbs` in PATHEXT would win and then fail to run.
        let mut v = executable_names(os, name, pathext).split_off(1);
        v.retain(|n| {
            [".com", ".exe", ".bat", ".cmd"]
                .iter()
                .any(|e| n.ends_with(e))
        });
        v
    };
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| exists(p))
        .unwrap_or_else(|| PathBuf::from(name))
}

/// `program` for this machine: the folders of `PATH`, the extensions of `PATHEXT`, the real disk.
pub fn program_here(name: &str) -> PathBuf {
    let dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let pathext = std::env::var("PATHEXT").ok();
    program(
        Os::current(),
        name,
        &dirs,
        pathext.as_deref(),
        Path::is_file,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_config_lives_where_each_platform_expects() {
        let home = Path::new("/home/u");
        assert_eq!(
            user_config_file(Os::Unix, home, None),
            Path::new("/home/u/.config/igris/igris.toml")
        );
        assert_eq!(
            user_config_file(
                Os::Windows,
                Path::new(r"C:\Users\u"),
                Some(Path::new(r"C:\Users\u\AppData\Roaming"))
            ),
            Path::new(r"C:\Users\u\AppData\Roaming")
                .join("igris")
                .join("igris.toml")
        );
        assert_eq!(
            user_config_file(Os::Windows, Path::new("home"), None),
            Path::new("home")
                .join("AppData")
                .join("Roaming")
                .join("igris")
                .join("igris.toml"),
            "no APPDATA falls back to the usual place"
        );
    }

    #[test]
    fn on_windows_an_executable_can_carry_an_extension() {
        assert_eq!(
            executable_names(Os::Unix, "claude", Some(".EXE")),
            ["claude"]
        );
        assert_eq!(
            executable_names(Os::Windows, "claude", Some(".EXE;.CMD")),
            ["claude", "claude.exe", "claude.cmd"]
        );
        assert_eq!(
            executable_names(Os::Windows, "herdr", None),
            ["herdr", "herdr.com", "herdr.exe", "herdr.bat", "herdr.cmd"],
            "the default PATHEXT"
        );
        assert_eq!(
            executable_names(Os::Windows, "x", Some("junk;.EXE")),
            ["x", "x.exe"],
            "garbage entries are ignored"
        );
    }

    #[test]
    fn a_bare_name_resolves_to_the_cmd_file_npm_installs_on_windows() {
        // npm puts three files in one folder: `claude` (a shell script), `claude.cmd`, `claude.ps1`.
        let dirs = [PathBuf::from(r"C:\Windows"), PathBuf::from(r"C:\npm")];
        let there = |p: &Path| {
            p.starts_with(r"C:\npm") && (p.ends_with("claude") || p.ends_with("claude.cmd"))
        };
        let pathext = Some(".COM;.EXE;.BAT;.CMD");
        assert_eq!(
            program(Os::Windows, "claude", &dirs, pathext, there),
            Path::new(r"C:\npm").join("claude.cmd"),
            "never the extensionless script, which Windows cannot start"
        );
        assert_eq!(
            program(Os::Windows, "nothing", &dirs, pathext, there),
            Path::new("nothing"),
            "not found: the bare name, so the error names it"
        );
        assert_eq!(
            program(Os::Windows, "claude.cmd", &dirs, pathext, there),
            Path::new(r"C:\npm").join("claude.cmd"),
            "a name that already has its extension"
        );
        let both = |p: &Path| {
            p.starts_with(r"C:\npm") && (p.ends_with("npm.ps1") || p.ends_with("npm.cmd"))
        };
        assert_eq!(
            program(Os::Windows, "npm", &dirs, Some(".PS1;.CMD"), both),
            Path::new(r"C:\npm").join("npm.cmd"),
            "a script PowerShell would run is not a program Command can start"
        );
        assert_eq!(
            program(Os::Unix, "claude", &dirs, pathext, there),
            Path::new("claude"),
            "Unix starts the bare name itself"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_cmd_file_on_the_path_starts_by_its_bare_name() {
        let dir = crate::testdir::make("cmd-spawn");
        std::fs::write(dir.join("igris-fake.cmd"), "@echo started\r\n").unwrap();
        std::fs::write(dir.join("igris-fake"), "#!/bin/sh\n").unwrap();
        let found = program(Os::Windows, "igris-fake", &[dir], None, Path::is_file);
        let out = std::process::Command::new(found).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "started");
    }

    #[test]
    fn the_home_directory_is_known_and_not_empty() {
        // This program runs with a home directory in CI and on a developer machine.
        assert!(home().is_some_and(|h| h.is_absolute()));
    }
}
