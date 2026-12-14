//! Optional web/HTTP implementation.
use super::*;
#[path = "native_search_cache.rs"] mod search_cache_mod;
use search_cache_mod::{grace_for, search_cache, search_cache_key, search_client, ProviderReply, SEARCH_CACHE_TTL};

fn public_http_ip(ip: std::net::IpAddr) -> bool {
    use std::net::{IpAddr, Ipv4Addr};
    match ip {
        IpAddr::V4(v4) => {
            let n=v4.octets();
            !v4.is_private() && !v4.is_loopback() && !v4.is_link_local()
                && !v4.is_multicast() && !v4.is_broadcast() && !v4.is_unspecified()
                && !v4.is_documentation()
                && n[0]!=0 && n[0]<224
                && !(n[0]==100 && (64..=127).contains(&n[1]))
                && !(n[0]==192 && n[1]==0 && n[2]==0)
                && !(n[0]==192 && n[1]==88 && n[2]==99)
                && !(n[0]==198 && (18..=19).contains(&n[1]))
            && v4!=Ipv4Addr::new(255,255,255,255)
        }
        IpAddr::V6(v6) => {
            if let Some(mapped)=v6.to_ipv4_mapped() {
                return public_http_ip(IpAddr::V4(mapped));
            }
            let segments=v6.segments();
            !v6.is_loopback() && !v6.is_unspecified() && !v6.is_multicast()
                && !v6.is_unique_local() && !v6.is_unicast_link_local()
                && !(segments[0]==0x2001 && segments[1]==0x0db8)
                && !(segments[0]==0x2001 && segments[1]==0)
        }
    }
}

pub(super) fn public_http_url(url: &str) -> Result<reqwest::Url, String> {
    let parsed=reqwest::Url::parse(url).map_err(|error|error.to_string())?;
    if !matches!(parsed.scheme(),"http"|"https") {
        return Err("http_fetch는 공개 HTTP(S) URL만 허용합니다.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("http_fetch URL에 사용자 인증 정보를 넣을 수 없습니다.".into());
    }
    let host=parsed.host_str().ok_or("URL 호스트가 없습니다.")?;
    let name=host.trim_matches(|ch|ch=='['||ch==']').trim_end_matches('.').to_ascii_lowercase();
    if name.is_empty() || name=="localhost" || name.ends_with(".localhost")
        || name.ends_with(".local") || name.ends_with(".internal")
        || name.ends_with(".lan") || name.ends_with(".home.arpa")
        || name.ends_with(".invalid") || name.ends_with(".test") {
        return Err("내부 네트워크 호스트는 http_fetch에서 사용할 수 없습니다.".into());
    }
    if let Ok(ip)=name.parse::<std::net::IpAddr>() {
        if !public_http_ip(ip) {
            return Err("내부 또는 예약된 IP로의 http_fetch 요청을 차단했습니다.".into());
        }
    }
    Ok(parsed)
}

pub(super) fn append_http_chunk(output:&mut Vec<u8>,chunk:&[u8])->bool {
    let room=HTTP_FETCH_LIMIT.saturating_sub(output.len());
    output.extend_from_slice(&chunk[..chunk.len().min(room)]);
    chunk.len()>room
}

pub(crate) async fn http_fetch_range(url:&str,start:usize,maximum:usize)->Result<Value,String>{
    tokio::time::timeout(Duration::from_secs(12),http_fetch_inner(url,start,maximum.clamp(512,16000)))
        .await.map_err(|_|"웹페이지 읽기 시간이 초과됐습니다.")?
}
pub(crate) async fn http_fetch_inner(url: &str, start: usize, maximum: usize) -> Result<Value, String> {
    let mut current=public_http_url(url)?;
    for redirect in 0..=HTTP_REDIRECT_LIMIT {
        let hostname=current.host_str().ok_or("URL 호스트가 없습니다.")?
            .trim_matches(|ch|ch=='['||ch==']').to_string();
        let port=current.port_or_known_default().ok_or("URL 포트가 없습니다.")?;
        let client_builder=reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30));
        // Resolve exactly once and pin that address for this request. Every
        // resolved address must be public to prevent mixed DNS answer bypasses.
        let client_builder=if hostname.parse::<std::net::IpAddr>().is_ok() {
            client_builder
        } else {
            let resolved=tokio::net::lookup_host((hostname.as_str(),port))
                .await.map_err(|error|format!("공개 주소 DNS 조회 실패: {error}"))?
                .collect::<Vec<_>>();
            if resolved.is_empty() || resolved.iter().any(|addr|!public_http_ip(addr.ip())) {
                return Err("DNS가 사설 또는 예약된 네트워크 주소를 반환했습니다.".into());
            }
            client_builder.resolve(&hostname,resolved[0])
        };
        let response=client_builder.build().map_err(|error|error.to_string())?
            .get(current.clone())
            .header("User-Agent","DOMINION/0.2 (+rust)")
            .send().await.map_err(|error|error.to_string())?;
        if response.status().is_redirection() {
            if redirect==HTTP_REDIRECT_LIMIT {
                return Err("http_fetch 리다이렉션 상한을 초과했습니다.".into());
            }
            let location=response.headers().get(reqwest::header::LOCATION)
                .and_then(|value|value.to_str().ok())
                .ok_or("리다이렉션 Location 헤더가 없습니다.")?;
            let next=current.join(location).map_err(|error|error.to_string())?;
            current=public_http_url(next.as_str())?;
            continue;
        }
        let status=response.status().as_u16();
        let content_type=response.headers().get(reqwest::header::CONTENT_TYPE)
            .and_then(|value|value.to_str().ok()).unwrap_or("").to_string();
        let mut response=response;
        let mut bytes=Vec::new();
        let mut truncated=false;
        while let Some(chunk)=response.chunk().await.map_err(|error|error.to_string())? {
            if append_http_chunk(&mut bytes,&chunk) {
                truncated=true;
                break;
            }
        }
        let body=String::from_utf8_lossy(&bytes);
        let text=if content_type.contains("html") {strip_html(&body)} else {body.into_owned()};
        let clipped=text.chars().skip(start).take(maximum).collect::<String>();
        let total_chars=text.chars().count();
        truncated|=start.saturating_add(clipped.chars().count())<total_chars;
        return Ok(json!({
            "status":status,"contentType":content_type,"text":clipped,
            "truncated":truncated,"maxResponseBytes":HTTP_FETCH_LIMIT,
            "redirects":redirect,"startChar":start,"nextStartChar":if start+clipped.chars().count()<total_chars{Some(start+clipped.chars().count())}else{None}
        }));
    }
    Err("http_fetch 리다이렉션 상한을 초과했습니다.".into())
}

/// The test-only override is constrained to a loopback HTTP endpoint, so
/// a test cannot accidentally query public providers or arbitrary LAN hosts.

// ---------------------------------------------------------------------------
// Public web search
//
// Providers return *structured* hits (title, url, snippet, publication date)
// and every failure is reported with its reason. Results are parsed with a
// real HTML/XML reader instead of splitting the response on marker strings.
// No provider needs an account or an API key; key-gated services stay optional
// (see docs/AGENT-BASICS-2026-12-13.md).
// ---------------------------------------------------------------------------

const SEARCH_RESULT_LIMIT: usize = 10;
const SEARCH_TITLE_CHARS: usize = 180;
const SEARCH_SNIPPET_CHARS: usize = 400;
const SEARCH_BODY_LIMIT: usize = 512 * 1024;
const SEARCH_PROVIDER_TIMEOUT: Duration = Duration::from_secs(4);

/// The test-only override is constrained to a loopback HTTP endpoint, so
/// a test cannot accidentally query public providers or arbitrary LAN hosts.
fn web_search_test_endpoint()->Option<String>{
    let raw=std::env::var("DOMINION_WEB_SEARCH_TEST_ENDPOINT").ok()?;
    let endpoint=reqwest::Url::parse(&raw).ok()?;
    (endpoint.scheme()=="http"
        && matches!(endpoint.host_str(),Some("127.0.0.1"|"localhost"))
    ).then_some(raw)
}


fn clamp_chars(text:&str,limit:usize)->String{
    let trimmed=text.trim();
    if trimmed.chars().count()<=limit{return trimmed.to_string();}
    let mut out:String=trimmed.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// One provider-neutral hit. `snippet` and `publishedAt` stay null when the
/// provider does not publish them: a missing field is never invented.
fn search_hit(
    title:&str,url:&str,snippet:Option<String>,published:Option<String>,provider:&str,
)->Value{
    json!({
        "title":clamp_chars(title,SEARCH_TITLE_CHARS),
        "url":url,
        "snippet":snippet.map(|text|clamp_chars(&normalize_space(&text),SEARCH_SNIPPET_CHARS)),
        "publishedAt":published,
        "provider":provider,
    })
}

fn normalize_space(text:&str)->String{
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(text:&str)->String{
    if !text.contains('&'){return text.to_string();}
    let mut out=String::with_capacity(text.len());
    let mut rest=text;
    while let Some(start)=rest.find('&'){
        out.push_str(&rest[..start]);
        let tail=&rest[start..];
        // Longest named entity we decode is "&hellip;" (8 bytes incl. '&').
        // The window is cut at a character boundary: entity names are ASCII,
        // but the text after them is not.
        let mut window_end=tail.len().min(12);
        while !tail.is_char_boundary(window_end) { window_end-=1; }
        let window=&tail[..window_end];
        let Some(end)=window.find(';') else{
            out.push('&');
            rest=&tail[1..];
            continue;
        };
        let entity=&window[1..end];
        let replacement=match entity{
            "amp"=>Some('&'),"lt"=>Some('<'),"gt"=>Some('>'),"quot"=>Some('"'),
            "apos"=>Some('\''),"nbsp"=>Some(' '),"hellip"=>Some('…'),
            "mdash"=>Some('—'),"ndash"=>Some('–'),"middot"=>Some('·'),
            "rsquo"=>Some('’'),"lsquo"=>Some('‘'),"ldquo"=>Some('“'),"rdquo"=>Some('”'),
            _ => None,
        };
        let numeric=replacement.is_none().then(||{
            if let Some(hex)=entity.strip_prefix("#x").or_else(||entity.strip_prefix("#X")){
                u32::from_str_radix(hex,16).ok().and_then(char::from_u32)
            }else{
                entity.strip_prefix('#').and_then(|dec|dec.parse::<u32>().ok())
                    .and_then(char::from_u32)
            }
        }).flatten();
        match replacement.or(numeric){
            Some(ch)=>{out.push(ch);rest=&tail[end+1..];}
            None=>{out.push('&');rest=&tail[1..];}
        }
    }
    out.push_str(rest);
    out
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&value[index + 1..index + 3], 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(if bytes[index] == b'+' { b' ' } else { bytes[index] });
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    normalize_space(&decode_entities(&out))
}

/// DuckDuckGo link targets are wrapped in a redirect (`/l/?uddg=<url>`).
/// Return only a real public destination, so the model never cites the
/// search engine's own redirect as the source.
fn resolve_result_url(raw: &str) -> Option<String> {
    let href = raw.trim();
    let absolute = if let Some(rest) = href.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        href.to_string()
    };
    let decoded = if let Some(index) = absolute.find("uddg=") {
        let value = &absolute[index + 5..];
        let value = value.split('&').next().unwrap_or(value);
        percent_decode(value)
    } else {
        absolute
    };
    let url = reqwest::Url::parse(decoded.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    // Sponsored placements and internal engine pages are not search sources.
    if host.ends_with("duckduckgo.com")
        && (url.path().starts_with("/y.js") || url.path().starts_with("/l/"))
    {
        return None;
    }
    Some(url.to_string())
}

/// Parse the DuckDuckGo HTML result page into ordered hits. Each result block
/// (`div.result`) carries the link and its snippet; a page without blocks
/// still yields its anchors (used by the loopback test endpoint).
pub(super) fn parse_ddg_html(html: &str) -> Vec<Value> {
    let Ok(dom) = tl::parse(html, tl::ParserOptions::default()) else {
        return Vec::new();
    };
    let parser = dom.parser();
    // Blocks are kept in document order; a new block simply starts a new entry.
    struct Block {
        anchor: Option<(String, String)>,
        snippet: Option<String>,
        sponsored: bool,
    }
    let mut blocks: Vec<Block> = Vec::new();
    let mut loose: Vec<(String, String)> = Vec::new();
    for node in dom.nodes() {
        let Some(tag) = node.as_tag() else { continue };
        let attributes = tag.attributes();
        let is_block = attributes.is_class_member("result");
        let is_anchor = attributes.is_class_member("result__a");
        let is_snippet = attributes.is_class_member("result__snippet");
        if !(is_block || is_anchor || is_snippet) {
            continue;
        }
        let text = decode_entities(&tag.inner_text(parser));
        if is_block {
            blocks.push(Block {
                anchor: None,
                snippet: None,
                sponsored: attributes.is_class_member("result--ad"),
            });
        }
        if is_anchor {
            let Some(href) = attributes.get("href").flatten() else { continue };
            let Some(url) = resolve_result_url(href.as_utf8_str().as_ref()) else { continue };
            let title = normalize_space(&text);
            if title.is_empty() {
                continue;
            }
            match blocks.last_mut() {
                Some(block) => {
                    if block.anchor.is_none() {
                        block.anchor = Some((title, url));
                    }
                }
                None => loose.push((title, url)),
            }
        }
        if is_snippet {
            let snippet = normalize_space(&text);
            if let Some(block) = blocks.last_mut() {
                if block.snippet.is_none() && !snippet.is_empty() {
                    block.snippet = Some(snippet);
                }
            }
        }
    }
    let mut hits: Vec<Value> = Vec::new();
    for block in blocks.into_iter().filter(|block| !block.sponsored) {
        let Some((title, url)) = block.anchor else { continue };
        hits.push(search_hit(&title, &url, block.snippet, None, "duckduckgo_html"));
    }
    for (title, url) in loose {
        hits.push(search_hit(&title, &url, None, None, "duckduckgo_html"));
    }
    let mut hits=dedupe_hits(hits);
    hits.truncate(SEARCH_RESULT_LIMIT);
    hits
}

/// Parse the DuckDuckGo "lite" result page. The host is separate from the
/// HTML endpoint, so a block on one does not hide the other; the markup pairs
/// each `result-link` anchor with the `result-snippet` cell below it.
pub(super) fn parse_ddg_lite(html: &str) -> Vec<Value> {
    let Ok(dom) = tl::parse(html, tl::ParserOptions::default()) else {
        return Vec::new();
    };
    let parser = dom.parser();
    let mut rows: Vec<(String, String, Option<String>)> = Vec::new();
    for node in dom.nodes() {
        let Some(tag) = node.as_tag() else { continue };
        let attributes = tag.attributes();
        let is_anchor = attributes.is_class_member("result-link");
        let is_snippet = attributes.is_class_member("result-snippet");
        if !(is_anchor || is_snippet) {
            continue;
        }
        let text = normalize_space(&decode_entities(&tag.inner_text(parser)));
        if is_anchor {
            let Some(href) = attributes.get("href").flatten() else { continue };
            let Some(url) = resolve_result_url(href.as_utf8_str().as_ref()) else { continue };
            if text.is_empty() {
                continue;
            }
            rows.push((text, url, None));
        } else if let Some(last) = rows.last_mut() {
            if last.2.is_none() && !text.is_empty() {
                last.2 = Some(text);
            }
        }
    }
    let mut hits: Vec<Value> = rows.into_iter()
        .map(|(title, url, snippet)| search_hit(&title, &url, snippet, None, "duckduckgo_lite"))
        .collect();
    hits = dedupe_hits(hits);
    hits.truncate(SEARCH_RESULT_LIMIT);
    hits
}

fn dedupe_hits(hits: Vec<Value>) -> Vec<Value> {
    let mut seen = std::collections::HashSet::new();
    hits.into_iter()
        .filter(|hit| {
            let key = hit["url"]
                .as_str()
                .unwrap_or_default()
                .trim_end_matches('/')
                .to_ascii_lowercase();
            seen.insert(key)
        })
        .collect()
}

fn rss_child_text(node: &roxmltree::Node<'_, '_>, name: &str) -> Option<String> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
        .and_then(|child| child.text())
        // RSS descriptions often carry HTML from the source page; a snippet is
        // plain text, so tags are removed and entities decoded here.
        .map(strip_html)
        .filter(|text| !text.is_empty())
}

/// Parse a Bing RSS feed. The feed itself is the structured, documented
/// endpoint (`format=rss`), so the response is read as XML: CDATA, entity
/// escapes and element order are the parser's job, not ours.
pub(super) fn parse_bing_rss(xml: &str) -> Vec<Value> {
    let Ok(document) = roxmltree::Document::parse(xml) else {
        return Vec::new();
    };
    let mut hits: Vec<Value> = Vec::new();
    for item in document.descendants().filter(|node| node.is_element() && node.tag_name().name() == "item") {
        let Some(title) = rss_child_text(&item, "title") else { continue };
        let Some(link) = rss_child_text(&item, "link") else { continue };
        let Some(url) = resolve_result_url(&link) else { continue };
        let snippet = rss_child_text(&item, "description");
        let published = rss_child_text(&item, "pubDate")
            .and_then(|raw| chrono::DateTime::parse_from_rfc2822(&raw).ok()
                .map(|at| at.to_rfc3339()));
        hits.push(search_hit(&title, &url, snippet, published, "bing_rss"));
    }
    hits.truncate(SEARCH_RESULT_LIMIT);
    dedupe_hits(hits)
}

/// The DuckDuckGo Instant Answer API is keyless and returns JSON. It answers
/// entity questions with one summary and a list of related topics; general
/// queries that it does not cover return nothing, which is reported as such.
pub(super) fn parse_ddg_instant(value: &Value) -> Vec<Value> {
    let mut hits: Vec<Value> = Vec::new();
    let abstract_text = value["AbstractText"].as_str().unwrap_or("").trim().to_string();
    let heading = value["Heading"].as_str().unwrap_or("").trim().to_string();
    if let Some(url) = value["AbstractURL"].as_str().and_then(resolve_result_url) {
        let title = if heading.is_empty() { url.clone() } else { heading };
        hits.push(search_hit(
            &title,
            &url,
            (!abstract_text.is_empty()).then(|| abstract_text.clone()),
            None,
            "duckduckgo_instant",
        ));
    }
    fn topic_hits(topics: &Value, hits: &mut Vec<Value>) {
        for topic in topics.as_array().into_iter().flatten() {
            if topic["Topics"].is_array() {
                topic_hits(&topic["Topics"], hits);
                continue;
            }
            let Some(url) = topic["FirstURL"].as_str().and_then(resolve_result_url) else { continue };
            let text = topic["Text"].as_str().unwrap_or("").trim();
            let title = text.split_whitespace().next().unwrap_or("").to_string();
            if title.is_empty() { continue; }
            hits.push(search_hit(&title, &url, Some(text.to_string()), None, "duckduckgo_instant"));
        }
    }
    topic_hits(&value["RelatedTopics"], &mut hits);
    hits.truncate(SEARCH_RESULT_LIMIT);
    dedupe_hits(hits)
}

async fn read_search_body(mut response: reqwest::Response) -> Result<String, String> {
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        let room = SEARCH_BODY_LIMIT.saturating_sub(bytes.len());
        bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if bytes.len() >= SEARCH_BODY_LIMIT { break; }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// A provider answer: its hits, or the concrete reason it produced none.

async fn duckduckgo_html_reply(client: &reqwest::Client, query: &str) -> ProviderReply {
    const PROVIDER: &str = "duckduckgo_html";
    let response = client
        .post("https://html.duckduckgo.com/html/")
        .form(&[("q", query)])
        .send()
        .await;
    let envelope = match response {
        Ok(response) => read_search_body(response).await,
        Err(error) => Err(error.to_string()),
    };
    let text = match envelope {
        Ok(text) => text,
        Err(error) => return ProviderReply::failed(PROVIDER, error),
    };
    let hits = parse_ddg_html(&text);
    if hits.is_empty() {
        let blocked = text.to_ascii_lowercase().contains("anomaly")
            || text.to_ascii_lowercase().contains("captcha");
        return ProviderReply::failed(
            PROVIDER,
            if blocked {
                "DuckDuckGo가 자동화 요청을 차단했습니다(캡차/이상 트래픽 응답).".to_string()
            } else {
                "응답에 결과 블록이 없습니다.".to_string()
            },
        );
    }
    ProviderReply { provider: PROVIDER, hits, error: None, elapsed_ms: 0 }
}

async fn duckduckgo_lite_reply(client: &reqwest::Client, query: &str) -> ProviderReply {
    const PROVIDER: &str = "duckduckgo_lite";
    let response = client
        .post("https://lite.duckduckgo.com/lite/")
        .form(&[("q", query)])
        .send()
        .await;
    let text = match response {
        Ok(response) => match read_search_body(response).await {
            Ok(text) => text,
            Err(error) => return ProviderReply::failed(PROVIDER, error),
        },
        Err(error) => return ProviderReply::failed(PROVIDER, error.to_string()),
    };
    let hits = parse_ddg_lite(&text);
    if hits.is_empty() {
        return ProviderReply::failed(PROVIDER, "응답에 결과 링크가 없습니다.".to_string());
    }
    ProviderReply { provider: PROVIDER, hits, error: None, elapsed_ms: 0 }
}

async fn bing_rss_reply(client: &reqwest::Client, query: &str) -> ProviderReply {
    const PROVIDER: &str = "bing_rss";
    let response = client
        .get("https://www.bing.com/search")
        .query(&[("format", "rss"), ("q", query)])
        .send()
        .await;
    let envelope = match response {
        Ok(response) => read_search_body(response).await,
        Err(error) => Err(error.to_string()),
    };
    let text = match envelope {
        Ok(text) => text,
        Err(error) => return ProviderReply::failed(PROVIDER, error),
    };
    let hits = parse_bing_rss(&text);
    if hits.is_empty() {
        return ProviderReply::failed(PROVIDER, "RSS 피드에 item 항목이 없습니다.".to_string());
    }
    ProviderReply { provider: PROVIDER, hits, error: None, elapsed_ms: 0 }
}

async fn duckduckgo_instant_reply(client: &reqwest::Client, query: &str) -> ProviderReply {
    const PROVIDER: &str = "duckduckgo_instant";
    let response = client
        .get("https://api.duckduckgo.com/")
        .query(&[
            ("q", query),
            ("format", "json"),
            ("no_html", "1"),
            ("skip_disambig", "1"),
        ])
        .send()
        .await;
    let text = match response {
        Ok(response) => match read_search_body(response).await {
            Ok(text) => text,
            Err(error) => return ProviderReply::failed(PROVIDER, error),
        },
        Err(error) => return ProviderReply::failed(PROVIDER, error.to_string()),
    };
    let Ok(value) = serde_json::from_str::<Value>(text.as_str()) else {
        return ProviderReply::failed(PROVIDER, "Instant Answer 응답이 JSON이 아닙니다.".to_string());
    };
    let hits = parse_ddg_instant(&value);
    if hits.is_empty() {
        return ProviderReply::failed(
            PROVIDER,
            "이 검색어에 대한 즉답/관련 주제가 없습니다.".to_string(),
        );
    }
    ProviderReply { provider: PROVIDER, hits, error: None, elapsed_ms: 0 }
}


// Keyed best-in-class providers (loop20): used only when the user has
// connected a key; the free providers below remain the no-account default.
// Benchmarks (Nov 2026, cloro open benchmark): Perplexity Search median
// 0.34s, Exa 0.74s (fast/instant modes lower), Brave 1.21s with the
// tightest p99 tail. Keys come from the environment the operator set;
// they are never logged or returned.
fn search_key(names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| std::env::var(name).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Keys the user connected through the connect button, unsealed from the
/// vault by the caller at call time. The model only ever passes the
/// query; key values never enter its context, logs, or tool results.
/// Environment keys remain an operator fallback.
#[derive(Default)]
pub(super) struct SearchKeys {
    pub perplexity: Option<String>,
    pub exa: Option<String>,
    pub brave: Option<String>,
}

impl SearchKeys {
    fn pick(connected: &Option<String>, env_names: &[&str]) -> Option<String> {
        connected.clone()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .or_else(|| search_key(env_names))
    }
}

fn parse_keyed_results(value: &Value, provider: &'static str) -> Vec<Value> {
    let rows = match provider {
        "brave" => value.pointer("/web/results").and_then(Value::as_array),
        _ => value.get("results").and_then(Value::as_array),
    };
    let Some(rows) = rows else { return Vec::new() };
    rows.iter().filter_map(|row| {
        let url = row["url"].as_str()?;
        let title = row["title"].as_str().unwrap_or(url);
        let snippet = row["snippet"].as_str()
            .or_else(|| row["description"].as_str())
            .or_else(|| row["text"].as_str())
            .or_else(|| row["highlights"].as_array()
                .and_then(|items| items.first()).and_then(Value::as_str))
            .map(str::to_string);
        let published = row["publishedDate"].as_str()
            .or_else(|| row["date"].as_str())
            .or_else(|| row["last_updated"].as_str())
            .or_else(|| row["age"].as_str())
            .map(str::to_string);
        Some(search_hit(title, url, snippet, published, provider))
    }).take(SEARCH_RESULT_LIMIT).collect()
}

async fn keyed_json_reply(
    provider: &'static str,
    request: reqwest::RequestBuilder,
) -> ProviderReply {
    let text = match request.send().await {
        Ok(response) => match read_search_body(response).await {
            Ok(text) => text,
            Err(error) => return ProviderReply::failed(provider, error),
        },
        Err(error) => return ProviderReply::failed(provider, error.to_string()),
    };
    let Ok(value) = serde_json::from_str::<Value>(text.as_str()) else {
        return ProviderReply::failed(provider, "응답이 JSON이 아닙니다.".to_string());
    };
    let hits = parse_keyed_results(&value, provider);
    if hits.is_empty() {
        return ProviderReply::failed(provider, "응답에 결과가 없습니다.".to_string());
    }
    ProviderReply { provider, hits, error: None, elapsed_ms: 0 }
}

async fn exa_reply(client: &reqwest::Client, query: &str, key: String) -> ProviderReply {
    keyed_json_reply("exa", client.post("https://api.exa.ai/search")
        .header("x-api-key", key)
        .json(&json!({"query": query, "type": "fast",
            "numResults": SEARCH_RESULT_LIMIT,
            "contents": {"highlights": true}}))).await
}

async fn brave_reply(client: &reqwest::Client, query: &str, key: String) -> ProviderReply {
    keyed_json_reply("brave", client
        .get("https://api.search.brave.com/res/v1/web/search")
        .header("X-Subscription-Token", key)
        .query(&[("q", query), ("count", "10")])).await
}

async fn perplexity_reply(client: &reqwest::Client, query: &str, key: String) -> ProviderReply {
    keyed_json_reply("perplexity", client.post("https://api.perplexity.ai/search")
        .bearer_auth(key)
        .json(&json!({"query": query, "max_results": SEARCH_RESULT_LIMIT}))).await
}

fn search_payload(query: &str, used: &[ProviderReply]) -> Value {
    // First provider wins the order; a later reply for the same page fills in
    // what the first one lacked (a snippet or a publication date).
    let mut merged: Vec<Value> = Vec::new();
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for reply in used {
        for hit in &reply.hits {
            let key = hit["url"].as_str().unwrap_or_default()
                .trim_end_matches('/').to_ascii_lowercase();
            match seen.get(&key).copied() {
                Some(at) => {
                    for field in ["snippet", "publishedAt"] {
                        if merged[at][field].is_null() && !hit[field].is_null() {
                            merged[at][field] = hit[field].clone();
                        }
                    }
                }
                None => {
                    seen.insert(key, merged.len());
                    merged.push(hit.clone());
                }
            }
        }
    }
    json!({
        "query": query,
        "source": "public_web_search",
        "provider": payload_providers(&Value::Array(merged.clone())),
        "results": merged,
        "count": merged.len(),
        "attempts": used.iter().map(ProviderReply::report).collect::<Vec<_>>(),
    })
}

/// Search the public web without an API key or account. Live providers run
/// together: DuckDuckGo HTML (broad coverage, with snippets) and the Bing RSS
/// feed (structured items with publication dates). A failed provider is never
/// reported as an empty success: when nothing is confirmed the tool returns an
/// error that names each provider and its reason.


pub(super) async fn web_search(query: &str, keys: &SearchKeys) -> Result<Value, String> {
    if query.trim().is_empty() || query.chars().count() > 512 {
        return Err("검색어는 1~512자로 입력하십시오.".into());
    }
    let started = std::time::Instant::now();
    let cache_key = search_cache_key(query, keys);
    if web_search_test_endpoint().is_none() {
        if let Ok(cache) = search_cache().lock() {
            if let Some((at, payload)) = cache.get(&cache_key) {
                if at.elapsed() < SEARCH_CACHE_TTL {
                    let mut payload = payload.clone();
                    payload["cached"] = json!(true);
                    payload["elapsedMs"] = json!(started.elapsed().as_millis() as u64);
                    return Ok(payload);
                }
            }
        }
    }
    let client = search_client()?;
    // Tests must not reach public providers: one loopback request, one parser.
    if let Some(endpoint) = web_search_test_endpoint() {
        let reply = match client.post(&endpoint).form(&[("q", query)]).send().await {
            Ok(response) => read_search_body(response).await,
            Err(error) => Err(error.to_string()),
        };
        let text = reply.map_err(|error| format!("검색 공급자 응답 오류: {error}"))?;
        let hits = parse_ddg_html(&text);
        if hits.is_empty() {
            return Err("검색 공급자가 확인 가능한 결과를 반환하지 않았습니다.".into());
        }
        let used = vec![ProviderReply { provider: "test_endpoint", hits, error: None, elapsed_ms: 0 }];
        return Ok(search_payload(query, &used));
    }
    // Race every provider instead of waiting for the slowest: keyed
    // best-in-class tools (when connected) plus the free defaults run
    // together, and once a good answer lands we only wait a short grace
    // window for enrichments (snippets/dates) before returning. Search is
    // a reflex, not a ceremony the user watches.
    use futures_util::stream::{FuturesUnordered, StreamExt};
    let query_owned = query.to_string();
    let mut pending: FuturesUnordered<std::pin::Pin<Box<dyn std::future::Future<Output = ProviderReply> + Send>>> =
        FuturesUnordered::new();
    if let Some(key) = SearchKeys::pick(&keys.perplexity, &["PERPLEXITY_API_KEY"]) {
        let (client, query) = (client.clone(), query_owned.clone());
        pending.push(Box::pin(async move { let t = std::time::Instant::now(); let mut reply = perplexity_reply(&client, &query, key).await; reply.elapsed_ms = t.elapsed().as_millis() as u64; reply }));
    }
    if let Some(key) = SearchKeys::pick(&keys.exa, &["EXA_API_KEY"]) {
        let (client, query) = (client.clone(), query_owned.clone());
        pending.push(Box::pin(async move { let t = std::time::Instant::now(); let mut reply = exa_reply(&client, &query, key).await; reply.elapsed_ms = t.elapsed().as_millis() as u64; reply }));
    }
    if let Some(key) = SearchKeys::pick(&keys.brave, &["BRAVE_API_KEY", "BRAVE_SEARCH_API_KEY"]) {
        let (client, query) = (client.clone(), query_owned.clone());
        pending.push(Box::pin(async move { let t = std::time::Instant::now(); let mut reply = brave_reply(&client, &query, key).await; reply.elapsed_ms = t.elapsed().as_millis() as u64; reply }));
    }
    {
        let (c, q) = (client.clone(), query_owned.clone());
        pending.push(Box::pin(async move { let t = std::time::Instant::now(); let mut reply = duckduckgo_html_reply(&c, &q).await; reply.elapsed_ms = t.elapsed().as_millis() as u64; reply }));
        let (c, q) = (client.clone(), query_owned.clone());
        pending.push(Box::pin(async move { let t = std::time::Instant::now(); let mut reply = duckduckgo_lite_reply(&c, &q).await; reply.elapsed_ms = t.elapsed().as_millis() as u64; reply }));
        let (c, q) = (client.clone(), query_owned.clone());
        pending.push(Box::pin(async move { let t = std::time::Instant::now(); let mut reply = bing_rss_reply(&c, &q).await; reply.elapsed_ms = t.elapsed().as_millis() as u64; reply }));
    }
    let mut used: Vec<ProviderReply> = Vec::new();
    let mut grace_deadline: Option<tokio::time::Instant> = None;
    loop {
        if pending.is_empty() { break; }
        let next = match grace_deadline {
            Some(deadline) => tokio::time::timeout_at(deadline, pending.next()).await
                .unwrap_or(None),
            None => pending.next().await,
        };
        let Some(mut reply) = next else { break };
        reply.hits.retain(|hit| hit["url"].as_str().is_some());
        let grace = grace_for(reply.hits.len());
        used.push(reply);
        if grace_deadline.is_none() {
            if let Some(grace) = grace {
                grace_deadline = Some(tokio::time::Instant::now() + grace);
            }
        }
    }
    if used.iter().all(|reply| reply.hits.is_empty()) {
        let instant = duckduckgo_instant_reply(&client, query).await;
        if instant.hits.is_empty() {
            let reasons = used.iter().chain(std::iter::once(&instant))
                .map(|reply| format!(
                    "{}: {}",
                    reply.provider,
                    reply.error.as_deref().unwrap_or("결과 없음"),
                ))
                .collect::<Vec<_>>()
                .join(" / ");
            return Err(format!("공개 웹 검색 결과를 확보하지 못했습니다. {reasons}"));
        }
        return Ok(search_payload(query, &[instant]));
    }
    // Keyed/DuckDuckGo answers stay first; Bing RSS only enriches duplicates
    // (its feed can answer a Korean query with unrelated pages), so its own
    // hits are dropped whenever another provider found something.
    let non_bing_found = used.iter()
        .any(|reply| reply.provider != "bing_rss" && !reply.hits.is_empty());
    let mut payload = search_payload(query, &used);
    if non_bing_found {
        if let Some(results) = payload["results"].as_array_mut() {
            results.retain(|hit| hit["provider"] != "bing_rss");
        }
        let count = payload["results"].as_array().map(Vec::len).unwrap_or(0);
        payload["provider"] = json!(payload_providers(&payload["results"]));
        payload["count"] = json!(count);
    }
    payload["cached"] = json!(false);
    payload["elapsedMs"] = json!(started.elapsed().as_millis() as u64);
    if let Ok(mut cache) = search_cache().lock() {
        cache.retain(|_, (at, _)| at.elapsed() < SEARCH_CACHE_TTL);
        cache.insert(cache_key, (std::time::Instant::now(), payload.clone()));
    }
    Ok(payload)
}

fn payload_providers(results: &Value) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for hit in results.as_array().into_iter().flatten() {
        if let Some(provider) = hit["provider"].as_str() {
            if !seen.contains(&provider) {
                seen.push(provider);
            }
        }
    }
    seen.join("+")
}

#[cfg(test)]
mod web_search_tests {
    use super::*;


    #[test]
    fn duckduckgo_html_yields_title_url_and_snippet_per_result() {
        let html = r#"<html><body>
            <div class="result results_links">
              <h2><a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.apple.com%2Fkr%2Fairpods-pro%2F&rut=x">AirPods Pro 3 - Apple (KR)</a></h2>
              <a class="result__snippet" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.apple.com%2Fkr%2Fairpods-pro%2F">에어팟 프로 3의 가격과 기능을 확인하세요.</a>
            </div>
            <div class="result results_links result--ad">
              <a class="result__a" href="https://example.com/ad">Sponsored place</a>
            </div>
            <div class="result results_links">
              <a class="result__a" href="https://example.org/source-two">Second official source</a>
              <a class="result__snippet">&#54620;&#44397;&#50612; &amp; entities</a>
            </div>
        </body></html>"#;
        let parsed = parse_ddg_html(html);
        assert_eq!(parsed.len(), 2, "sponsored placements are not sources: {parsed:?}");
        assert_eq!(parsed[0]["title"], "AirPods Pro 3 - Apple (KR)");
        assert_eq!(parsed[0]["url"], "https://www.apple.com/kr/airpods-pro/");
        assert_eq!(parsed[0]["snippet"], "에어팟 프로 3의 가격과 기능을 확인하세요.");
        assert_eq!(parsed[0]["publishedAt"], Value::Null);
        assert_eq!(parsed[0]["provider"], "duckduckgo_html");
        assert_eq!(parsed[1]["snippet"], "한국어 & entities");
        assert!(parse_ddg_html("<html>blocked</html>").is_empty());
    }

    #[test]
    fn duckduckgo_lite_pairs_each_link_with_the_snippet_below_it() {
        let html = r#"<html><body><table><tr><td>1.&nbsp;</td><td>
            <a rel="nofollow" href="https://alphasquare.co.kr/home/stock-summary?code=005930" class='result-link'>삼성전자 주가 - 실시간 차트</a>
            </td></tr>
            <tr><td>&nbsp;&nbsp;&nbsp;</td><td class='result-snippet'>
              실시간 삼성전자(005930) 주가를 확인해보세요.</td></tr>
            <tr><td>&nbsp;</td><td><span class='link-text'>alphasquare.co.kr</span></td></tr>
            <tr><td>2.&nbsp;</td><td>
            <a rel="nofollow" href="https://finance.naver.com/item/main.nhn?code=005930" class='result-link'>네이버 금융</a>
            </td></tr></table></body></html>"#;
        let parsed = parse_ddg_lite(html);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0]["url"], "https://alphasquare.co.kr/home/stock-summary?code=005930");
        assert_eq!(parsed[0]["snippet"], "실시간 삼성전자(005930) 주가를 확인해보세요.");
        assert_eq!(parsed[0]["provider"], "duckduckgo_lite");
        assert_eq!(parsed[1]["title"], "네이버 금융");
        assert_eq!(parsed[1]["snippet"], Value::Null, "a link without a snippet stays null");
        assert!(parse_ddg_lite("<html><body>no results</body></html>").is_empty());
    }

    #[test]
    fn bare_anchor_page_still_reports_a_real_source_url() {
        // The loopback test endpoint serves one anchor without result blocks.
        let html = r#"<html><a class="result__a" href="https://example.org/source-one">Official docs</a>
            <a class="result__a" href="https://example.org/source-one">Duplicate</a></html>"#;
        let parsed = parse_ddg_html(html);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0]["title"], "Official docs");
        assert_eq!(parsed[0]["url"], "https://example.org/source-one");
    }

    #[test]
    fn keyed_providers_parse_into_the_same_hit_shape() {
        let exa = parse_keyed_results(&json!({"results":[
            {"title":"Exa doc","url":"https://exa.example/doc",
             "highlights":["빠른 요약"],"publishedDate":"2026-12-01"}]}), "exa");
        assert_eq!(exa[0]["provider"], "exa");
        assert_eq!(exa[0]["snippet"], "빠른 요약");
        assert_eq!(exa[0]["publishedAt"], "2026-12-01");
        let brave = parse_keyed_results(&json!({"web":{"results":[
            {"title":"Brave doc","url":"https://brave.example/doc",
             "description":"설명"}]}}), "brave");
        assert_eq!(brave[0]["provider"], "brave");
        assert_eq!(brave[0]["snippet"], "설명");
        let pplx = parse_keyed_results(&json!({"results":[
            {"title":"Pplx doc","url":"https://pplx.example/doc",
             "snippet":"조각","date":"2026-12-10"}]}), "perplexity");
        assert_eq!(pplx[0]["provider"], "perplexity");
        assert_eq!(pplx[0]["publishedAt"], "2026-12-10");
        assert!(parse_keyed_results(&json!({}), "exa").is_empty());
    }

    #[test]
    fn bing_rss_reads_items_dates_and_cdata_without_string_splitting() {
        let rss = r#"<?xml version="1.0" encoding="utf-8"?>
        <rss version="2.0"><channel><title>Bing</title>
          <item><title>Another official source</title><link>https://example.net/docs</link>
            <description><![CDATA[<b>설명</b> &amp; 요약]]></description>
            <pubDate>Sat, 12 Dec 2026 15:18:00 GMT</pubDate></item>
          <item><title>No link here</title><description>ignored</description></item>
        </channel></rss>"#;
        let parsed = parse_bing_rss(rss);
        assert_eq!(parsed.len(), 1, "an item without a link is not a source");
        assert_eq!(parsed[0]["url"], "https://example.net/docs");
        assert_eq!(parsed[0]["snippet"], "설명 & 요약");
        assert_eq!(parsed[0]["publishedAt"], "2026-12-12T15:18:00+00:00");
        assert_eq!(parsed[0]["provider"], "bing_rss");
        assert!(parse_bing_rss("<rss></rss>").is_empty());
    }

    #[test]
    fn instant_answer_json_becomes_structured_hits() {
        let value = json!({
            "Heading":"Rust (programming language)",
            "AbstractText":"Rust is a general-purpose programming language.",
            "AbstractURL":"https://en.wikipedia.org/wiki/Rust_(programming_language)",
            "RelatedTopics":[
                {"Text":"Rust Foundation - stewardship","FirstURL":"https://foundation.rust-lang.org/"},
                {"Name":"See also","Topics":[
                    {"Text":"Cargo - package manager","FirstURL":"https://doc.rust-lang.org/cargo/"}
                ]}
            ]
        });
        let parsed = parse_ddg_instant(&value);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0]["title"], "Rust (programming language)");
        assert!(parsed[0]["snippet"].as_str().unwrap().contains("general-purpose"));
        assert_eq!(parsed[1]["url"], "https://foundation.rust-lang.org/");
        assert_eq!(parsed[2]["provider"], "duckduckgo_instant");
    }

    #[test]
    fn a_later_provider_fills_a_missing_snippet_or_date_for_the_same_page() {
        let duck = ProviderReply {
            provider: "duckduckgo_html",
            hits: vec![search_hit("Same page", "https://same.example/doc", None, None, "duckduckgo_html")],
            error: None,
            elapsed_ms: 0,
        };
        let bing = ProviderReply {
            provider: "bing_rss",
            hits: vec![search_hit("Same page", "https://same.example/doc/", Some("요약".into()),
                Some("2026-12-12T15:18:00+00:00".into()), "bing_rss")],
            error: None,
            elapsed_ms: 0,
        };
        let payload = search_payload("q", &[duck, bing]);
        assert_eq!(payload["count"], 1, "one page is one source");
        assert_eq!(payload["results"][0]["snippet"], "요약");
        assert_eq!(payload["results"][0]["publishedAt"], "2026-12-12T15:18:00+00:00");
        assert_eq!(payload["results"][0]["provider"], "duckduckgo_html");
    }

    #[test]
    fn merged_payload_keeps_every_provider_attempt_and_reason() {
        let duck = ProviderReply {
            provider: "duckduckgo_html",
            hits: vec![search_hit("A", "https://a.example/", Some("s".into()), None, "duckduckgo_html")],
            error: None,
            elapsed_ms: 0,
        };
        let bing = ProviderReply::failed("bing_rss", "HTTP 503".into());
        let payload = search_payload("q", &[duck, bing]);
        assert_eq!(payload["count"], 1);
        assert_eq!(payload["provider"], "duckduckgo_html");
        assert_eq!(payload["attempts"][1]["ok"], false);
        assert_eq!(payload["attempts"][1]["error"], "HTTP 503");
    }
}
