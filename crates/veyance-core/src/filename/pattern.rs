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

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn strip_url_prefix(line: &str) -> &str {
    if line
        .as_bytes()
        .get(..4)
        .is_some_and(|b| b.eq_ignore_ascii_case(b"url="))
    {
        &line[4..]
    } else {
        line
    }
}

pub fn extract_urls_from_text(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in strip_bom(text).lines() {
        let trimmed_line = line.trim();
        if trimmed_line.is_empty() || trimmed_line.starts_with('#') || trimmed_line.starts_with(';')
        {
            continue;
        }
        let effective_line = strip_url_prefix(trimmed_line);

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

fn expand_token_ranges(tok: &str) -> Result<Vec<String>, String> {
    let mut current = vec![tok.to_string()];

    loop {
        let mut next = Vec::new();
        let mut progressed = false;

        for base in &current {
            if let Some((open, close, items)) = find_next_range(base) {
                progressed = true;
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

    Ok(current)
}

pub fn expand_url_pattern(pattern: &str) -> Result<Vec<String>, String> {
    let trimmed = strip_bom(pattern).trim();
    if trimmed.is_empty() {
        return Err(String::from("Enter one or more URLs or a pattern"));
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut first_range_err: Option<String> = None;

    for line in trimmed.lines() {
        let trimmed_line = line.trim();
        if trimmed_line.is_empty() || trimmed_line.starts_with('#') || trimmed_line.starts_with(';')
        {
            continue;
        }
        let effective_line = strip_url_prefix(trimmed_line);

        for token in effective_line.split_whitespace() {
            let tok = token.trim_matches(['"', '\'', '<', '>', '(', ')', ',', ';']);
            if tok.is_empty() {
                continue;
            }
            if tok.contains("://") && find_next_range(tok).is_some() {
                let expanded = expand_token_ranges(tok)?;
                for candidate in expanded {
                    match validate_download_url(&candidate) {
                        Ok(parsed) => {
                            let normalized = parsed.to_string();
                            if seen.insert(normalized.clone()) {
                                if out.len() >= MAX_BULK_URLS {
                                    return Err(format!(
                                        "Batch expansion exceeds {MAX_BULK_URLS} URL limit"
                                    ));
                                }
                                out.push(normalized);
                            }
                        }
                        Err(err) => {
                            if first_range_err.is_none() {
                                first_range_err = Some(err);
                            }
                        }
                    }
                }
            } else {
                let cleaned = tok
                    .trim_matches(['[', ']'])
                    .trim_matches(['"', '\'', '<', '>', '(', ')', ',', ';']);
                if let Ok(parsed) = validate_download_url(cleaned) {
                    let normalized = parsed.to_string();
                    if seen.insert(normalized.clone()) && out.len() < MAX_BULK_URLS {
                        out.push(normalized);
                    }
                }
            }
        }
    }

    if out.is_empty() {
        if !trimmed.contains(char::is_whitespace)
            && !trimmed.starts_with('#')
            && !trimmed.starts_with(';')
        {
            let err = first_range_err
                .or_else(|| validate_download_url(strip_url_prefix(trimmed)).err())
                .unwrap_or_else(|| String::from("Invalid URL"));
            return Err(err);
        }
        return Err(String::from("No valid HTTP/HTTPS URLs found"));
    }

    Ok(out)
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

#[derive(Debug, Clone)]
pub struct ParsedCurl {
    pub url: String,
    pub referer: Option<String>,
    pub headers: Vec<(String, String)>,
}

fn tokenize_curl(input: &str) -> Vec<String> {
    let mut normalized = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if (c == '\\' || c == '^') && i + 1 < chars.len() {
            if chars[i + 1] == '\n' {
                i += 2;
                continue;
            }
            if chars[i + 1] == '\r' && i + 2 < chars.len() && chars[i + 2] == '\n' {
                i += 3;
                continue;
            }
        }
        normalized.push(c);
        i += 1;
    }

    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut has_token = false;
    let bytes: Vec<char> = normalized.chars().collect();
    let mut idx = 0;

    while idx < bytes.len() {
        let c = bytes[idx];
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                cur.push(c);
            }
            idx += 1;
            continue;
        }
        if in_double {
            if c == '"' {
                in_double = false;
                idx += 1;
                continue;
            }
            if (c == '\\' || c == '^') && idx + 1 < bytes.len() {
                let next = bytes[idx + 1];
                if matches!(next, '"' | '\\' | '$' | '^' | '%') {
                    cur.push(next);
                    idx += 2;
                    continue;
                }
            }
            cur.push(c);
            idx += 1;
            continue;
        }

        if c.is_whitespace() {
            if has_token {
                tokens.push(std::mem::take(&mut cur));
                has_token = false;
            }
            idx += 1;
            continue;
        }
        if c == '$' && idx + 1 < bytes.len() && bytes[idx + 1] == '\'' {
            in_single = true;
            has_token = true;
            idx += 2;
            continue;
        }
        if c == '\'' {
            in_single = true;
            has_token = true;
            idx += 1;
            continue;
        }
        if c == '"' {
            in_double = true;
            has_token = true;
            idx += 1;
            continue;
        }
        if (c == '\\' || c == '^') && idx + 1 < bytes.len() {
            cur.push(bytes[idx + 1]);
            has_token = true;
            idx += 2;
            continue;
        }
        cur.push(c);
        has_token = true;
        idx += 1;
    }
    if has_token {
        tokens.push(cur);
    }
    tokens
}

pub fn parse_curl_command(raw: &str) -> Option<ParsedCurl> {
    let trimmed = raw.trim();
    let tokens = tokenize_curl(trimmed);
    let first = tokens.first()?.to_ascii_lowercase();
    if first != "curl" && first != "curl.exe" {
        return None;
    }

    let mut url: Option<String> = None;
    let mut referer: Option<String> = None;
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut i = 1;

    while i < tokens.len() {
        let tok = tokens[i].as_str();
        match tok {
            "-H" | "--header" => {
                if let Some(val) = tokens.get(i + 1)
                    && let Some((k, v)) = val.split_once(':')
                {
                    let key = k.trim();
                    let val = v.trim();
                    if !key.is_empty() && !val.is_empty() {
                        if key.eq_ignore_ascii_case("referer") {
                            referer = Some(val.to_owned());
                        } else {
                            headers.push((key.to_owned(), val.to_owned()));
                        }
                    }
                }
                i += 2;
            }
            "-b" | "--cookie" => {
                if let Some(val) = tokens.get(i + 1) {
                    let trimmed_val = val.trim();
                    if !trimmed_val.is_empty() {
                        headers.push((String::from("Cookie"), trimmed_val.to_owned()));
                    }
                }
                i += 2;
            }
            "-A" | "--user-agent" => {
                if let Some(val) = tokens.get(i + 1) {
                    let trimmed_val = val.trim();
                    if !trimmed_val.is_empty() {
                        headers.push((String::from("User-Agent"), trimmed_val.to_owned()));
                    }
                }
                i += 2;
            }
            "-e" | "--referer" => {
                if let Some(val) = tokens.get(i + 1) {
                    let trimmed_val = val.trim();
                    if !trimmed_val.is_empty() {
                        referer = Some(trimmed_val.to_owned());
                    }
                }
                i += 2;
            }
            "--url" => {
                if let Some(val) = tokens.get(i + 1)
                    && validate_download_url(val).is_ok()
                {
                    url = Some(val.clone());
                }
                i += 2;
            }
            "-X" | "--request" | "-d" | "--data" | "--data-raw" | "--data-binary" | "-o"
            | "--output" | "-u" | "--user" | "-x" | "--proxy" => {
                i += 2;
            }
            _ => {
                if !tok.starts_with('-') && url.is_none() && validate_download_url(tok).is_ok() {
                    url = Some(tok.to_owned());
                }
                i += 1;
            }
        }
    }

    let url = url?;
    Some(ParsedCurl {
        url,
        referer,
        headers,
    })
}
