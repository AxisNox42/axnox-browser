//! One running browser per data folder. A second start hands its URLs to the running one
//! over a Unix socket in the data folder and exits.
//!
//! Same rules as on Windows (`../single.rs`): the main browser holds a lock for its whole life,
//! so a start that comes while another one is still starting or closing waits for it; and links
//! only count as taken once the browser answers that they are open.
use std::fs::{File, TryLockError};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Tells the waiting start that its links are open.
pub type Done = mpsc::Sender<()>;

/// How long a start waits for another browser on the same data folder that is still starting
/// or closing.
const WAIT_OTHER: Duration = Duration::from_secs(20);

/// Ends what a start sends (it keeps the socket open for the answer).
const END: u8 = 0;

/// A busy browser that hasn't opened the links by then still will: answer anyway, or the start
/// would open them a second time.
const ANSWER_LIMIT: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(10) };

fn sock(data: &Path) -> PathBuf {
    data.join("browser.sock")
}

/// The main browser's lock file: the system lets go of the lock when the process ends, also
/// after a crash.
fn lock_file(data: &Path) -> std::io::Result<File> {
    std::fs::create_dir_all(data)?;
    File::options().create(true).truncate(false).write(true).open(data.join("browser.lock"))
}

/// Hands `urls` to the browser already running on `data` (waiting for one that is starting or
/// closing). True: it took them, so exit. False: this is the main browser now.
pub fn claim(data: &Path, urls: &[String]) -> bool {
    let (taken, lock) = claim_within(data, urls, WAIT_OTHER);
    std::mem::forget(lock); // owned until this process exits
    taken
}

fn claim_within(data: &Path, urls: &[String], wait: Duration) -> (bool, Option<File>) {
    if hand_off(data, urls) {
        return (true, None);
    }
    let Ok(f) = lock_file(data) else { return (false, None) };
    let end = Instant::now() + wait;
    let mut waited = false;
    loop {
        match f.try_lock() {
            Ok(()) => {
                if waited {
                    crate::log::line("single instance: the other one has exited");
                }
                return (false, Some(f));
            }
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(_)) => return (false, None), // no locks on this disk
        }
        if !waited {
            crate::log::line("single instance: another start is still running, waiting");
            waited = true;
        }
        if Instant::now() >= end {
            crate::log::line("single instance: gave up waiting");
            return (false, None);
        }
        std::thread::sleep(Duration::from_millis(200));
        if hand_off(data, urls) {
            return (true, None);
        }
    }
}

/// Sends `urls` to a browser already running on `data`. True: it opened them, so exit.
fn hand_off(data: &Path, urls: &[String]) -> bool {
    let Ok(mut s) = UnixStream::connect(sock(data)) else { return false };
    // the answer, or the end of the socket when the browser closes without opening them
    let _ = s.set_read_timeout(Some(ANSWER_LIMIT + Duration::from_secs(2)));
    // "\n" alone = just show the window
    let mut msg = format!("{}\n", urls.join("\n")).into_bytes();
    msg.push(END);
    s.write_all(&msg).is_ok() && matches!(s.read(&mut [0u8; 1]), Ok(1))
}

/// Listens for later starts. `on_urls` runs on a worker thread with what they sent; it sends on
/// `Done` once the links are really open, and drops it when they can't be (the browser is closing).
pub fn listen(data: &Path, on_urls: impl Fn(Vec<String>, Done) + Send + Sync + Clone + 'static) {
    let path = sock(data);
    let _ = std::fs::remove_file(&path); // left over from the last run: nobody answers on it
    let Ok(l) = UnixListener::bind(&path) else {
        crate::log::line("single instance: could not open the socket");
        return;
    };
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            // on another thread: the answer may take a while
            let cb = on_urls.clone();
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = BufReader::new(Read::take(&mut s, 256 * 1024)).read_until(END, &mut buf);
                if buf.last() == Some(&END) {
                    buf.pop();
                }
                let urls: Vec<String> =
                    String::from_utf8_lossy(&buf).lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
                let (done, opened) = mpsc::channel();
                cb(urls, done);
                if opened.recv_timeout(ANSWER_LIMIT) != Err(mpsc::RecvTimeoutError::Disconnected) {
                    let _ = s.write_all(b"k");
                }
            });
        }
    });
}

/// A command-line argument as something a tab can open: an existing file becomes a
/// file:// URL; anything else is passed on as typed.
pub fn to_url(arg: &str) -> String {
    let p = Path::new(arg);
    if p.is_absolute() && p.exists() {
        if let Ok(u) = url::Url::from_file_path(p) {
            return u.to_string();
        }
    }
    arg.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder of its own per test (short: a socket path has a limit of about 100 bytes).
    fn data(name: &str) -> PathBuf {
        let d = PathBuf::from(format!("/tmp/lutra-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn urls(u: &[&str]) -> Vec<String> {
        u.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn links_that_were_opened_are_handed_over() {
        let d = data("opened");
        let (tx, rx) = mpsc::channel();
        listen(&d, move |u, done| {
            tx.send(u).unwrap();
            let _ = done.send(());
        });
        assert!(hand_off(&d, &urls(&["https://a.example/", "https://b.example/"])));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), urls(&["https://a.example/", "https://b.example/"]));
        assert!(hand_off(&d, &[]), "no link = just show the window");
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_closing_browser_does_not_swallow_the_link() {
        let d = data("closing");
        listen(&d, |_, done| drop(done));
        assert!(!hand_off(&d, &urls(&["https://a.example/"])));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The first start becomes the main browser, also with a dead socket left by a crash.
    #[test]
    fn the_first_start_is_the_main_browser() {
        let d = data("first");
        drop(UnixListener::bind(sock(&d)).unwrap());
        let (taken, lock) = claim_within(&d, &[], Duration::ZERO);
        assert!(!taken && lock.is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_start_waits_for_one_that_is_still_starting() {
        let d = data("starting");
        let main = claim_within(&d, &[], Duration::ZERO).1.unwrap();
        let (tx, rx) = mpsc::channel();
        let d2 = d.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            listen(&d2, move |u, done| {
                tx.send(u).unwrap();
                let _ = done.send(());
            });
        });
        assert!(claim_within(&d, &urls(&["https://a.example/"]), Duration::from_secs(10)).0);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), urls(&["https://a.example/"]));
        drop(main);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_start_takes_over_from_one_that_closes() {
        let d = data("over");
        let main = claim_within(&d, &[], Duration::ZERO).1.unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            drop(main);
        });
        let (taken, lock) = claim_within(&d, &urls(&["https://a.example/"]), Duration::from_secs(10));
        assert!(!taken && lock.is_some());
        let _ = std::fs::remove_dir_all(&d);
    }
}
