//! Lightweight bookmarks list (`bookmarks.json`), newest first.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub added_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    pub items: Vec<Bookmark>,
}

impl List {
    pub fn contains(&self, url: &str) -> bool {
        let u = url.trim();
        !u.is_empty() && self.items.iter().any(|b| b.url == u)
    }

    /// Adds the bookmark if missing, or removes it if present.
    /// Returns `true` when added, `false` when removed (or ignored if URL is empty/blank).
    pub fn toggle(&mut self, url: &str, title: &str, now: u64) -> bool {
        let u = url.trim();
        if u.is_empty() || u == "about:blank" {
            return false;
        }
        if let Some(pos) = self.items.iter().position(|b| b.url == u) {
            self.items.remove(pos);
            return false;
        }
        self.items.insert(
            0,
            Bookmark {
                url: u.to_string(),
                title: title.trim().to_string(),
                added_at: now,
            },
        );
        true
    }

    pub fn remove(&mut self, url: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|b| b.url != url);
        self.items.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_adds_and_removes_newest_first() {
        let mut list = List::default();
        assert!(list.toggle("https://a.test", "A", 1));
        assert!(list.toggle("https://b.test", "B", 2));
        assert!(list.contains("https://a.test"));
        assert_eq!(list.items[0].url, "https://b.test");
        assert!(!list.toggle("https://a.test", "A", 3));
        assert!(!list.contains("https://a.test"));
        assert_eq!(list.items.len(), 1);
    }

    #[test]
    fn ignores_empty_and_blank() {
        let mut list = List::default();
        assert!(!list.toggle("", "Empty", 1));
        assert!(!list.toggle("about:blank", "Blank", 2));
        assert!(list.items.is_empty());
    }
}
