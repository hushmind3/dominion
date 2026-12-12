//! Native home and executable discovery shared by CLI inference, login and MCP.
//! Windows npm installs both a POSIX shim and a .cmd launcher; the POSIX shim
//! must never win executable discovery on Windows.
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

pub fn home_dir() -> Option<PathBuf> {
    select_home(
        cfg!(windows),
        std::env::var_os("HOME"),
        std::env::var_os("USERPROFILE"),
    )
}

fn select_home(
    windows: bool,
    home: Option<OsString>,
    profile: Option<OsString>,
) -> Option<PathBuf> {
    let nonempty = |value: Option<OsString>| value.filter(|value| !value.is_empty());
    if windows {
        nonempty(profile).or_else(|| nonempty(home))
    } else {
        nonempty(home).or_else(|| nonempty(profile))
    }
    .map(PathBuf::from)
}

pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default();
    if let Some(home) = home_dir() {
        dirs.extend([
            home.join(".local/bin"),
            home.join(".bun/bin"),
            home.join(".npm-global/bin"),
            home.join(".volta/bin"),
            home.join(".local/share/mise/shims"),
            home.join(".asdf/shims"),
        ]);
        #[cfg(not(windows))]
        if let Ok(versions) = std::fs::read_dir(home.join(".nvm/versions/node")) {
            let mut bins = versions
                .flatten()
                .map(|entry| entry.path().join("bin"))
                .collect::<Vec<_>>();
            bins.sort();
            bins.reverse();
            dirs.extend(bins);
        }
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.extend([
                PathBuf::from(&local).join("Volta/bin"),
                PathBuf::from(local).join("Microsoft/WinGet/Links"),
            ]);
        }
        if let Some(programs) = std::env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(programs).join("nodejs"));
        }
        for programs in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(programs) = std::env::var_os(programs) {
                let git = PathBuf::from(programs).join("Git");
                dirs.push(git.join("usr/bin"));
                dirs.push(git.join("bin"));
            }
        }
        for name in ["NVM_HOME", "NVM_SYMLINK"] {
            if let Some(value) = std::env::var_os(name).filter(|value| !value.is_empty()) {
                dirs.push(value.into());
            }
        }
    }
    #[cfg(not(windows))]
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    dirs
}

fn candidates(path: &Path, windows: bool) -> Vec<PathBuf> {
    if !windows {
        return vec![path.to_path_buf()];
    }
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        if ["exe", "com", "cmd", "bat"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
        {
            return vec![path.to_path_buf()];
        }
    }
    // In particular, do not return the extensionless POSIX npm shim.
    ["exe", "com", "cmd", "bat"]
        .map(|extension| {
            let mut name = path.as_os_str().to_os_string();
            name.push(format!(".{extension}"));
            PathBuf::from(name)
        })
        .to_vec()
}

pub fn executable(name: impl AsRef<Path>) -> Option<PathBuf> {
    let path = name.as_ref();
    if path.is_absolute() || path.components().count() > 1 {
        return candidates(path, cfg!(windows))
            .into_iter()
            .find(|candidate| candidate.is_file());
    }
    search_dirs()
        .into_iter()
        .flat_map(|dir| candidates(&dir.join(path), cfg!(windows)))
        .find(|candidate| candidate.is_file())
}

pub fn child_path(executable: &Path) -> Option<OsString> {
    let mut dirs = Vec::new();
    if let Some(parent) = executable
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
    {
        dirs.push(parent.to_path_buf());
    }
    dirs.extend(search_dirs());
    std::env::join_paths(dirs).ok()
}

/// Start standard npm Node shims directly through Node on Windows. This keeps
/// JSON, quotes, percent signs and multiline model prompts out of cmd parsing.
/// Other native/batch executables retain Rust's normal argument encoding.
pub fn command(program: impl AsRef<Path>) -> tokio::process::Command {
    let program = program.as_ref();
    let resolved = executable(program).unwrap_or_else(|| program.to_path_buf());
    #[cfg(windows)]
    if resolved
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cmd"))
    {
        if let Ok(shim) = std::fs::read_to_string(&resolved) {
            if let Some(target) = npm_node_target(&shim)
                .and_then(|relative| resolved.parent().map(|parent| parent.join(relative)))
                .filter(|target| target.is_file())
            {
                let node = resolved
                    .parent()
                    .map(|parent| parent.join("node.exe"))
                    .filter(|node| node.is_file())
                    .or_else(|| executable("node"));
                if let Some(node) = node {
                    let mut command = tokio::process::Command::new(node);
                    command.arg(target);
                    if let Some(path) = child_path(&resolved) {
                        command.env("PATH", path);
                    }
                    return command;
                }
            }
        }
    }
    let mut command = tokio::process::Command::new(&resolved);
    if let Some(path) = child_path(&resolved) {
        command.env("PATH", path);
    }
    command
}

#[cfg(any(windows, test))]
fn npm_node_target(shim: &str) -> Option<&str> {
    for line in shim.lines() {
        let Some((prefix, rest)) = line.rsplit_once("\"%dp0%\\") else {
            continue;
        };
        if !prefix.trim_end().ends_with("\"%_prog%\"") {
            continue;
        }
        let Some((target, tail)) = rest.split_once('"') else {
            continue;
        };
        if tail.trim() == "%*"
            && !target.contains('%')
            && [".js", ".cjs", ".mjs"]
                .iter()
                .any(|extension| target.ends_with(extension))
        {
            return Some(target);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_profile_works_without_home_and_ignores_an_empty_home() {
        let profile = OsString::from(r"C:\Users\사용자 Name");
        assert_eq!(
            select_home(true, None, Some(profile.clone())),
            Some(PathBuf::from(&profile))
        );
        assert_eq!(
            select_home(true, Some("".into()), Some(profile.clone())),
            Some(PathBuf::from(&profile))
        );
        assert_eq!(
            select_home(true, Some("other".into()), Some(profile.clone())),
            Some(PathBuf::from(profile))
        );
        assert_eq!(
            select_home(false, Some("/Users/owner".into()), None),
            Some(PathBuf::from("/Users/owner"))
        );
    }

    #[test]
    fn windows_skips_posix_shims_and_keeps_explicit_native_paths() {
        assert_eq!(
            candidates(Path::new("npx"), true),
            ["npx.exe", "npx.com", "npx.cmd", "npx.bat"].map(PathBuf::from)
        );
        assert_eq!(
            candidates(Path::new("tool.CMD"), true),
            vec![PathBuf::from("tool.CMD")]
        );
        assert_eq!(
            candidates(Path::new("npx"), false),
            vec![PathBuf::from("npx")]
        );
    }

    #[test]
    fn standard_npm_shims_keep_the_node_entrypoint_without_parsing_arguments() {
        let shim = "endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\npm\\bin\\npx-cli.js\" %*\r\n";
        assert_eq!(
            npm_node_target(shim),
            Some(r"node_modules\npm\bin\npx-cli.js")
        );
        assert_eq!(npm_node_target("echo \"%dp0%\\unrelated.js\" %*"), None);
        assert_eq!(
            npm_node_target("\"%_prog%\" --extra \"%dp0%\\custom.js\" %*"),
            None
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn windows_npm_shim_preserves_multiline_json_and_special_characters() {
        let root =
            std::env::temp_dir().join(format!("dominion Windows 사용자 {}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let shim = root.join("fixture.cmd");
        std::fs::write(root.join("fixture"), "#!/bin/sh\nexit 99\n").unwrap();
        std::fs::write(
            root.join("entry.js"),
            "console.log(JSON.stringify(process.argv.slice(2)))",
        )
        .unwrap();
        std::fs::write(
            &shim,
            "@ECHO OFF\r\n\"%_prog%\"  \"%dp0%\\entry.js\" %*\r\n",
        )
        .unwrap();
        assert_eq!(executable(root.join("fixture")), Some(shim.clone()));
        let args = [
            "first line\n둘째 줄",
            r#"{"path":"C:\Users\Some Name","text":"a & b | c %PATH% ^ !"}"#,
        ];
        let output = command(shim).args(args).output().await.unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            serde_json::from_slice::<Vec<String>>(&output.stdout).unwrap(),
            args
        );
        std::fs::remove_file(root.join("entry.js")).unwrap();
        std::fs::remove_file(root.join("fixture")).unwrap();
        std::fs::remove_file(root.join("fixture.cmd")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
