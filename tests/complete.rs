use axnox_browser::history::{inline_completion, Suggestion};

fn list(urls: &[&str]) -> Vec<Suggestion> {
    urls.iter().map(|u| Suggestion { url: u.to_string(), title: String::new() }).collect()
}

#[test]
fn completes_the_site_first() {
    let l = list(&["https://www.youtube.com/watch?v=1", "https://yo.example/"]);
    assert_eq!(inline_completion("yo", &l).as_deref(), Some("youtube.com"));
    // keeps what was typed as typed
    assert_eq!(inline_completion("YouT", &l).as_deref(), Some("YouTube.com"));
}

#[test]
fn goes_on_into_the_path() {
    let l = list(&["https://github.com/AxisNox42/axnox-apps/"]);
    assert_eq!(inline_completion("github.com/ax", &l).as_deref(), Some("github.com/axisNox42/axnox-apps"));
}

#[test]
fn nothing_for_searches_or_no_match() {
    let l = list(&["https://www.youtube.com/"]);
    assert_eq!(inline_completion("yo tube", &l), None);
    assert_eq!(inline_completion("", &l), None);
    assert_eq!(inline_completion("youtube.com", &l), None);
    // a whole site name does not run on into a long address
    let w = list(&["https://www.youtube.com/watch?v=1&list=RD"]);
    assert_eq!(inline_completion("youtube.com", &w), None);
    assert_eq!(inline_completion("tube", &l), None);
    // a non-ASCII start does not break on character edges
    assert_eq!(inline_completion("유튜", &l), None);
}
