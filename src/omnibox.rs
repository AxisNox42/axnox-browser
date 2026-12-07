//! Address bar: turn what the user typed into a URL to load (an address or a search).
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

/// Characters kept as-is in a search query; everything else is percent-encoded.
const QUERY: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~').remove(b'(').remove(b')');

const SCHEMES: [&str; 5] = ["http", "https", "file", "axnox", "about"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchEngine {
    pub name: String,
    /// `{q}` is replaced by the encoded query.
    pub template: String,
}

impl SearchEngine {
    pub fn google() -> Self {
        SearchEngine { name: "Google".into(), template: "https://www.google.com/search?q={q}".into() }
    }
    pub fn search_url(&self, query: &str) -> String {
        self.template.replace("{q}", &utf8_percent_encode(query, QUERY).to_string())
    }
}

impl Default for SearchEngine {
    fn default() -> Self {
        SearchEngine::google()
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
