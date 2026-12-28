use url::Url;

const MAX_FILENAME_BYTES: usize = 180;
const FALLBACK_FILENAME: &str = "download.bin";

pub fn parse_content_disposition(header: &str) -> Option<String> {
    let mut ext_value: Option<String> = None;
    let mut plain_value: Option<String> = None;

    for part in split_header_params(header) {
        let Some((raw_key, raw_val)) = part.split_once('=') else {
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        let val = raw_val.trim();

        if key == "filename*" {
            let unquoted = unquote_header_value(val);
            if let Some(decoded) = decode_rfc5987(&unquoted)
                && !decoded.trim().is_empty()
            {
                ext_value = Some(decoded);
            }
        } else if key == "filename" {
            let unquoted = unquote_header_value(val);
            if !unquoted.trim().is_empty() {
                plain_value = Some(unquoted);
            }
        }
    }

    ext_value.or(plain_value)
}

fn split_header_params(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start = 0;

    for (idx, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => {
                parts.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start <= input.len() {
        parts.push(&input[start..]);
    }
    parts
}

fn unquote_header_value(val: &str) -> String {
    let trimmed = val.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        trimmed.to_string()
    }
}

fn decode_rfc5987(value: &str) -> Option<String> {
    let first_quote = value.find('\'')?;
    let charset = value[..first_quote].trim();
    let rest = &value[first_quote + 1..];
    let second_quote = rest.find('\'')?;
    let encoded = &rest[second_quote + 1..];
    let raw_bytes = percent_decode_bytes(encoded);
    if charset.eq_ignore_ascii_case("iso-8859-1") || charset.eq_ignore_ascii_case("latin1") {
        Some(raw_bytes.into_iter().map(|b| b as char).collect())
    } else {
        Some(String::from_utf8_lossy(&raw_bytes).into_owned())
    }
}

fn percent_decode_bytes(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

pub fn percent_decode_str(input: &str) -> String {
    String::from_utf8_lossy(&percent_decode_bytes(input)).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn filename_from_url(url: &Url) -> Option<String> {
    let segment = url.path_segments()?.rev().find(|seg| !seg.is_empty())?;
    let decoded = percent_decode_str(segment);
    let trimmed = decoded.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn sanitize_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or("");

    let mut cleaned = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch == '\0' || ch.is_control() {
            continue;
        }
        match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => cleaned.push('_'),
            _ => cleaned.push(ch),
        }
    }

    let pre_trimmed = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if pre_trimmed.is_empty() {
        return String::from(FALLBACK_FILENAME);
    }

    let mut candidate = pre_trimmed.to_string();
    while candidate.contains("..") {
        candidate = candidate.replace("..", "_");
    }

    let trimmed = candidate.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.is_empty() {
        return String::from(FALLBACK_FILENAME);
    }

    let mut candidate = trimmed.to_string();
    guard_reserved_name(&mut candidate);

    if candidate.len() > MAX_FILENAME_BYTES {
        candidate = truncate_preserving_ext_bytes(&candidate, MAX_FILENAME_BYTES);
        guard_reserved_name(&mut candidate);
    }

    let final_trim = candidate.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if final_trim.is_empty() {
        String::from(FALLBACK_FILENAME)
    } else {
        final_trim.to_string()
    }
}

fn guard_reserved_name(candidate: &mut String) {
    let stem_before_dot = candidate
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if is_windows_reserved_name(stem_before_dot) {
        candidate.insert(0, '_');
    }
}

fn is_windows_reserved_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "CONIN$"
            | "CONOUT$"
            | "COM0"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT0"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn truncate_preserving_ext_bytes(name: &str, max_bytes: usize) -> String {
    if let Some((stem, ext)) = split_stem_ext(name)
        && ext.len() + 2 < max_bytes
    {
        let keep_stem_bytes = max_bytes - ext.len() - 1;
        let truncated_stem = truncate_utf8_bytes(stem, keep_stem_bytes)
            .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
        if !truncated_stem.is_empty() {
            return format!("{truncated_stem}.{ext}");
        }
    }
    truncate_utf8_bytes(name, max_bytes).to_string()
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

pub(crate) fn split_stem_ext(name: &str) -> Option<(&str, &str)> {
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() || ext.len() > 16 {
        None
    } else {
        Some((stem, ext))
    }
}
