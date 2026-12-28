use lepton::history::*;

#[test]
fn prefix_matches_host_without_scheme() {
    let h = History::open_in_memory().unwrap();
    h.visit("https://www.youtube.com/", "YouTube", 1).unwrap();
    let s = h.suggest("you", 8).unwrap();
    assert_eq!(s[0].url, "https://www.youtube.com/");
}

#[test]
fn title_matches() {
    let h = History::open_in_memory().unwrap();
    h.visit("https://a.com/x", "유니티 셰이더 그래프", 1).unwrap();
    assert_eq!(h.suggest("셰이더", 8).unwrap().len(), 1);
}

#[test]
fn ranked_by_count_then_recent() {
    let h = History::open_in_memory().unwrap();
    h.visit("https://ab.com/", "", 1).unwrap();
    h.visit("https://ac.com/", "", 2).unwrap();
    h.visit("https://ac.com/", "", 3).unwrap();
    h.visit("https://ad.com/", "", 4).unwrap();
    let s: Vec<String> = h.suggest("a", 8).unwrap().into_iter().map(|x| x.url).collect();
    assert_eq!(s, vec!["https://ac.com/", "https://ad.com/", "https://ab.com/"]);
}

#[test]
fn limit_respected() {
    let h = History::open_in_memory().unwrap();
    for i in 0..20 {
        h.visit(&format!("https://site{i}.com/"), "", i).unwrap();
    }
    assert_eq!(h.suggest("site", 8).unwrap().len(), 8);
}

#[test]
fn internal_pages_not_recorded() {
    let h = History::open_in_memory().unwrap();
    h.visit("axnox://settings", "설정", 1).unwrap();
    h.visit("about:blank", "", 1).unwrap();
    assert!(h.suggest("", 8).unwrap().is_empty());
}

#[test]
fn same_url_updates_title() {
    let h = History::open_in_memory().unwrap();
    h.visit("https://a.com/", "old", 1).unwrap();
    h.visit("https://a.com/", "new", 2).unwrap();
    let s = h.suggest("a.com", 8).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].title, "new");
}

#[test]
fn empty_title_keeps_old_title() {
    let h = History::open_in_memory().unwrap();
    h.visit("https://a.com/", "Title", 1).unwrap();
    h.visit("https://a.com/", "", 2).unwrap();
    assert_eq!(h.suggest("a.com", 8).unwrap()[0].title, "Title");
}

#[test]
fn like_wildcards_are_literal() {
    let h = History::open_in_memory().unwrap();
    h.visit("https://abc.com/", "", 1).unwrap();
    assert!(h.suggest("a%c", 8).unwrap().is_empty());
    assert!(h.suggest("a_c", 8).unwrap().is_empty());
}

#[test]
fn persists_on_disk() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("history.sqlite");
    History::open(&p).unwrap().visit("https://a.com/", "A", 1).unwrap();
    assert_eq!(History::open(&p).unwrap().suggest("a", 8).unwrap().len(), 1);
}

#[test]
fn clear_forgets_everything() {
    let h = History::open_in_memory().unwrap();
    h.visit("https://a.com/", "A", 1).unwrap();
    h.visit("https://b.com/", "B", 2).unwrap();
    h.clear().unwrap();
    assert!(h.suggest("", 8).unwrap().is_empty());
    h.visit("https://c.com/", "C", 3).unwrap();
    assert_eq!(h.suggest("c", 8).unwrap().len(), 1);
}

#[test]
fn recent_and_delete() {
    let h = History::open_in_memory().unwrap();
    h.visit("https://a.com/", "Alpha", 10).unwrap();
    h.visit("https://b.com/", "Beta", 20).unwrap();
    let r = h.recent("", 10).unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].url, "https://b.com/");
    h.delete("https://b.com/").unwrap();
    let r = h.recent("alpha", 10).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].url, "https://a.com/");
}
