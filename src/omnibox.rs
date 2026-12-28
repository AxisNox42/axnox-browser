//! Address bar: turn what the user typed into a URL to load (an address or a search).
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

/// Characters kept as-is in a search query; everything else is percent-encoded.
const QUERY: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~').remove(b'(').remove(b')');

const SCHEMES: [&str; 7] = ["http", "https", "file", "lutra", "lepton", "axnox", "about"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchEngine {
    pub name: String,
    /// `{q}` is replaced by the encoded query.
    pub template: String,
}

/// A search engine the settings offer. `icon_hosts`: sites whose favicon stands for it.
pub struct Engine {
    pub name: &'static str,
    pub template: &'static str,
    pub icon_hosts: &'static [&'static str],
}

/// The first one is the default.
pub const ENGINES: &[Engine] = &[
    Engine { name: "Google", template: "https://www.google.com/search?q={q}", icon_hosts: &["google.com"] },
    Engine { name: "Naver", template: "https://search.naver.com/search.naver?query={q}", icon_hosts: &["search.naver.com", "naver.com"] },
    Engine { name: "DuckDuckGo", template: "https://duckduckgo.com/?q={q}", icon_hosts: &["duckduckgo.com"] },
    Engine { name: "Bing", template: "https://www.bing.com/search?q={q}", icon_hosts: &["bing.com"] },
];

impl SearchEngine {
    pub fn built_in(e: &Engine) -> Self {
        SearchEngine { name: e.name.into(), template: e.template.into() }
    }
    pub fn search_url(&self, query: &str) -> String {
        self.template.replace("{q}", &utf8_percent_encode(query, QUERY).to_string())
    }
}

impl Default for SearchEngine {
    fn default() -> Self {
        SearchEngine::built_in(&ENGINES[0])
    }
}

pub fn resolve_input(input: &str, engine: &SearchEngine) -> String {
    let s = input.trim();
    if s.is_empty() {
        return String::new();
    }
    if s.chars().any(char::is_whitespace) {
        return engine.search_url(s);
    }
    if let Ok(u) = url::Url::parse(s) {
        if SCHEMES.contains(&u.scheme()) {
            return u.to_string();
        }
    }
    let host_port = s.split(['/', '?', '#']).next().unwrap_or("");
    let host = host_port.rsplit_once(':').map_or(host_port, |(h, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) && !port.is_empty() { h } else { host_port }
    });
    let local = host.eq_ignore_ascii_case("localhost") || host.parse::<Ipv4Addr>().is_ok();
    let scheme = if local {
        "http"
    } else if looks_like_domain(host) {
        "https"
    } else {
        return engine.search_url(s);
    };
    match url::Url::parse(&format!("{scheme}://{s}")) {
        Ok(u) => u.to_string(),
        Err(_) => engine.search_url(s),
    }
}

/// `a.com`, `docs.rs`, `한국.kr`: dotted labels and a top-level label of letters (2+).
fn looks_like_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return false;
    }
    if !labels.iter().all(|l| l.chars().all(|c| c.is_alphanumeric() || c == '-')) {
        return false;
    }
    let tld = labels[labels.len() - 1];
    tld.chars().count() >= 2 && (tld.chars().all(char::is_alphabetic) || tld.starts_with("xn--"))
}
