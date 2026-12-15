/// Content-Security-Policy for the page the engine serves. `script-src` is
/// limited to the bundle itself plus the three external SDKs the UI actually
/// loads (Google sign-in, PortOne identity, Toss payments); no inline script
/// and no other origin can run on the page. The SDKs still need their frames
/// and API hosts, and avatars/artwork load as images, so those directives are
/// wider — scripts are the boundary that matters for storage access. API
/// routes are excluded: OAuth callback pages under `/api/` carry their own
/// inline close script, and JSON needs no policy.
pub(crate) const PAGE_CSP: &str = "default-src 'self'; \
    script-src 'self' https://accounts.google.com https://cdn.portone.io https://js.tosspayments.com; \
    style-src 'self' 'unsafe-inline' https://accounts.google.com; \
    img-src 'self' data: blob: https:; \
    font-src 'self' data:; \
    media-src 'self' data: blob:; \
    connect-src 'self' https://dominion-cloud.dominion-hushmind.workers.dev https://accounts.google.com https://*.portone.io https://*.tosspayments.com; \
    frame-src https://accounts.google.com https://*.portone.io https://*.tosspayments.com; \
    worker-src 'self' blob:; \
    object-src 'none'; \
    base-uri 'self'; \
    form-action 'self' https://*.portone.io https://*.tosspayments.com";

pub(crate) fn page_needs_csp(path: &str) -> bool {
    !path.starts_with("/api/")
}


#[cfg(test)]
mod tests {
    use super::{page_needs_csp, PAGE_CSP};

    #[test]
    fn script_src_is_limited_to_the_loaded_sdks() {
        let script = PAGE_CSP
            .split(';')
            .map(str::trim)
            .find(|directive| directive.starts_with("script-src"))
            .expect("script-src directive");
        assert_eq!(
            script,
            "script-src 'self' https://accounts.google.com https://cdn.portone.io https://js.tosspayments.com"
        );
        assert!(!PAGE_CSP.contains("'unsafe-eval'"));
        assert!(page_needs_csp("/"));
        assert!(page_needs_csp("/assets/index.js"));
        assert!(!page_needs_csp("/api/health"));
        assert!(!page_needs_csp("/api/cloud-auth/google/callback"));
    }
}
