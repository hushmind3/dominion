//! Web client embedded at build time so one `dominion` executable is both the
//! HTTP/API server and the browser client on port 4317. When a `web/dist`
//! directory exists on disk it still takes precedence (live development).
include!(concat!(env!("OUT_DIR"), "/embedded_web.rs"));

pub fn available() -> bool {
    FILES.iter().any(|(name, _, _)| *name == "index.html")
}

pub fn lookup(path: &str) -> Option<(&'static [u8], &'static str)> {
    let clean = path.trim_start_matches('/');
    let name = if clean.is_empty() { "index.html" } else { clean };
    FILES
        .iter()
        .find(|(file, _, _)| *file == name)
        .map(|(_, bytes, mime)| (*bytes, *mime))
        .or_else(|| {
            // SPA routes fall back to index.html, but missing assets stay 404.
            if name.starts_with("assets/") || name.starts_with("api/") {
                None
            } else {
                FILES
                    .iter()
                    .find(|(file, _, _)| *file == "index.html")
                    .map(|(_, bytes, mime)| (*bytes, *mime))
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_web_lookup_serves_index_and_rejects_missing_assets() {
        if !available() {
            return; // cargo test without a built frontend still compiles; release embeds it.
        }
        let (index, mime) = lookup("/").expect("embedded index");
        assert!(mime.starts_with("text/html"));
        assert!(!index.is_empty());
        assert!(lookup("/settings").is_some(), "SPA routes fall back to index.html");
        assert!(lookup("/assets/does-not-exist.js").is_none());
    }
}
