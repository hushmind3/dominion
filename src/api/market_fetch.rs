//! SSRF-guarded JSON fetching for marketplace/trend hubs: public
//! HTTPS only, DNS pinned to validated addresses, redirects re-checked,
//! body size capped.
use axum::http::header;
use serde_json::Value;
use std::time::Duration;

const MAX_MANIFEST: usize = 1024 * 1024;

pub(crate) fn public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(ip) => {
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_unspecified()
                && !ip.is_multicast()
                && !ip.is_broadcast()
                && !ip.is_documentation()
                && ip.octets()[0] != 0
                && ip.octets()[0] < 224
                && !(ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]))
                && !(ip.octets()[0] == 198 && matches!(ip.octets()[1], 18 | 19))
        }
        std::net::IpAddr::V6(ip) => ip
            .to_ipv4_mapped()
            .map(|ip| public_ip(ip.into()))
            .unwrap_or_else(|| {
                ip.segments()[0] & 0xe000 == 0x2000
                    && !(ip.segments()[0] == 0x2001 && ip.segments()[1] == 0x0db8)
            }),
    }
}

pub(crate) fn allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some()
}

/// Fetches one JSON document from a public HTTPS address. DNS is pinned to
/// public addresses for every hop and redirects are re-validated, so a
/// manifest source cannot reach loopback, a private network or a metadata
/// endpoint.
pub(crate) async fn fetch_json(url: reqwest::Url) -> Result<Value, String> {
    fetch_json_with(url, Duration::from_secs(20)).await
}

pub(crate) async fn fetch_json_with(url: reqwest::Url, timeout: Duration) -> Result<Value, String> {
    let mut url = url;
    for _ in 0..3 {
        let host = url.host_str().ok_or("주소에 호스트가 없습니다.")?.to_string();
        let addresses = match tokio::time::timeout(
            Duration::from_secs(8),
            tokio::net::lookup_host((host.as_str(), 443)),
        )
        .await
        {
            Ok(Ok(addresses)) => addresses
                .filter(|address| public_ip(address.ip()))
                .collect::<Vec<_>>(),
            _ => return Err("마켓 주소를 확인하지 못했습니다.".into()),
        };
        if addresses.is_empty() {
            return Err("공개 HTTPS 주소만 사용할 수 있습니다.".into());
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .resolve_to_addrs(&host, &addresses)
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "마켓 요청을 준비하지 못했습니다.".to_string())?;
        let response = client
            .get(url.clone())
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| "마켓 주소에 연결하지 못했습니다.".to_string())?;
        if response.status().is_redirection() {
            let next = response
                .headers()
                .get(header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| url.join(value).ok())
                .filter(allowed);
            match next {
                Some(next) => {
                    url = next;
                    continue;
                }
                None => return Err("지원하지 않는 마켓 리다이렉트입니다.".into()),
            }
        }
        if !response.status().is_success() {
            return Err(format!("마켓 응답 HTTP {}", response.status()));
        }
        let mut body = Vec::new();
        let mut response = response;
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if body.len() + chunk.len() > MAX_MANIFEST {
                        return Err("마켓 파일이 지원 크기를 넘습니다.".into());
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(_) => return Err("마켓 응답이 중간에 끊겼습니다.".into()),
            }
        }
        return serde_json::from_slice(&body).map_err(|_| "마켓 JSON 형식이 아닙니다.".into());
    }
    Err("마켓 리다이렉트가 너무 많습니다.".into())
}

