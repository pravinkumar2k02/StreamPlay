use serde::{Deserialize, Serialize};
use url::Url;

pub const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
pub const VLC_USER_AGENT: &str = "VLC/3.0.21 LibVLC/3.0.21";

/// What to stream and which headers to send to the server that has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamRequest {
    pub url: String,
    pub title: Option<String>,
    pub user_agent: String,
    pub cookie: Option<String>,
    pub authorization: Option<String>,
    pub referer: Option<String>,
    pub extra_headers: Vec<(String, String)>,
    pub allow_insecure_tls: bool,
}

impl Default for StreamRequest {
    fn default() -> Self {
        Self {
            url: String::new(),
            title: None,
            user_agent: DEFAULT_USER_AGENT.to_owned(),
            cookie: None,
            authorization: None,
            referer: None,
            extra_headers: Vec::new(),
            allow_insecure_tls: false,
        }
    }
}

impl StreamRequest {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into(), ..Self::default() }
    }

    /// The headers for the origin server, blank values left out.
    pub fn origin_headers(&self) -> Vec<(String, String)> {
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut put = |name: &str, value: &str| {
            let (name, value) = (name.trim(), value.trim());
            if !name.is_empty() && !value.is_empty() {
                headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
                headers.push((name.to_owned(), value.to_owned()));
            }
        };
        put("User-Agent", &self.user_agent);
        put("Referer", self.referer.as_deref().unwrap_or(""));
        put("Cookie", self.cookie.as_deref().unwrap_or(""));
        put("Authorization", self.authorization.as_deref().unwrap_or(""));
        for (name, value) in &self.extra_headers {
            put(name, value);
        }
        headers
    }

    pub fn origin_host(&self) -> Option<String> {
        Url::parse(&self.url).ok()?.host_str().map(str::to_ascii_lowercase)
    }

    pub fn is_http(&self) -> bool {
        is_http_url(&self.url)
    }
}

pub fn is_http_url(value: &str) -> bool {
    let lower = value.trim_start().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}
