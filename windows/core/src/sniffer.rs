//! Identifies the container from the first bytes of a download, whatever the server calls it.

use percent_encoding::percent_decode_str;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContainerFormat {
    Mkv,
    Webm,
    Mp4,
    Mov,
    Avi,
    Flv,
    MpegTs,
    Ogg,
    Hls,
    Dash,
    Html,
    #[default]
    Unknown,
}

impl ContainerFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mkv => "MKV",
            Self::Webm => "WebM",
            Self::Mp4 => "MP4",
            Self::Mov => "MOV",
            Self::Avi => "AVI",
            Self::Flv => "FLV",
            Self::MpegTs => "MPEG-TS",
            Self::Ogg => "Ogg",
            Self::Hls => "HLS",
            Self::Dash => "DASH",
            Self::Html => "HTML Page",
            Self::Unknown => "Video",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Mkv => "video/x-matroska",
            Self::Webm => "video/webm",
            Self::Mp4 | Self::Unknown => "video/mp4",
            Self::Mov => "video/quicktime",
            Self::Avi => "video/x-msvideo",
            Self::Flv => "video/x-flv",
            Self::MpegTs => "video/mp2t",
            Self::Ogg => "video/ogg",
            Self::Hls => "application/x-mpegURL",
            Self::Dash => "application/dash+xml",
            Self::Html => "text/html",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Mkv => "mkv",
            Self::Webm => "webm",
            Self::Mp4 | Self::Unknown => "mp4",
            Self::Mov => "mov",
            Self::Avi => "avi",
            Self::Flv => "flv",
            Self::MpegTs => "ts",
            Self::Ogg => "ogg",
            Self::Hls => "m3u8",
            Self::Dash => "mpd",
            Self::Html => "html",
        }
    }

    /// HLS and DASH are playlists of further URLs, which the player fetches itself.
    pub fn is_adaptive_manifest(self) -> bool {
        matches!(self, Self::Hls | Self::Dash)
    }
}

/// The file name in a `Content-Disposition` header, without any directory part.
pub fn parse_content_disposition_filename(header: Option<&str>) -> Option<String> {
    let header = header?;
    let raw = disposition_parameter(header, "filename*")
        .and_then(|value| {
            let value = value.trim_matches('"');
            let (charset, rest) = value.split_once("''")?;
            charset.eq_ignore_ascii_case("utf-8").then(|| url_decode(rest))
        })
        .or_else(|| disposition_parameter(header, "filename").map(|v| v.trim_matches('"').to_owned()))?;

    let clean = raw.rsplit(['/', '\\']).next().unwrap_or("").trim();
    (!clean.is_empty() && clean != "." && clean != "..").then(|| clean.to_owned())
}

/// The value of one `name=value` parameter; a quoted value may contain semicolons.
fn disposition_parameter<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = header;
    while !rest.is_empty() {
        let mut in_quotes = false;
        let end = rest
            .char_indices()
            .find(|&(_, c)| {
                if c == '"' {
                    in_quotes = !in_quotes;
                }
                !in_quotes && (c == ';' || c == '\r' || c == '\n')
            })
            .map_or(rest.len(), |(i, _)| i);
        let part = &rest[..end];
        rest = rest.get(end + 1..).unwrap_or("");
        if let Some((key, value)) = part.split_once('=')
            && key.trim().eq_ignore_ascii_case(name)
        {
            let value = value.trim();
            return (!value.is_empty()).then_some(value);
        }
    }
    None
}

/// Percent-decoding as `java.net.URLDecoder` does it, where `+` is a space.
fn url_decode(value: &str) -> String {
    let spaced = value.replace('+', " ");
    percent_decode_str(&spaced).decode_utf8_lossy().into_owned()
}

/// The last path segment of a URL, when it looks like a file name.
pub fn extract_url_file_name(url: Option<&str>) -> Option<String> {
    let url = url?;
    let without_query = url.split(['#', '?']).next().unwrap_or("");
    let last = without_query.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if last.trim().is_empty() {
        return None;
    }
    let decoded = url_decode(last);
    (decoded.contains('.') && decoded.chars().count() <= 180).then_some(decoded)
}

pub fn sniff(header: &[u8], content_type: Option<&str>, file_name: Option<&str>, url: Option<&str>) -> ContainerFormat {
    use ContainerFormat::*;

    if let Some(format) = sniff_magic_bytes(header) {
        return format;
    }

    // Generic download types such as application/octet-stream say nothing and fall through.
    let content_type = content_type.map(|c| c.split(';').next().unwrap_or("").trim().to_ascii_lowercase());
    match content_type.as_deref() {
        Some("video/x-matroska" | "application/x-matroska") => return Mkv,
        Some("video/webm") => return Webm,
        Some("video/mp4" | "video/m4v") => return Mp4,
        Some("video/quicktime") => return Mov,
        Some("video/x-msvideo" | "video/avi") => return Avi,
        Some("video/x-flv") => return Flv,
        Some("video/mp2t") => return MpegTs,
        Some("video/ogg" | "application/ogg") => return Ogg,
        Some("application/vnd.apple.mpegurl" | "application/x-mpegurl") => return Hls,
        Some("application/dash+xml") => return Dash,
        Some("text/html" | "application/xhtml+xml") => return Html,
        _ => {}
    }

    let name = file_name.map(str::to_owned).or_else(|| extract_url_file_name(url)).unwrap_or_default().to_lowercase();
    let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
    match extension {
        "mkv" => Mkv,
        "webm" => Webm,
        "mp4" | "m4v" => Mp4,
        "mov" => Mov,
        "avi" => Avi,
        "flv" => Flv,
        "ts" | "m2ts" => MpegTs,
        "ogv" | "ogg" => Ogg,
        "m3u8" => Hls,
        "mpd" => Dash,
        _ => Unknown,
    }
}

fn sniff_magic_bytes(bytes: &[u8]) -> Option<ContainerFormat> {
    use ContainerFormat::*;

    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(128)]).to_ascii_lowercase();
        return Some(if head.contains("webm") && !head.contains("matroska") { Webm } else { Mkv });
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Some(if &bytes[8..12] == b"qt  " { Mov } else { Mp4 });
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"AVI " {
        return Some(Avi);
    }
    if bytes.starts_with(b"FLV") {
        return Some(Flv);
    }
    if bytes.starts_with(b"OggS") {
        return Some(Ogg);
    }
    if bytes.len() >= 189 && bytes[0] == 0x47 && bytes[188] == 0x47 {
        return Some(MpegTs);
    }

    // Text manifests and HTML error pages.
    let prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
    let lower = prefix.trim_start_matches(['\u{FEFF}', ' ', '\t', '\r', '\n']).to_ascii_lowercase();
    if lower.starts_with("#extm3u") {
        return Some(Hls);
    }
    if (lower.starts_with("<?xml") && lower.contains("<mpd")) || lower.starts_with("<mpd") {
        return Some(Dash);
    }
    if ["<!doctype html", "<html", "<head", "<script"].iter().any(|tag| lower.starts_with(tag)) {
        return Some(Html);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const EBML: &[u8] = &[0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x82];

    fn ebml(doc_type: &str) -> Vec<u8> {
        [EBML, doc_type.as_bytes()].concat()
    }

    #[test]
    fn sniffs_mkv_ignoring_attachment_and_octet_stream() {
        let format = sniff(
            &ebml("matroska"),
            Some("application/octet-stream"),
            None,
            Some("https://cdn.example.com/api/download?id=9981"),
        );
        assert_eq!(format, ContainerFormat::Mkv);
    }

    #[test]
    fn sniffs_webm_from_ebml_doctype() {
        assert_eq!(sniff(&ebml("webm"), Some("application/octet-stream"), None, None), ContainerFormat::Webm);
    }

    #[test]
    fn sniffs_mp4_and_mov_from_ftyp_atom() {
        let mp4 = b"\x00\x00\x00\x20ftypisom";
        let mov = b"\x00\x00\x00\x14ftypqt  ";
        assert_eq!(sniff(mp4, Some("application/octet-stream"), None, None), ContainerFormat::Mp4);
        assert_eq!(sniff(mov, Some("application/octet-stream"), None, None), ContainerFormat::Mov);
    }

    #[test]
    fn detects_html_login_page_instead_of_video() {
        let html = b"  \n<!DOCTYPE html><html><body>Sign in</body></html>";
        assert_eq!(sniff(html, None, None, Some("https://example.com/video.mkv")), ContainerFormat::Html);
    }

    #[test]
    fn sniffs_hls_and_dash_manifests() {
        let hls = b"#EXTM3U\n#EXT-X-VERSION:3\n";
        let dash = b"<?xml version=\"1.0\"?><MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\"></MPD>";
        assert_eq!(sniff(hls, None, None, None), ContainerFormat::Hls);
        assert_eq!(sniff(dash, None, None, None), ContainerFormat::Dash);
    }

    #[test]
    fn falls_back_to_the_file_name_when_bytes_and_type_say_nothing() {
        let format = sniff(&[0u8; 16], Some("application/octet-stream"), None, Some("http://h/a/Clip.M2TS?x=1"));
        assert_eq!(format, ContainerFormat::MpegTs);
    }

    #[test]
    fn parses_content_disposition_safely() {
        let parse = |h| parse_content_disposition_filename(Some(h));
        assert_eq!(parse("attachment; filename=\"Movie.2026.1080p.mkv\"").as_deref(), Some("Movie.2026.1080p.mkv"));
        assert_eq!(parse("attachment; filename*=UTF-8''Anime%20Ep%2001.mkv").as_deref(), Some("Anime Ep 01.mkv"));
        assert_eq!(parse("attachment; filename=\"../../evil.mp4\"").as_deref(), Some("evil.mp4"));
        assert_eq!(parse("attachment; filename=\"a;b.mkv\"").as_deref(), Some("a;b.mkv"));
        assert_eq!(parse("attachment; filename=plain.mkv; size=3").as_deref(), Some("plain.mkv"));
        assert_eq!(parse("inline"), None);
    }
}
