use crate::models::{
    AppSettings, DownloadCategory, ProbeUrlRequest, ProbeUrlResult, ProxyMode, ProxyProtocol,
};
use anyhow::{bail, Context, Result};
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, CONTROLS};
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT, ACCEPT_ENCODING, ACCEPT_RANGES,
    CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, COOKIE, ETAG, LAST_MODIFIED,
    LOCATION, RANGE, REFERER, USER_AGENT,
};
use reqwest::{Method, StatusCode};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;
use url::Url;

pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const NON_ASCII_SET: &AsciiSet = &CONTROLS.add(b' ');

/// RFC 3986 userinfo percent-encoding set for proxy credentials (`@`, `:`, `/`, `?`, `#`, `%`, `[`, `]`, space, quotes, controls).
const PROXY_USERINFO_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'/')
    .add(b':')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'@')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

/// Builds a default HTTP client tuned for byte-accurate multi-segment downloading.
pub fn build_http_client() -> Result<reqwest::Client> {
    build_http_client_from_settings(&AppSettings::default(), false)
}

/// Builds a configurable HTTP client supporting HTTP/HTTPS/SOCKS5 proxy, custom timeouts,
/// custom CA certificates, adaptive HTTP/2 flow-control windows (4 MiB stream / 16 MiB conn),
/// and `Policy::none()` so `send_with_safe_redirects` strips ALL sensitive credentials & cookies
/// across cross-origin redirect hops (fixes H-04).
pub fn build_http_client_from_settings(
    settings: &AppSettings,
    allow_insecure_override: bool,
) -> Result<reqwest::Client> {
    build_http_client_with_mode(settings, allow_insecure_override, false)
}

/// Builds an HTTP/1.1-only multi-socket client so parallel byte-range workers genuinely open
/// independent TCP sockets per segment (IDM-style) instead of multiplexing all 16–32 streams
/// onto a single HTTP/2 TCP connection subject to head-of-line blocking.
pub fn build_multi_socket_http_client_from_settings(
    settings: &AppSettings,
    allow_insecure_override: bool,
) -> Result<reqwest::Client> {
    build_http_client_with_mode(settings, allow_insecure_override, true)
}

fn build_http_client_with_mode(
    settings: &AppSettings,
    allow_insecure_override: bool,
    http1_only: bool,
) -> Result<reqwest::Client> {
    let connect_secs = settings.connect_timeout_secs.clamp(5, 120);
    let read_secs = settings.read_timeout_secs.clamp(10, 300);

    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(connect_secs))
        .read_timeout(Duration::from_secs(read_secs))
        .tcp_keepalive(Duration::from_secs(30))
        .pool_max_idle_per_host(64)
        .tcp_nodelay(true)
        .no_gzip()
        .no_brotli()
        .no_deflate();

    if http1_only {
        builder = builder.http1_only();
    } else {
        // Prevent hyper's tiny default 65 KiB HTTP/2 flow-control window from choking Gigabit+ links
        builder = builder
            .http2_adaptive_window(true)
            .http2_initial_stream_window_size(4 * 1024 * 1024)
            .http2_initial_connection_window_size(16 * 1024 * 1024)
            .http2_keep_alive_interval(Some(Duration::from_secs(20)))
            .http2_keep_alive_while_idle(true);
    }

    if allow_insecure_override || settings.allow_insecure_tls {
        builder = builder.danger_accept_invalid_certs(true);
    }

    if let Some(ca_path) = settings
        .custom_ca_cert_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pem = std::fs::read(ca_path)
            .with_context(|| format!("Không thể đọc tệp chứng chỉ CA tùy chỉnh: {ca_path}"))?;
        let cert = reqwest::Certificate::from_pem(&pem)
            .with_context(|| format!("Chứng chỉ PEM CA không hợp lệ: {ca_path}"))?;
        builder = builder.add_root_certificate(cert);
    }

    match settings.proxy.mode {
        ProxyMode::None => {
            builder = builder.no_proxy();
        }
        ProxyMode::System => {
            // reqwest reads HTTP_PROXY / HTTPS_PROXY / ALL_PROXY / NO_PROXY automatically
        }
        ProxyMode::Manual => {
            let host = settings.proxy.host.trim();
            if !host.is_empty() && settings.proxy.port > 0 {
                let scheme = match settings.proxy.protocol {
                    ProxyProtocol::Http => "http",
                    ProxyProtocol::Https => "https",
                    ProxyProtocol::Socks5 => "socks5h",
                };
                let proxy_url = format!("{scheme}://{host}:{}", settings.proxy.port);
                let mut proxy = reqwest::Proxy::all(&proxy_url)
                    .with_context(|| format!("Invalid proxy configuration: {proxy_url}"))?;
                if let Some(user) = settings
                    .proxy
                    .username
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let pass = settings.proxy.password.as_deref().unwrap_or("");
                    proxy = proxy.basic_auth(user, pass);
                }
                if !settings.proxy.bypass.is_empty() {
                    let bypass_str = settings.proxy.bypass.join(",");
                    if let Some(np) = reqwest::NoProxy::from_string(&bypass_str) {
                        proxy = proxy.no_proxy(Some(np));
                    }
                }
                builder = builder.proxy(proxy);
            }
        }
    }

    builder
        .build()
        .context("Failed to initialize reqwest HTTP client")
}

/// Formats the configured manual proxy URL for external CLI tools (`yt-dlp --proxy`).
pub fn format_cli_proxy_url(settings: &AppSettings) -> Option<String> {
    if settings.proxy.mode != ProxyMode::Manual {
        return None;
    }
    let host = settings.proxy.host.trim();
    if host.is_empty() || settings.proxy.port == 0 {
        return None;
    }
    let scheme = match settings.proxy.protocol {
        ProxyProtocol::Http => "http",
        ProxyProtocol::Https => "https",
        ProxyProtocol::Socks5 => "socks5h",
    };
    if let Some(user) = settings
        .proxy
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pass = settings.proxy.password.as_deref().unwrap_or("");
        let enc_u = utf8_percent_encode(user, PROXY_USERINFO_ENCODE_SET);
        let enc_p = utf8_percent_encode(pass, PROXY_USERINFO_ENCODE_SET);
        Some(format!("{scheme}://{enc_u}:{enc_p}@{host}:{}", settings.proxy.port))
    } else {
        Some(format!("{scheme}://{host}:{}", settings.proxy.port))
    }
}

/// Sends an HTTP request while manually following up to `max_redirects` redirects.
/// On ANY cross-origin hop, strips ALL sensitive headers (`Cookie`, `Authorization`, `X-Api-Key`, etc.).
/// On HTTPS -> HTTP downgrade, also strips `Referer`.
pub async fn send_with_safe_redirects(
    client: &reqwest::Client,
    method: Method,
    start_url: Url,
    initial_headers: HeaderMap,
    max_redirects: usize,
) -> Result<(reqwest::Response, Url)> {
    let mut cur_url = start_url;
    let mut cur_method = method;
    let mut cur_headers = initial_headers;

    for hop in 0..=max_redirects {
        let resp = client
            .request(cur_method.clone(), cur_url.clone())
            .headers(cur_headers.clone())
            .send()
            .await
            .with_context(|| format!("HTTP request failed for {cur_url}"))?;

        let status = resp.status();
        if status.is_redirection() {
            if hop >= max_redirects {
                bail!("Too many redirects ({max_redirects}) for {cur_url}");
            }
            let Some(loc_hv) = resp.headers().get(LOCATION) else {
                return Ok((resp, cur_url));
            };
            let loc_str = String::from_utf8_lossy(loc_hv.as_bytes()).trim().to_string();
            let next_url = cur_url
                .join(&loc_str)
                .with_context(|| format!("Invalid redirect Location '{loc_str}'"))?;
            if !matches!(next_url.scheme(), "http" | "https") {
                bail!("Blocked redirect to non-HTTP(S) scheme '{}'", next_url.scheme());
            }

            let same_origin = is_same_origin(cur_url.as_str(), next_url.as_str());
            if !same_origin {
                // Strip ALL sensitive credential headers when crossing origins (fixes H-04)
                let to_remove: Vec<HeaderName> = cur_headers
                    .keys()
                    .filter(|name| is_auth_sensitive_header(name.as_str()))
                    .cloned()
                    .collect();
                for name in to_remove {
                    cur_headers.remove(name);
                }
            }
            // Never leak HTTPS Referer to plaintext HTTP targets
            if cur_url.scheme() == "https" && next_url.scheme() == "http" {
                cur_headers.remove(REFERER);
            }
            if status == StatusCode::SEE_OTHER && cur_method != Method::HEAD {
                cur_method = Method::GET;
            }
            drop(resp);
            cur_url = next_url;
            continue;
        }

        return Ok((resp, cur_url));
    }

    bail!("Exceeded maximum redirects")
}

/// Checks whether two HTTP(S) URLs share the exact same `(scheme, host, effective_port)` origin.
pub fn is_same_origin(url_a: &str, url_b: &str) -> bool {
    let (Ok(a), Ok(b)) = (Url::parse(url_a.trim()), Url::parse(url_b.trim())) else {
        return false;
    };
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str()
            .zip(b.host_str())
            .map(|(ha, hb)| ha.eq_ignore_ascii_case(hb))
            .unwrap_or(false)
        && a.port_or_known_default() == b.port_or_known_default()
}

/// Returns true if `header_name` carries credentials that must NEVER be forwarded cross-origin.
pub fn is_auth_sensitive_header(header_name: &str) -> bool {
    let lower = header_name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cookie"
            | "authorization"
            | "proxy-authorization"
            | "x-auth"
            | "x-auth-token"
            | "x-api-key"
            | "x-access-token"
            | "x-csrf-token"
            | "x-xsrf-token"
    )
}

/// Builds a deduplicated `HeaderMap` (using `.insert`, never appending duplicate headers)
/// and prevents `custom_headers` from overriding `Accept-Encoding` or `Range`.
/// When `allow_credentials == false` (cross-origin redirect target), strips `Cookie` and auth headers.
pub fn build_request_headers(
    user_agent: Option<&str>,
    referer: Option<&str>,
    cookies: Option<&str>,
    custom_headers: Option<&HashMap<String, String>>,
    allow_credentials: bool,
) -> HeaderMap {
    let mut map = HeaderMap::new();

    // Apply custom headers first so engine-critical headers take strict precedence
    if let Some(extra) = custom_headers {
        for (k, v) in extra {
            let trimmed_k = k.trim();
            if trimmed_k.eq_ignore_ascii_case("accept-encoding")
                || trimmed_k.eq_ignore_ascii_case("range")
            {
                continue;
            }
            if !allow_credentials && is_auth_sensitive_header(trimmed_k) {
                continue;
            }
            if let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(trimmed_k.as_bytes()),
                HeaderValue::from_str(v.trim()),
            ) {
                map.insert(name, val);
            }
        }
    }

    let ua = user_agent
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_USER_AGENT);
    if let Ok(hv) = HeaderValue::from_str(ua) {
        map.insert(USER_AGENT, hv);
    }
    map.insert(ACCEPT, HeaderValue::from_static("*/*"));
    map.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));

    if let Some(r) = referer.map(str::trim).filter(|s| !s.is_empty()) {
        // Percent-encode non-ASCII bytes in Referer so HeaderValue::from_str never drops Unicode URLs
        let safe_ref = if r.is_ascii() {
            r.to_string()
        } else {
            utf8_percent_encode(r, NON_ASCII_SET).to_string()
        };
        if let Ok(hv) = HeaderValue::from_str(&safe_ref) {
            map.insert(REFERER, hv);
        }
    }
    if allow_credentials {
        if let Some(c) = cookies.map(str::trim).filter(|s| !s.is_empty()) {
            if let Ok(hv) = HeaderValue::from_str(c) {
                map.insert(COOKIE, hv);
            }
        }
    }

    map
}

#[derive(Debug, Clone, Default)]
struct RawProbeMeta {
    final_url: String,
    content_disposition: Option<String>,
    content_type: Option<String>,
    content_length: Option<u64>,
    etag: Option<String>,
    last_modified: Option<String>,
}

impl RawProbeMeta {
    fn from_response(final_url: String, headers: &HeaderMap) -> Self {
        Self {
            final_url,
            // Allow raw UTF-8 Content-Disposition bytes >= 0x80 (common on non-RFC5987 servers)
            content_disposition: header_lossy_utf8(headers, CONTENT_DISPOSITION),
            content_type: header_str(headers, CONTENT_TYPE),
            content_length: parse_content_length(headers),
            etag: header_str(headers, ETAG),
            last_modified: header_str(headers, LAST_MODIFIED),
        }
    }

    fn merge_fallback(&mut self, fallback: &RawProbeMeta) {
        if self.content_disposition.is_none() {
            self.content_disposition = fallback.content_disposition.clone();
        }
        if self.content_type.is_none() {
            self.content_type = fallback.content_type.clone();
        }
        if self.etag.is_none() {
            self.etag = fallback.etag.clone();
        }
        if self.last_modified.is_none() {
            self.last_modified = fallback.last_modified.clone();
        }
    }
}

/// Probes a target URL with `HEAD`, falling back automatically to `GET` with `Range: bytes=0-0`
/// (and plain `GET` if `Range` is rejected) to accurately determine file size, resumability,
/// filename, category, default save directory, and available disk space.
pub async fn probe_url_with_client(
    client: &reqwest::Client,
    req: &ProbeUrlRequest,
    settings: &AppSettings,
) -> Result<ProbeUrlResult> {
    probe_url_with_headers(client, req, None, settings).await
}

/// Same as [`probe_url_with_client`] with support for custom per-task HTTP headers.
pub async fn probe_url_with_headers(
    client: &reqwest::Client,
    req: &ProbeUrlRequest,
    custom_headers: Option<&HashMap<String, String>>,
    settings: &AppSettings,
) -> Result<ProbeUrlResult> {
    let trimmed_url = req.url.trim();
    if trimmed_url.is_empty() {
        bail!("URL must not be empty");
    }

    let parsed_url =
        Url::parse(trimmed_url).with_context(|| format!("Invalid URL: {trimmed_url}"))?;
    match parsed_url.scheme() {
        "http" | "https" => {}
        other => bail!("Unsupported URL scheme '{other}'; only http and https are supported"),
    }

    let common_headers = build_request_headers(
        req.user_agent.as_deref(),
        req.referer.as_deref(),
        req.cookies.as_deref(),
        custom_headers,
        true,
    );

    // Step 1: Attempt lightweight HEAD probe
    // CRITICAL FIX (C-04): NEVER short-circuit HEAD on 403/404/405/400/501 because S3/R2/GCS/Azure
    // pre-signed GET URLs return 403 SignatureDoesNotMatch for HEAD while succeeding on GET Range!
    let mut head_meta: Option<RawProbeMeta> = None;
    if let Ok((resp, final_u)) = send_with_safe_redirects(
        client,
        Method::HEAD,
        parsed_url.clone(),
        common_headers.clone(),
        10,
    )
    .await
    {
        let status = resp.status();
        if status.is_success() {
            let final_url = final_u.to_string();
            let headers = resp.headers();
            let meta = RawProbeMeta::from_response(final_url, headers);
            let accept_ranges =
                header_str(headers, ACCEPT_RANGES).map(|v| v.to_ascii_lowercase());

            let explicit_bytes = accept_ranges
                .as_deref()
                .map(|v| v.contains("bytes"))
                .unwrap_or(false);
            let explicit_none = accept_ranges
                .as_deref()
                .map(|v| v == "none")
                .unwrap_or(false);

            // Only trust HEAD Content-Length > 0 directly; if Content-Length == 0, confirm via GET Range
            if meta.content_length.is_some_and(|len| len > 0) && (explicit_bytes || explicit_none) {
                return Ok(finalize_probe_result(
                    trimmed_url,
                    meta.clone(),
                    meta.content_length,
                    explicit_bytes,
                    settings,
                ));
            }
            head_meta = Some(meta);
        }
    }

    // Step 2: Fallback / Range-capability probe via GET Range: bytes=0-0
    let mut range_headers = common_headers.clone();
    range_headers.insert(RANGE, HeaderValue::from_static("bytes=0-0"));
    let range_resp = send_with_safe_redirects(
        client,
        Method::GET,
        parsed_url.clone(),
        range_headers,
        10,
    )
    .await;

    match range_resp {
        Ok((resp, final_u)) => {
            let status = resp.status();
            let final_url = final_u.to_string();
            let headers = resp.headers().clone();
            // Drop body stream immediately so a 200 OK server does not transfer its payload during probe
            drop(resp);

            if status == StatusCode::PARTIAL_CONTENT {
                let mut meta = RawProbeMeta::from_response(final_url, &headers);
                if let Some(ref hm) = head_meta {
                    meta.merge_fallback(hm);
                }
                let total_bytes = parse_content_range_total(&headers)
                    .or_else(|| head_meta.as_ref().and_then(|m| m.content_length));
                // Only advertise resumable = true when total_bytes is known (bounded)
                let resumable = total_bytes.is_some();
                return Ok(finalize_probe_result(
                    trimmed_url,
                    meta,
                    total_bytes,
                    resumable,
                    settings,
                ));
            }

            if status.is_success() {
                // 200 OK in response to Range: bytes=0-0 means server does NOT support byte ranges
                let mut meta = RawProbeMeta::from_response(final_url, &headers);
                if let Some(ref hm) = head_meta {
                    meta.merge_fallback(hm);
                }
                let total_bytes = meta
                    .content_length
                    .or_else(|| head_meta.as_ref().and_then(|m| m.content_length));
                return Ok(finalize_probe_result(
                    trimmed_url,
                    meta,
                    total_bytes,
                    false,
                    settings,
                ));
            }

            if status == StatusCode::RANGE_NOT_SATISFIABLE {
                // An empty 0-byte resource returns 416 with Content-Range: bytes */0
                if parse_content_range_total(&headers) == Some(0) {
                    let mut meta = RawProbeMeta::from_response(final_url, &headers);
                    if let Some(ref hm) = head_meta {
                        meta.merge_fallback(hm);
                    }
                    return Ok(finalize_probe_result(
                        trimmed_url,
                        meta,
                        Some(0),
                        false,
                        settings,
                    ));
                }
            }

            // Short-circuit terminal errors on GET Range too
            if matches!(
                status,
                StatusCode::UNAUTHORIZED
                    | StatusCode::FORBIDDEN
                    | StatusCode::NOT_FOUND
                    | StatusCode::GONE
                    | StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS
            ) {
                bail!("HTTP probe failed with status {status} for {trimmed_url}");
            }

            // If HEAD succeeded earlier, use HEAD metadata as non-resumable fallback
            if let Some(hm) = head_meta {
                let total_bytes = hm.content_length;
                return Ok(finalize_probe_result(
                    trimmed_url,
                    hm,
                    total_bytes,
                    false,
                    settings,
                ));
            }

            // Step 3: Plain GET without Range header in case server rejected the Range header itself
            let (plain_resp, plain_final_u) = send_with_safe_redirects(
                client,
                Method::GET,
                parsed_url,
                common_headers,
                10,
            )
            .await
            .with_context(|| format!("Failed to probe URL {trimmed_url}"))?;
            let plain_status = plain_resp.status();
            if !plain_status.is_success() {
                bail!("HTTP probe failed with status {plain_status} for {trimmed_url}");
            }
            let plain_final_url = plain_final_u.to_string();
            let plain_headers = plain_resp.headers().clone();
            drop(plain_resp);

            let meta = RawProbeMeta::from_response(plain_final_url, &plain_headers);
            let total_bytes = meta.content_length;
            Ok(finalize_probe_result(
                trimmed_url,
                meta,
                total_bytes,
                false,
                settings,
            ))
        }
        Err(err) => {
            if let Some(hm) = head_meta {
                let total_bytes = hm.content_length;
                return Ok(finalize_probe_result(
                    trimmed_url,
                    hm,
                    total_bytes,
                    false,
                    settings,
                ));
            }
            Err(err).with_context(|| format!("Network error while probing {trimmed_url}"))
        }
    }
}

fn finalize_probe_result(
    original_url: &str,
    meta: RawProbeMeta,
    total_bytes: Option<u64>,
    resumable: bool,
    settings: &AppSettings,
) -> ProbeUrlResult {
    let suggested_file_name = determine_filename(
        meta.content_disposition.as_deref(),
        &meta.final_url,
        original_url,
        meta.content_type.as_deref(),
    );

    let (category, default_save_dir) =
        resolve_category_and_save_dir(&suggested_file_name, settings);
    let disk_free_bytes = query_disk_free_bytes(Path::new(&default_save_dir));

    ProbeUrlResult {
        url: original_url.to_string(),
        final_url: meta.final_url,
        suggested_file_name,
        content_type: meta.content_type,
        total_bytes,
        resumable,
        category,
        default_save_dir,
        disk_free_bytes,
        etag: meta.etag,
        last_modified: meta.last_modified,
    }
}

fn header_str(headers: &HeaderMap, name: HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn header_lossy_utf8(headers: &HeaderMap, name: HeaderName) -> Option<String> {
    headers
        .get(name)
        .map(|v| String::from_utf8_lossy(v.as_bytes()).trim().to_string())
        .filter(|s| !s.is_empty())
}

fn parse_content_length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
}

/// Parses `Content-Range: bytes <start>-<end>/<total|*>` into `(start, end, Option<total>)`.
pub fn parse_content_range(headers: &HeaderMap) -> Option<(u64, u64, Option<u64>)> {
    let raw = headers.get(CONTENT_RANGE)?.to_str().ok()?.trim();
    let (unit, rest) = raw.split_once(char::is_whitespace)?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range_part, total_part) = rest.trim().split_once('/')?;
    let (start_s, end_s) = range_part.trim().split_once('-')?;
    let start = start_s.trim().parse::<u64>().ok()?;
    let end = end_s.trim().parse::<u64>().ok()?;
    if start > end {
        return None;
    }
    let total_str = total_part.trim();
    let total = if total_str == "*" {
        None
    } else {
        Some(total_str.parse::<u64>().ok()?)
    };
    Some((start, end, total))
}

/// Parses total resource length from `Content-Range`, e.g. `bytes 0-0/10485760` or `bytes */0`.
pub fn parse_content_range_total(headers: &HeaderMap) -> Option<u64> {
    let raw = headers.get(CONTENT_RANGE)?.to_str().ok()?.trim();
    let (unit, rest) = raw.split_once(char::is_whitespace)?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (_, total_part) = rest.trim().rsplit_once('/')?;
    let total_part = total_part.trim();
    if total_part == "*" {
        None
    } else {
        total_part.parse::<u64>().ok()
    }
}

/// Extracts filename from RFC 5987 `Content-Disposition` (`filename*=` / `filename=`),
/// falling back to the final/original URL path segment, and sanitizes for Windows NTFS.
pub fn determine_filename(
    content_disposition: Option<&str>,
    final_url: &str,
    original_url: &str,
    content_type: Option<&str>,
) -> String {
    if let Some(cd) = content_disposition {
        if let Some(name) = parse_content_disposition_filename(cd) {
            let clean = sanitize_filename(&name);
            if !clean.is_empty() && clean != "download.bin" {
                return clean;
            }
        }
    }

    for candidate_url in [final_url, original_url] {
        if let Some(name) = filename_from_url(candidate_url) {
            let clean = sanitize_filename(&name);
            if !clean.is_empty() {
                return clean;
            }
        }
    }

    let ext = extension_from_content_type(content_type).unwrap_or("bin");
    format!("download.{ext}")
}

/// Parses `Content-Disposition` prioritizing RFC 5987 `filename*=` over legacy `filename=`.
pub fn parse_content_disposition_filename(header_val: &str) -> Option<String> {
    let mut rfc5987_name: Option<String> = None;
    let mut legacy_name: Option<String> = None;

    for part in split_header_params(header_val) {
        let part = part.trim();
        let Some((raw_key, raw_val)) = part.split_once('=') else {
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        let val = unquote_param(raw_val.trim());

        if key == "filename*" {
            // Format: charset'lang'percent-encoded  (e.g. UTF-8''my%20file.zip)
            let encoded = if let Some((_, rest)) = val.split_once('\'') {
                if let Some((_, after_lang)) = rest.split_once('\'') {
                    after_lang
                } else {
                    rest
                }
            } else {
                val.as_str()
            };
            let decoded = percent_decode_str(encoded)
                .decode_utf8_lossy()
                .trim()
                .to_string();
            if !decoded.is_empty() {
                rfc5987_name = Some(decoded);
            }
        } else if key == "filename" && legacy_name.is_none() {
            // RFC 6266: legacy `filename=` is NOT percent-encoded; preserve literal `%`
            let cleaned = val.trim().to_string();
            if !cleaned.is_empty() {
                legacy_name = Some(cleaned);
            }
        }
    }

    rfc5987_name.or(legacy_name)
}

fn split_header_params(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start = 0;

    for (idx, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => {
                parts.push(&s[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start <= s.len() {
        parts.push(&s[start..]);
    }
    parts
}

fn unquote_param(s: &str) -> String {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else {
                out.push(c);
            }
        }
        out
    } else {
        s.to_string()
    }
}

pub fn filename_from_url(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let segment = parsed
        .path_segments()?
        .rev()
        .find(|seg| !seg.trim().is_empty())?;
    let decoded = percent_decode_str(segment)
        .decode_utf8_lossy()
        .trim()
        .to_string();
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn extension_from_content_type(ct: Option<&str>) -> Option<&'static str> {
    let mime = ct?.split(';').next()?.trim().to_ascii_lowercase();
    match mime.as_str() {
        "application/pdf" => Some("pdf"),
        "application/zip" => Some("zip"),
        "application/x-7z-compressed" => Some("7z"),
        "application/x-rar-compressed" | "application/vnd.rar" => Some("rar"),
        "application/gzip" => Some("gz"),
        "application/json" => Some("json"),
        "text/html" => Some("html"),
        "text/plain" => Some("txt"),
        "video/mp4" => Some("mp4"),
        "video/webm" => Some("webm"),
        "video/x-matroska" => Some("mkv"),
        "audio/mpeg" => Some("mp3"),
        "audio/flac" => Some("flac"),
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        _ => None,
    }
}

/// Converts long absolute Windows paths into extended-length `\\?\` paths so Win32 file APIs
/// work reliably beyond the legacy 260-UTF16-unit `MAX_PATH` limit (P1-09).
pub fn to_windows_extended_path(path: &Path) -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if raw.starts_with(r"\\?\") || raw.starts_with(r"\\.\") {
            return path.to_path_buf();
        }
        if raw.encode_utf16().count() < 240 {
            return path.to_path_buf();
        }
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else if let Ok(cwd) = std::env::current_dir() {
            cwd.join(path)
        } else {
            return path.to_path_buf();
        };
        let normalized = abs.to_string_lossy().replace('/', "\\");
        if let Some(unc) = normalized.strip_prefix(r"\\") {
            return std::path::PathBuf::from(format!(r"\\?\UNC\{unc}"));
        }
        std::path::PathBuf::from(format!(r"\\?\{normalized}"))
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// Sanitizes a filename by stripping invalid Windows characters (`< > : " / \ | ? *` & control chars),
/// trailing dots/spaces, Windows reserved DOS device names (including `"CON .txt"`), and enforces safe length.
pub fn sanitize_filename(raw: &str) -> String {
    sanitize_filename_max_utf16(raw, 180)
}

/// Sanitizes a filename with a UTF-16 length budget safe for `save_dir + "\\" + name + ".xxxxxxxx.minpart"`
/// under Windows `MAX_PATH` (259 UTF-16 code units), without forcing an unsafe 48-char minimum floor (P1-09).
pub fn sanitize_filename_for_dir(raw: &str, save_dir: &Path) -> String {
    let dir_utf16 = save_dir.to_string_lossy().encode_utf16().count();
    // Reserve space for separator (1) + " (9999)" (7) + ".xxxxxxxx.minpart" (17) + margin (3) = 28
    let budget = 259usize.saturating_sub(dir_utf16.saturating_add(28)).clamp(12, 180);
    sanitize_filename_max_utf16(raw, budget)
}

fn take_utf16_units(s: &str, max_units: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
        let len = ch.len_utf16();
        if used + len > max_units {
            break;
        }
        out.push(ch);
        used += len;
    }
    out
}

fn sanitize_filename_max_utf16(raw: &str, max_utf16: usize) -> String {
    let trimmed = raw.trim();

    let mut cleaned: String = trimmed
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();

    // Windows disallows filenames ending with spaces or dots
    while cleaned.ends_with([' ', '.']) {
        cleaned.pop();
    }
    cleaned = cleaned.trim().to_string();

    if cleaned.is_empty() {
        return "download.bin".to_string();
    }

    // Prefix Windows reserved device names (CON, PRN, AUX, NUL, COM1..9, LPT1..9).
    // Windows ignores trailing spaces before the first dot, so trim_end() is mandatory!
    let stem_upper = cleaned
        .split('.')
        .next()
        .unwrap_or(&cleaned)
        .trim_end()
        .to_ascii_uppercase();
    let is_reserved = matches!(
        stem_upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_reserved {
        cleaned = format!("_{cleaned}");
    }

    // Cap length in UTF-16 code units while keeping file extension intact and re-stripping trailing spaces/dots
    if cleaned.encode_utf16().count() > max_utf16 {
        let mut truncated = None;
        if let Some((stem, ext)) = cleaned.rsplit_once('.') {
            let ext_units = ext.encode_utf16().count();
            if ext_units > 0 && ext_units <= 20 && ext_units + 2 < max_utf16 {
                let keep = max_utf16.saturating_sub(ext_units + 1);
                let mut short_stem = take_utf16_units(stem, keep);
                while short_stem.ends_with([' ', '.']) {
                    short_stem.pop();
                }
                if !short_stem.is_empty() {
                    truncated = Some(format!("{short_stem}.{ext}"));
                }
            }
        }
        cleaned = truncated.unwrap_or_else(|| take_utf16_units(&cleaned, max_utf16));
        while cleaned.ends_with([' ', '.']) {
            cleaned.pop();
        }
        if cleaned.is_empty() {
            return "download.bin".to_string();
        }
    }

    cleaned
}

/// Resolves `(DownloadCategory, save_dir)` for `file_name` using `settings.category_rules`
/// and fallback `DownloadCategory::from_filename`.
pub fn resolve_category_and_save_dir(
    file_name: &str,
    settings: &AppSettings,
) -> (DownloadCategory, String) {
    let ext_opt = file_name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());

    if let Some(ref ext) = ext_opt {
        for rule in &settings.category_rules {
            if rule
                .extensions
                .iter()
                .any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(ext))
            {
                let dir = if rule.save_dir.trim().is_empty() {
                    settings.default_save_dir.clone()
                } else {
                    rule.save_dir.clone()
                };
                return (rule.category, dir);
            }
        }
    }

    let category = DownloadCategory::from_filename(file_name);
    if let Some(rule) = settings
        .category_rules
        .iter()
        .find(|r| r.category == category)
    {
        if !rule.save_dir.trim().is_empty() {
            return (category, rule.save_dir.clone());
        }
    }

    if category == DownloadCategory::Other {
        (category, settings.default_save_dir.clone())
    } else {
        let dir = Path::new(&settings.default_save_dir)
            .join(category.subfolder_name())
            .to_string_lossy()
            .to_string();
        (category, dir)
    }
}

/// Queries available free bytes on the volume hosting `path` (`GetDiskFreeSpaceExW` on Windows).
pub fn query_disk_free_bytes(path: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lp_directory_name: *const u16,
                lp_free_bytes_available_to_caller: *mut u64,
                lp_total_number_of_bytes: *mut u64,
                lp_total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }

        // Walk up to the nearest existing ancestor directory (e.g. C:\) if subfolder isn't created yet
        let mut target = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir().ok()?.join(path)
        };

        while !target.exists() {
            if !target.pop() {
                break;
            }
        }
        if target.as_os_str().is_empty() {
            return None;
        }

        let mut target_str = target.to_string_lossy().to_string();
        // Win32 GetDiskFreeSpaceExW requires trailing backslash on UNC roots (e.g. \\server\share\)
        if target_str.starts_with(r"\\") && !target_str.ends_with('\\') {
            target_str.push('\\');
        }
        let wide: Vec<u16> = target_str
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut free_available: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;

        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_available,
                &mut total_bytes,
                &mut total_free,
            )
        };
        if ok != 0 {
            Some(free_available)
        } else {
            None
        }
    }

    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_content_disposition_rfc5987_and_sanitization() {
        let cd1 = "attachment; filename=\"fallback.zip\"; filename*=UTF-8''T%C3%A0i%20li%E1%BB%87u%202026.pdf";
        assert_eq!(
            parse_content_disposition_filename(cd1).as_deref(),
            Some("Tài liệu 2026.pdf")
        );

        // Legacy filename= must NOT percent-decode literal %
        let cd_pct = "attachment; filename=\"Sale 50%20off.pdf\"";
        assert_eq!(
            parse_content_disposition_filename(cd_pct).as_deref(),
            Some("Sale 50%20off.pdf")
        );

        let dirty = "Report: <Q1/Q2> \"Final\"?.xlsx...";
        assert_eq!(sanitize_filename(dirty), "Report_ _Q1_Q2_ _Final__.xlsx");

        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("CON .txt"), "_CON .txt");
        assert_eq!(sanitize_filename("NUL  .exe"), "_NUL  .exe");
    }

    #[test]
    fn test_content_range_and_same_origin() {
        let mut h = HeaderMap::new();
        h.insert(CONTENT_RANGE, HeaderValue::from_static("bytes 100-199/500"));
        assert_eq!(parse_content_range(&h), Some((100, 199, Some(500))));
        assert_eq!(parse_content_range_total(&h), Some(500));

        let mut bad = HeaderMap::new();
        bad.insert(CONTENT_RANGE, HeaderValue::from_static("items 0-5/10"));
        assert_eq!(parse_content_range(&bad), None);
        assert_eq!(parse_content_range_total(&bad), None);

        assert!(is_same_origin(
            "https://example.com/a",
            "https://example.com:443/b"
        ));
        assert!(!is_same_origin(
            "https://example.com/a",
            "https://s3.amazonaws.com/b"
        ));
        assert!(!is_same_origin(
            "https://example.com/a",
            "http://example.com/b"
        ));
    }

    #[test]
    fn test_proxy_url_encodes_rfc3986_userinfo_delimiters() {
        let mut settings = AppSettings::default();
        settings.proxy.mode = ProxyMode::Manual;
        settings.proxy.protocol = ProxyProtocol::Http;
        settings.proxy.host = "proxy.corp.local".to_string();
        settings.proxy.port = 8080;
        settings.proxy.username = Some("user@domain".to_string());
        settings.proxy.password = Some("p@ss:w#rd/100%?a".to_string());

        let formatted = format_cli_proxy_url(&settings).expect("proxy URL");
        let parsed = Url::parse(&formatted).expect("formatted proxy URL must be valid RFC 3986");
        assert_eq!(parsed.host_str(), Some("proxy.corp.local"));
        assert_eq!(parsed.port(), Some(8080));
        assert_eq!(parsed.username(), "user%40domain");
        assert_eq!(parsed.password(), Some("p%40ss%3Aw%23rd%2F100%25%3Fa"));
    }

    #[test]
    fn test_sanitize_filename_for_deep_vietnamese_dir_respects_max_path() {
        let deep_dir = Path::new(r"C:\Users\MinStudio\Tài liệu dự án\Bản phát hành năm 2026\Thư mục con lồng rất sâu để kiểm thử giới hạn đường dẫn Windows MAX_PATH\Tập tin tải xuống cực dài");
        let long_name = "Video_hướng_dẫn_tiếng_Việt_siêu_dài_🎬🎉_".repeat(4) + ".mp4";
        let safe = sanitize_filename_for_dir(&long_name, deep_dir);
        let full_part_len = format!(
            "{}\\{}.12345678.minpart",
            deep_dir.to_string_lossy(),
            safe
        )
        .encode_utf16()
        .count();
        assert!(
            full_part_len <= 259,
            "Expected full .minpart path <= 259 UTF-16 units, got {full_part_len} ({safe})"
        );
        assert!(safe.ends_with(".mp4"));
    }

    #[test]
    fn test_custom_ca_cert_path_fails_fast_on_missing_file() {
        let settings = AppSettings {
            custom_ca_cert_path: Some(r"C:\nonexistent_min_ca_cert_12345.pem".to_string()),
            ..Default::default()
        };
        let res = build_http_client_from_settings(&settings, false);
        assert!(res.is_err());
    }

    #[test]
    fn test_category_and_disk_space() {
        let settings = AppSettings::default();
        let (cat, save_dir) = resolve_category_and_save_dir("installer.msi", &settings);
        assert_eq!(cat, DownloadCategory::Programs);
        assert!(save_dir.ends_with("Programs"));

        let free = query_disk_free_bytes(Path::new(&save_dir));
        #[cfg(windows)]
        assert!(free.unwrap_or(0) > 0);
    }
}
