//! Visited pages (SQLite), used for address bar suggestions.
use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub url: String,
    pub title: String,
    pub count: i64,
    pub last_at: i64,
}

pub struct History {
    db: Connection,
}

fn err(e: rusqlite::Error) -> String {
    format!("방문 기록 오류: {e}")
}

impl History {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("방문 기록 폴더를 만들지 못했습니다: {e}"))?;
        }
        Self::init(Connection::open(path).map_err(err)?)
    }

    pub fn open_in_memory() -> Result<Self, String> {
        Self::init(Connection::open_in_memory().map_err(err)?)
    }

    fn init(db: Connection) -> Result<Self, String> {
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS visits(url TEXT PRIMARY KEY, title TEXT NOT NULL, count INTEGER NOT NULL, last_at INTEGER NOT NULL);",
        )
        .map_err(err)?;
        Ok(History { db })
    }

    /// Records a visit. Only http(s) and file pages are kept.
    pub fn visit(&self, url: &str, title: &str, at: u64) -> Result<(), String> {
        if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file:")) {
            return Ok(());
        }
        self.db
            .execute(
                "INSERT INTO visits(url, title, count, last_at) VALUES(?1, ?2, 1, ?3)
                 ON CONFLICT(url) DO UPDATE SET count = count + 1, last_at = ?3,
                   title = CASE WHEN ?2 = '' THEN title ELSE ?2 END",
                params![url, title, at as i64],
            )
            .map_err(err)?;
        Ok(())
    }

    /// Forgets every visit.
    pub fn clear(&self) -> Result<(), String> {
        self.db.execute("DELETE FROM visits", []).map_err(err)?;
        Ok(())
    }

    /// Forgets one visited URL.
    pub fn delete(&self, url: &str) -> Result<(), String> {
        self.db.execute("DELETE FROM visits WHERE url = ?1", params![url]).map_err(err)?;
        Ok(())
    }

    /// Visited pages matching `query` (empty: all), most recent first.
    pub fn recent(&self, query: &str, limit: usize) -> Result<Vec<Entry>, String> {
        let escaped = query.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let pat = format!("%{escaped}%");
        let mut st = self
            .db
            .prepare_cached(
                "SELECT url, title, count, last_at FROM visits
                 WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\'
                 ORDER BY last_at DESC LIMIT ?2",
            )
            .map_err(err)?;
        let rows = st
            .query_map(params![pat, limit as i64], |r| {
                Ok(Entry { url: r.get(0)?, title: r.get(1)?, count: r.get(2)?, last_at: r.get(3)? })
            })
            .map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }

    /// Sets the title of a page already visited (titles arrive after the URL).
    pub fn set_title(&self, url: &str, title: &str) -> Result<(), String> {
        if title.is_empty() {
            return Ok(());
        }
        self.db.execute("UPDATE visits SET title = ?2 WHERE url = ?1", params![url, title]).map_err(err)?;
        Ok(())
    }

    /// Pages whose URL or title contains `text`, most visited first, then most recent.
    pub fn suggest(&self, text: &str, limit: usize) -> Result<Vec<Suggestion>, String> {
        let escaped = text.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let pat = format!("%{escaped}%");
        let mut st = self
            .db
            .prepare_cached(
                "SELECT url, title FROM visits WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\'
                 ORDER BY count DESC, last_at DESC LIMIT ?2",
            )
            .map_err(err)?;
        let rows = st
            .query_map(params![pat, limit as i64], |r| Ok(Suggestion { url: r.get(0)?, title: r.get(1)? }))
            .map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }
}

/// What the search bar fills in after `typed` (Chrome-style inline autocomplete): the first
/// suggestion whose site (`youtube.com`) or address without `https://www.` starts with what was
/// typed. Returns the whole text to show; the part after `typed` is shown selected.
/// Nothing for searches (spaces), empty input, or when nothing longer matches.
pub fn inline_completion(typed: &str, list: &[Suggestion]) -> Option<String> {
    if typed.is_empty() || typed.contains(char::is_whitespace) {
        return None;
    }
    let want = typed.to_lowercase();
    for s in list {
        let bare = s.url.split_once("://").map_or(s.url.as_str(), |(_, r)| r);
        let bare = bare.strip_prefix("www.").unwrap_or(bare);
        let host = bare.split(['/', '?', '#']).next().unwrap_or(bare);
        let path = bare.trim_end_matches('/');
        // into the path only once a "/" was typed (a typed site stays a site)
        let cands: &[&str] = if typed.contains('/') { &[host, path] } else { &[host] };
        for &cand in cands {
            let c = cand.to_lowercase();
            if c.len() > want.len() && c.starts_with(&want) && cand.is_char_boundary(typed.len()) {
                return Some(format!("{typed}{}", &cand[typed.len()..]));
            }
        }
    }
    None
}
