use std::time::Duration;

use reqwest::header::{
    ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG,
    HeaderName, HeaderValue, LAST_MODIFIED, RANGE, REFERER,
};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use tokio::sync::watch;
use url::Url;

use crate::filename::parse_content_disposition;

#[derive(Debug, Clone)]
pub struct ProbeInfo {
    pub final_url: String,
    pub total_bytes: Option<u64>,
    pub supports_range: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub content_type: Option<String>,
    pub suggested_filename: Option<String>,
}

fn hosts_relation(origin_url: &str, target_url: &str) -> (bool, bool) {
    let Ok(origin) = Url::parse(origin_url) else {
        return (false, false);
    };
    let Ok(target) = Url::parse(target_url) else {
        return (false, false);
    };
    let (Some(oh), Some(th)) = (origin.host_str(), target.host_str()) else {
        return (false, false);
    };
    let oh_low = oh.to_ascii_lowercase();
    let th_low = th.to_ascii_lowercase();
    if oh_low == th_low {
        return (true, true);
    }
    let same_cookie_domain = th_low.ends_with(&format!(".{oh_low}"));
    (false, same_cookie_domain)
}

pub fn apply_custom_headers_for_url(
    mut req: RequestBuilder,
    origin_url: &str,
    target_url: &str,
    referer: Option<&str>,
    headers: &[(String, String)],
) -> RequestBuilder {
    let (exact_host, same_cookie_domain) = hosts_relation(origin_url, target_url);
    if let Some(ref_val) = referer
        && !ref_val.trim().is_empty()
        && let Ok(val) = HeaderValue::from_str(ref_val.trim())
    {
        req = req.header(REFERER, val);
    }
    for (k, v) in headers {
        let key_trim = k.trim();
        let lower = key_trim.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "authorization" | "proxy-authorization" | "x-api-key"
        ) && !exact_host
        {
            continue;
        }
        if lower == "cookie" && !same_cookie_domain {
            continue;
        }
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(key_trim.as_bytes()),
            HeaderValue::from_str(v.trim()),
        ) {
            req = req.header(name, val);
        }
    }
    req
}

pub async fn probe_url(
    client: &Client,
    url: &str,
    referer: Option<&str>,
    headers: &[(String, String)],
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<ProbeInfo, String> {
    let mut last_err = String::from("Probe failed");

    for attempt in 0..3u8 {
        if *cancel_rx.borrow() {
            return Err(String::from("Cancelled"));
        }

        match probe_once(client, url, referer, headers, cancel_rx).await {
            Ok(info) => return Ok(info),
            Err(ProbeFailure::Fatal(msg)) => return Err(msg),
            Err(ProbeFailure::Transient(msg)) => {
                last_err = msg;
                if attempt < 2 {
                    let delay = Duration::from_millis(300u64 << attempt);
                    tokio::select! {
                        _ = tokio::time::sleep(delay) => {}
                        _ = wait_cancelled(cancel_rx) => return Err(String::from("Cancelled")),
                    }
                }
            }
        }
    }

    Err(last_err)
}

enum ProbeFailure {
    Transient(String),
    Fatal(String),
}

async fn probe_once(
    client: &Client,
    url: &str,
    referer: Option<&str>,
    headers: &[(String, String)],
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<ProbeInfo, ProbeFailure> {
    let mut head_fallback_info: Option<ProbeInfo> = None;

    let head_req = apply_custom_headers_for_url(client.head(url), url, url, referer, headers);
    let head_res = tokio::select! {
        res = head_req.send() => Some(res),
        _ = wait_cancelled(cancel_rx) => None,
    };
    let Some(head_res) = head_res else {
        return Err(ProbeFailure::Fatal(String::from("Cancelled")));
    };

    if let Ok(resp) = head_res {
        let status = resp.status();
        if status.is_success() {
            let info = extract_common(&resp, false);
            if info.supports_range && info.total_bytes.is_some_and(|t| t > 0) {
                return Ok(info);
            }
            head_fallback_info = Some(info);
        } else if !matches!(
            status,
            StatusCode::METHOD_NOT_ALLOWED
                | StatusCode::FORBIDDEN
                | StatusCode::NOT_IMPLEMENTED
                | StatusCode::BAD_REQUEST
        ) {
            if status.is_server_error()
                || status == StatusCode::TOO_MANY_REQUESTS
                || status == StatusCode::REQUEST_TIMEOUT
            {
                return Err(ProbeFailure::Transient(format!("HTTP {status}")));
            }
            return Err(ProbeFailure::Fatal(format!("HTTP {status}")));
        }
    }

    let get_req = apply_custom_headers_for_url(
        client.get(url).header(RANGE, "bytes=0-0"),
        url,
        url,
        referer,
        headers,
    );
    let get_res = tokio::select! {
        res = get_req.send() => Some(res),
        _ = wait_cancelled(cancel_rx) => None,
    };
    let Some(get_res) = get_res else {
        return Err(ProbeFailure::Fatal(String::from("Cancelled")));
    };

    let get_resp =
        get_res.map_err(|e| ProbeFailure::Transient(format!("Probe request failed: {e}")))?;

    let status = get_resp.status();
    let result = match status {
        StatusCode::PARTIAL_CONTENT => {
            let mut info = extract_common(&get_resp, true);
            if let Some((_, _, total)) =
                header_str(&get_resp, CONTENT_RANGE).and_then(parse_content_range)
            {
                info.supports_range = true;
                info.total_bytes = total;
            } else {
                info.supports_range = false;
            }
            if info.total_bytes.is_none()
                && let Some(prev) = head_fallback_info.take()
            {
                info.total_bytes = prev.total_bytes.filter(|&t| t > 0);
            }
            Ok(info)
        }
        StatusCode::OK => {
            let mut info = extract_common(&get_resp, false);
            info.supports_range = false;
            if info.total_bytes.is_none()
                && let Some(prev) = head_fallback_info.take()
            {
                info.total_bytes = prev.total_bytes;
            }
            Ok(info)
        }
        StatusCode::RANGE_NOT_SATISFIABLE => {
            if is_zero_byte_content_range(header_str(&get_resp, CONTENT_RANGE)) {
                let mut info = extract_common(&get_resp, false);
                info.total_bytes = Some(0);
                info.supports_range = false;
                Ok(info)
            } else {
                Err(ProbeFailure::Fatal(format!("HTTP {status}")))
            }
        }
        _ if status.is_server_error()
            || status == StatusCode::TOO_MANY_REQUESTS
            || status == StatusCode::REQUEST_TIMEOUT =>
        {
            Err(ProbeFailure::Transient(format!("HTTP {status}")))
        }
        _ => Err(ProbeFailure::Fatal(format!("HTTP {status}"))),
    };

    drop(get_resp);
    result
}

fn extract_common(resp: &Response, is_partial: bool) -> ProbeInfo {
    let accept_ranges = header_str(resp, ACCEPT_RANGES)
        .map(|v| v.to_ascii_lowercase().contains("bytes"))
        .unwrap_or(false);
    let total_bytes = if is_partial {
        None
    } else {
        header_str(resp, CONTENT_LENGTH).and_then(|v| v.trim().parse::<u64>().ok())
    };
    let etag = header_str(resp, ETAG).map(|s| s.trim().to_string());
    let last_modified = header_str(resp, LAST_MODIFIED).map(|s| s.trim().to_string());
    let content_type = header_str(resp, CONTENT_TYPE).map(|s| s.trim().to_string());
    let suggested_filename =
        header_str(resp, CONTENT_DISPOSITION).and_then(parse_content_disposition);

    ProbeInfo {
        final_url: resp.url().to_string(),
        total_bytes,
        supports_range: accept_ranges,
        etag,
        last_modified,
        content_type,
        suggested_filename,
    }
}

fn header_str(resp: &Response, name: HeaderName) -> Option<&str> {
    resp.headers().get(name)?.to_str().ok()
}

pub fn parse_content_range(header: &str) -> Option<(u64, u64, Option<u64>)> {
    let trimmed = header.trim();
    if trimmed.len() < 6 || !trimmed[..6].eq_ignore_ascii_case("bytes ") {
        return None;
    }
    let rest = trimmed[6..].trim();
    let (range_part, total_part) = rest.split_once('/')?;
    let (start_str, end_str) = range_part.trim().split_once('-')?;

    let start = start_str.trim().parse::<u64>().ok()?;
    let end = end_str.trim().parse::<u64>().ok()?;
    if start > end || end == u64::MAX {
        return None;
    }

    let total_trimmed = total_part.trim();
    let total = if total_trimmed == "*" {
        None
    } else {
        let t = total_trimmed.parse::<u64>().ok()?;
        if t == 0 || t == u64::MAX || end >= t {
            return None;
        }
        Some(t)
    };

    Some((start, end, total))
}

fn is_zero_byte_content_range(header: Option<&str>) -> bool {
    let Some(h) = header else {
        return false;
    };
    let trimmed = h.trim();
    if trimmed.len() < 6 || !trimmed[..6].eq_ignore_ascii_case("bytes ") {
        return false;
    }
    let rest = trimmed[6..].trim();
    matches!(rest, "*/0")
}

async fn wait_cancelled(rx: &mut watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow() {
            return;
        }
    }
}
