//! Chrome/Chromium executable discovery (env override, OS app
//! bundles, PATH, Playwright cache, Windows Program Files).
use std::path::PathBuf;

pub(super) fn chrome_bin() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("DOMINION_CHROME") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let mac_apps: [&str; 4] = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    ];
    if cfg!(target_os = "macos") {
        if let Some(path) = mac_apps.iter().map(PathBuf::from).find(|path| path.is_file()) {
            return Some(path);
        }
    }
    let names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "brave-browser",
        "microsoft-edge",
    ];
    let found = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file());
    if found.is_some() {
        return found;
    }
    // Playwright's bundled Chromium is a real browser; without this the
    // browser e2e silently skips on machines that only have it.
    if let Some(home) = std::env::var_os("HOME") {
        let cache = PathBuf::from(home).join(".cache/ms-playwright");
        if let Ok(entries) = std::fs::read_dir(&cache) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("chromium-"))
                })
                .collect();
            dirs.sort();
            for dir in dirs.into_iter().rev() {
                for candidate in [
                    dir.join("chrome-linux64/chrome"),
                    dir.join("chrome-linux/chrome"),
                    dir.join("chrome-mac/Chromium.app/Contents/MacOS/Chromium"),
                ] {
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    // Windows: Chrome and Edge live under Program Files, not on PATH.
    #[cfg(target_os = "windows")]
    {
        let candidates: [PathBuf; 5] = [
            PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
            std::env::var("LOCALAPPDATA")
                .map(|local| PathBuf::from(local).join(r"Google\Chrome\Application\chrome.exe"))
                .unwrap_or_default(),
            PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        ];
        if let Some(path) = candidates.iter().map(PathBuf::as_path).find(|path| path.is_file()) {
            return Some(path.to_path_buf());
        }
    }
    None
}

pub(crate) fn running_as_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .is_ok_and(|s| s.lines().any(|l| l.starts_with("Uid:\t0\t")))
}
