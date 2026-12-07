use axnox_browser::omnibox::*;

#[test]
fn resolves() {
    let g = SearchEngine::google();
    assert_eq!(resolve_input("naver.com", &g), "https://naver.com/");
    assert_eq!(resolve_input("  https://a.com/x?y=1 ", &g), "https://a.com/x?y=1");
    assert_eq!(resolve_input("localhost:3000", &g), "http://localhost:3000/");
    assert_eq!(resolve_input("localhost", &g), "http://localhost/");
    assert_eq!(resolve_input("127.0.0.1:8080/a", &g), "http://127.0.0.1:8080/a");
    assert_eq!(resolve_input("axnox://settings", &g), "axnox://settings");
    assert_eq!(resolve_input("docs.rs/slint", &g), "https://docs.rs/slint");
    assert_eq!(resolve_input("hello world", &g), "https://www.google.com/search?q=hello%20world");
    assert_eq!(
        resolve_input("유니티 셰이더", &g),
        "https://www.google.com/search?q=%EC%9C%A0%EB%8B%88%ED%8B%B0%20%EC%85%B0%EC%9D%B4%EB%8D%94"
    );
    assert_eq!(resolve_input("3.14", &g), "https://www.google.com/search?q=3.14");
    assert_eq!(resolve_input("a.com b", &g), "https://www.google.com/search?q=a.com%20b");
    assert_eq!(resolve_input("javascript:alert(1)", &g), "https://www.google.com/search?q=javascript%3Aalert(1)");
    assert_eq!(resolve_input("c++ & rust", &g), "https://www.google.com/search?q=c%2B%2B%20%26%20rust");
}

#[test]
fn custom_engine() {
    let e = SearchEngine { name: "Naver".into(), template: "https://search.naver.com/search.naver?query={q}".into() };
    assert_eq!(resolve_input("날씨", &e), "https://search.naver.com/search.naver?query=%EB%82%A0%EC%94%A8");
}

#[test]
fn empty_input_is_empty() {
    assert_eq!(resolve_input("   ", &SearchEngine::google()), "");
}
