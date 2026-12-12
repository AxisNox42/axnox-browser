//! The download list: what was downloaded, kept in `downloads.json`, and the words the
//! downloads panel shows for each entry. The web engine does the downloading itself.
use serde::{Deserialize, Serialize};

/// How many finished downloads the list keeps.
pub const KEEP: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Running,
    Paused,
    Done,
    /// Stopped by the user.
    Cancelled,
    /// Stopped by an error (`Record::reason` says which), or by the app closing.
    Failed,
}

impl State {
    pub fn active(self) -> bool {
        matches!(self, State::Running | State::Paused)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Record {
    pub id: u64,
    pub url: String,
    /// Full path of the file (where it is being written while running).
    pub path: String,
    /// Bytes in the whole file; None when the server didn't say.
    pub total: Option<u64>,
    pub received: u64,
    pub state: State,
    /// Why it failed, in words for the user.
    pub reason: String,
    /// Unix seconds when it started.
    pub started: u64,
}

impl Record {
    pub fn name(&self) -> &str {
        let p = self.path.trim_end_matches(['\\', '/']);
        p.rsplit(['\\', '/']).next().unwrap_or(p)
    }

    /// The extension in upper case for the panel's badge ("PDF"), at most 4 letters.
    pub fn badge(&self) -> String {
        let n = self.name();
        match n.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() && ext.len() <= 4 && ext.chars().all(|c| c.is_ascii_alphanumeric()) => {
                ext.to_ascii_uppercase()
            }
            _ => "파일".into(),
        }
    }

    pub fn host(&self) -> String {
        url::Url::parse(&self.url)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
            .unwrap_or_default()
    }

    /// 0..1, or None when the size is unknown.
    pub fn fraction(&self) -> Option<f32> {
        match self.total {
            Some(t) if t > 0 => Some((self.received as f64 / t as f64).clamp(0.0, 1.0) as f32),
            _ => None,
        }
    }

    /// The status line under the file name. `speed` is bytes per second (running only).
    pub fn status(&self, speed: Option<f64>, file_exists: bool) -> String {
        match self.state {
            State::Running | State::Paused => {
                let mut s = match self.total {
                    Some(t) => format!("{} / {}", size(self.received), size(t)),
                    None => size(self.received),
                };
                if self.state == State::Paused {
                    s.push_str(" · 일시정지");
                } else if let Some(v) = speed.filter(|v| *v >= 1.0) {
                    s.push_str(&format!(" · {}/s", size(v as u64)));
                    if let Some(t) = self.total {
                        if t > self.received {
                            s.push_str(&format!(" · {} 남음", duration(((t - self.received) as f64 / v).ceil() as u64)));
                        }
                    }
                }
                s
            }
            State::Done if !file_exists => "파일이 없습니다 (옮기거나 지움)".into(),
            State::Done => {
                let h = self.host();
                let bytes = self.total.unwrap_or(self.received);
                if h.is_empty() {
                    size(bytes)
                } else {
                    format!("{} · {h}", size(bytes))
                }
            }
            State::Cancelled => "취소됨".into(),
            State::Failed if self.reason.is_empty() => "실패".into(),
            State::Failed => format!("실패 · {}", self.reason),
        }
    }
}

/// "532 B", "12.4 KB", "3.1 MB", "1.25 GB" (1024 based, like Windows Explorer).
pub fn size(b: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if b < 1024 {
        return format!("{b} B");
    }
    let mut v = b as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v >= 100.0 {
        format!("{v:.0} {}", UNITS[i])
    } else if v >= 10.0 {
        format!("{v:.1} {}", UNITS[i])
    } else {
        format!("{v:.2} {}", UNITS[i])
    }
}

/// "8초", "3분", "1시간 5분".
pub fn duration(s: u64) -> String {
    if s < 60 {
        format!("{}초", s.max(1))
    } else if s < 3600 {
        format!("{}분", s.div_ceil(60))
    } else {
        let m = s.div_ceil(60);
        if m % 60 == 0 {
            format!("{}시간", m / 60)
        } else {
            format!("{}시간 {}분", m / 60, m % 60)
        }
    }
}

/// Download speed from progress samples, smoothed so the number doesn't jump around.
#[derive(Debug, Clone, Default)]
pub struct Speed {
    last: Option<(f64, u64)>,
    rate: Option<f64>,
}

impl Speed {
    /// `t` in seconds (any clock), `bytes` received so far.
    pub fn sample(&mut self, t: f64, bytes: u64) {
        match self.last {
            Some((t0, b0)) if t - t0 >= 0.5 => {
                let now = bytes.saturating_sub(b0) as f64 / (t - t0);
                self.rate = Some(match self.rate {
                    Some(r) => r * 0.6 + now * 0.4,
                    None => now,
                });
                self.last = Some((t, bytes));
            }
            Some(_) => {}
            None => self.last = Some((t, bytes)),
        }
    }

    pub fn rate(&self) -> Option<f64> {
        self.rate
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct List {
    pub items: Vec<Record>,
}

impl List {
    /// After loading: anything that was still running when the app closed has stopped, unless
    /// its file is there in full (the engine finished it without telling us).
    pub fn loaded(mut self) -> List {
        for r in &mut self.items {
            if r.state.active() {
                let len = std::fs::metadata(&r.path).ok().filter(|m| m.is_file()).map(|m| m.len());
                if let (Some(len), Some(t)) = (len, r.total) {
                    if len == t && t > 0 {
                        r.state = State::Done;
                        r.received = t;
                        r.reason.clear();
                        continue;
                    }
                }
                r.state = State::Failed;
                r.reason = "앱이 닫혀 중단됨".into();
            }
        }
        self.trim();
        self
    }

    pub fn next_id(&self) -> u64 {
        self.items.iter().map(|r| r.id).max().unwrap_or(0) + 1
    }

    /// Newest first.
    pub fn add(&mut self, r: Record) {
        self.items.insert(0, r);
        self.trim();
    }

    pub fn get(&self, id: u64) -> Option<&Record> {
        self.items.iter().find(|r| r.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Record> {
        self.items.iter_mut().find(|r| r.id == id)
    }

    /// Removes a finished entry (a running one stays: cancel it first).
    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|r| r.id != id || r.state.active());
        self.items.len() != before
    }

    /// Removes every finished entry.
    pub fn clear_finished(&mut self) {
        self.items.retain(|r| r.state.active());
    }

    pub fn active(&self) -> usize {
        self.items.iter().filter(|r| r.state.active()).count()
    }

    /// Bytes received / total over the running downloads with a known size (None if none).
    pub fn overall(&self) -> Option<f32> {
        let (mut got, mut all) = (0u64, 0u64);
        for r in self.items.iter().filter(|r| r.state.active()) {
            if let Some(t) = r.total.filter(|t| *t > 0) {
                got += r.received.min(t);
                all += t;
            }
        }
        (all > 0).then(|| got as f32 / all as f32)
    }

    fn trim(&mut self) {
        // running ones are never dropped; the oldest finished ones go first
        while self.items.len() > KEEP {
            match self.items.iter().rposition(|r| !r.state.active()) {
                Some(i) => {
                    self.items.remove(i);
                }
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: u64, state: State) -> Record {
        Record { id, url: "https://www.example.com/a/report.pdf".into(), path: r"C:\Users\u\Downloads\report.pdf".into(), state, ..Default::default() }
    }

    #[test]
    fn sizes() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(1023), "1023 B");
        assert_eq!(size(1024), "1.00 KB");
        assert_eq!(size(12_700), "12.4 KB");
        assert_eq!(size(3 * 1024 * 1024 + 200_000), "3.19 MB");
        assert_eq!(size(250 * 1024 * 1024), "250 MB");
        assert_eq!(size(1_342_177_280), "1.25 GB");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(0), "1초");
        assert_eq!(duration(8), "8초");
        assert_eq!(duration(61), "2분");
        assert_eq!(duration(3600), "1시간");
        assert_eq!(duration(3900), "1시간 5분");
    }

    #[test]
    fn name_badge_host() {
        let r = rec(1, State::Done);
        assert_eq!(r.name(), "report.pdf");
        assert_eq!(r.badge(), "PDF");
        assert_eq!(r.host(), "example.com");
        let mut r2 = r.clone();
        r2.path = "/tmp/archive.tar.gz".into();
        assert_eq!(r2.name(), "archive.tar.gz");
        assert_eq!(r2.badge(), "GZ");
        r2.path = "/tmp/README".into();
        assert_eq!(r2.badge(), "파일");
        r2.path = "/tmp/.bashrc".into();
        assert_eq!(r2.badge(), "파일");
        r2.path = "/tmp/x.verylongext".into();
        assert_eq!(r2.badge(), "파일");
    }

    #[test]
    fn status_lines() {
        let mut r = rec(1, State::Running);
        r.total = Some(10 * 1024 * 1024);
        r.received = 4 * 1024 * 1024;
        assert_eq!(r.status(None, true), "4.00 MB / 10.0 MB");
        assert_eq!(r.status(Some(1024.0 * 1024.0), true), "4.00 MB / 10.0 MB · 1.00 MB/s · 6초 남음");
        r.total = None;
        assert_eq!(r.status(Some(2048.0), true), "4.00 MB · 2.00 KB/s");
        r.state = State::Paused;
        assert_eq!(r.status(Some(2048.0), true), "4.00 MB · 일시정지");
        r.state = State::Done;
        assert_eq!(r.status(None, true), "4.00 MB · example.com");
        assert_eq!(r.status(None, false), "파일이 없습니다 (옮기거나 지움)");
        r.state = State::Cancelled;
        assert_eq!(r.status(None, true), "취소됨");
        r.state = State::Failed;
        r.reason = "네트워크 오류".into();
        assert_eq!(r.status(None, true), "실패 · 네트워크 오류");
    }

    #[test]
    fn fraction_and_overall() {
        let mut l = List::default();
        let mut a = rec(1, State::Running);
        a.total = Some(100);
        a.received = 50;
        let mut b = rec(2, State::Running);
        b.total = Some(300);
        b.received = 50;
        let mut c = rec(3, State::Running); // unknown size: not counted
        c.received = 999;
        let mut d = rec(4, State::Done);
        d.total = Some(1000);
        l.add(a.clone());
        l.add(b);
        l.add(c);
        l.add(d);
        assert_eq!(a.fraction(), Some(0.5));
        assert_eq!(l.overall(), Some(0.25));
        assert_eq!(l.active(), 3);
        assert_eq!(List::default().overall(), None);
    }

    #[test]
    fn keeps_newest_and_running() {
        let mut l = List::default();
        l.add(rec(1, State::Running));
        for i in 2..=150 {
            l.add(rec(i, State::Done));
        }
        assert_eq!(l.items.len(), KEEP);
        assert_eq!(l.items[0].id, 150);
        assert!(l.get(1).is_some(), "a running download is never dropped");
        assert!(l.get(51).is_none());
        assert_eq!(l.next_id(), 151);
    }

    #[test]
    fn remove_and_clear_leave_running() {
        let mut l = List::default();
        l.add(rec(1, State::Running));
        l.add(rec(2, State::Done));
        l.add(rec(3, State::Failed));
        assert!(!l.remove(1));
        assert!(l.remove(2));
        l.clear_finished();
        assert_eq!(l.items.iter().map(|r| r.id).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn loading_marks_unfinished_as_failed() {
        let mut l = List::default();
        l.add(rec(1, State::Running));
        l.add(rec(2, State::Paused));
        l.add(rec(3, State::Done));
        let json = serde_json::to_string(&l).unwrap();
        let back: List = serde_json::from_str::<List>(&json).unwrap().loaded();
        assert_eq!(back.get(1).unwrap().state, State::Failed);
        assert_eq!(back.get(2).unwrap().reason, "앱이 닫혀 중단됨");
        assert_eq!(back.get(3).unwrap().state, State::Done);
        // a "running" one whose file is complete on disk finished after all
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("done.bin");
        std::fs::write(&f, [1u8; 10]).unwrap();
        let mut l = List::default();
        l.add(Record { id: 5, path: f.to_string_lossy().into(), total: Some(10), state: State::Running, ..Default::default() });
        l.add(Record { id: 6, path: f.to_string_lossy().into(), total: Some(99), state: State::Running, ..Default::default() });
        let back = l.loaded();
        assert_eq!(back.get(5).unwrap().state, State::Done);
        assert_eq!(back.get(6).unwrap().state, State::Failed);
        // old or partial files still load
        let partial: List = serde_json::from_str(r#"{"items":[{"id":7,"path":"a.zip"}]}"#).unwrap();
        assert_eq!(partial.items[0].state, State::Running);
    }

    #[test]
    fn speed_smooths() {
        let mut s = Speed::default();
        s.sample(0.0, 0);
        assert_eq!(s.rate(), None);
        s.sample(0.2, 100); // too soon: ignored
        assert_eq!(s.rate(), None);
        s.sample(1.0, 1000);
        assert_eq!(s.rate(), Some(1000.0));
        s.sample(2.0, 1000); // stalled
        assert_eq!(s.rate(), Some(600.0));
    }
}
