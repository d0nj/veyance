use std::collections::HashSet;

use url::Url;

use crate::model::MAX_BULK_URLS;

pub fn validate_download_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(String::from("URL is empty"));
    }
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        scheme => return Err(format!("Unsupported URL scheme: {scheme}")),
    }
    if parsed.host_str().is_none() {
        return Err(String::from("URL is missing a host"));
    }
    Ok(parsed)
}

pub fn extract_urls_from_text(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed_line = line.trim();
        let effective_line = if trimmed_line
            .as_bytes()
            .get(..4)
            .is_some_and(|b| b.eq_ignore_ascii_case(b"url="))
        {
            &trimmed_line[4..]
        } else {
            trimmed_line
        };

        for token in effective_line.split_whitespace() {
            let cleaned = token
                .trim_start_matches(['"', '\'', '<', '(', '['])
                .trim_end_matches(['"', '\'', '>', ')', ']', ',', ';']);
            if let Ok(url) = validate_download_url(cleaned) {
                let normalized = url.to_string();
                if seen.insert(normalized.clone()) {
                    out.push(normalized);
                    if out.len() >= MAX_BULK_URLS {
                        return out;
                    }
                }
            }
        }
    }
    out
}

pub fn expand_url_pattern(pattern: &str) -> Result<Vec<String>, String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err(String::from("Pattern is empty"));
    }

    if trimmed.contains('\n') || trimmed.contains('\r') || trimmed.contains(' ') {
        let urls = extract_urls_from_text(trimmed);
        if urls.is_empty() {
            return Err(String::from("No valid HTTP/HTTPS URLs found"));
        }
        return Ok(urls);
    }

    let mut current = vec![trimmed.to_string()];
    let mut expanded_any = false;

    loop {
        let mut next = Vec::new();
        let mut progressed = false;

        for base in &current {
            if let Some((open, close, items)) = find_next_range(base) {
                progressed = true;
                expanded_any = true;
                let prefix = &base[..open];
                let suffix = &base[close + 1..];
                for item in &items {
                    if next.len() >= MAX_BULK_URLS {
                        return Err(format!("Batch expansion exceeds {MAX_BULK_URLS} URL limit"));
                    }
                    next.push(format!("{prefix}{item}{suffix}"));
                }
            } else {
                if next.len() >= MAX_BULK_URLS {
                    return Err(format!("Batch expansion exceeds {MAX_BULK_URLS} URL limit"));
                }
                next.push(base.clone());
            }
        }

        if !progressed {
            break;
        }
        current = next;
    }

    if !expanded_any {
        let urls = extract_urls_from_text(trimmed);
        if urls.is_empty() {
            return Err(String::from("Invalid URL"));
        }
        return Ok(urls);
    }

    let mut validated = Vec::with_capacity(current.len());
    for candidate in current {
        let parsed = validate_download_url(&candidate)?;
        validated.push(parsed.to_string());
    }
    Ok(validated)
}

fn find_next_range(s: &str) -> Option<(usize, usize, Vec<String>)> {
    let bytes = s.as_bytes();
    let mut search_from = 0usize;
    while let Some(rel_open) = s[search_from..].find('[') {
        let open = search_from + rel_open;
        let rel_close = s[open + 1..].find(']')?;
        let close = open + 1 + rel_close;
        let inner = &s[open + 1..close];
        if let Some(items) = parse_range_spec(inner) {
            return Some((open, close, items));
        }
        search_from = close + 1;
        if search_from >= bytes.len() {
            break;
        }
    }
    None
}

fn parse_range_spec(spec: &str) -> Option<Vec<String>> {
    let (range_part, step_part) = match spec.split_once(':') {
        Some((r, s)) => (r, Some(s)),
        None => (spec, None),
    };
    let (start_str, end_str) = range_part.split_once('-')?;
    if start_str.is_empty() || end_str.is_empty() {
        return None;
    }

    let step = match step_part {
        Some(s) => s.parse::<u32>().ok()?.max(1),
        None => 1,
    };

    if start_str.bytes().all(|b| b.is_ascii_digit()) && end_str.bytes().all(|b| b.is_ascii_digit())
    {
        let start = start_str.parse::<u32>().ok()?;
        let end = end_str.parse::<u32>().ok()?;
        if end < start {
            return None;
        }
        let width = if start_str.starts_with('0') && start_str.len() > 1 {
            start_str.len()
        } else if end_str.starts_with('0') && end_str.len() > 1 {
            end_str.len()
        } else {
            0
        };
        let mut items = Vec::new();
        let mut cur = start;
        while cur <= end {
            if items.len() > MAX_BULK_URLS {
                return Some(items);
            }
            if width > 0 {
                items.push(format!("{cur:0width$}"));
            } else {
                items.push(cur.to_string());
            }
            match cur.checked_add(step) {
                Some(n) => cur = n,
                None => break,
            }
        }
        return Some(items);
    }

    if start_str.len() == 1 && end_str.len() == 1 {
        let s_b = start_str.as_bytes()[0];
        let e_b = end_str.as_bytes()[0];
        let same_case_alpha = (s_b.is_ascii_lowercase() && e_b.is_ascii_lowercase())
            || (s_b.is_ascii_uppercase() && e_b.is_ascii_uppercase());
        if same_case_alpha && e_b >= s_b {
            let mut items = Vec::new();
            let mut cur = s_b;
            while cur <= e_b {
                items.push((cur as char).to_string());
                match cur.checked_add(step.min(255) as u8) {
                    Some(n) => cur = n,
                    None => break,
                }
            }
            return Some(items);
        }
    }

    None
}
