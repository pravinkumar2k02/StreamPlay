//! Formatting and URL extraction shared by the screens.

pub fn format_duration_ms(ms: u64) -> String {
    let total = ms / 1000;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 { format!("{hours:02}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]) }
}

/// The first http(s) link in a piece of shared or pasted text.
pub fn extract_first_http_url(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let start = ["http://", "https://"].iter().filter_map(|scheme| lower.find(scheme)).min()?;
    let rest = &text[start..];
    let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"')).unwrap_or(rest.len());
    let url = rest[..end].trim_end_matches(['.', ',', ')', ']', '"', '\'']);
    (url.len() > url.find("//").map_or(0, |i| i + 2)).then(|| url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations_and_sizes() {
        assert_eq!(format_duration_ms(0), "00:00");
        assert_eq!(format_duration_ms(65_000), "01:05");
        assert_eq!(format_duration_ms(3_723_000), "01:02:03");
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(128 * 1024 * 1024), "128.0 MB");
    }

    #[test]
    fn extracts_the_first_link_from_shared_text() {
        let shared = "Watch this: HTTPS://example.com/d?id=7&x=1). Then http://other";
        assert_eq!(extract_first_http_url(shared).as_deref(), Some("HTTPS://example.com/d?id=7&x=1"));
        assert_eq!(extract_first_http_url("<http://a.test/v.mkv>").as_deref(), Some("http://a.test/v.mkv"));
        assert_eq!(extract_first_http_url("no links here"), None);
        assert_eq!(extract_first_http_url("http://"), None);
    }
}
