//! One window at a time: a second launch asks the first to show itself and
//! exits. The first listens on a loopback port named after the app (the same
//! on every system, std only); a handshake tells it apart from anything else
//! that might use that port.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What a launch found.
pub enum Claim {
    /// This is the first: show the window, and listen for later launches.
    First(Listener),
    /// Another is running and was asked to show itself: exit.
    Second,
}

/// The first launch's end: later launches are answered from the moment it claims, and the
/// "show" they ask for waits until the window is up ([`Listener::on_show`]).
pub struct Listener {
    shows: Option<Arc<Shows>>,
}

/// Shows asked for, and what to do for each once the window is up.
/// What to do when a later launch asks the window to show itself.
type Show = Box<dyn Fn() + Send>;

#[derive(Default)]
struct Shows {
    /// Shows asked for before the window was up, and what to do once it is.
    state: Mutex<(usize, Option<Show>)>,
}

impl Shows {
    fn ask(&self) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match &state.1 {
            Some(show) => show(),
            None => state.0 += 1,
        }
    }
}

/// The loopback port for `key`: the same for every launch, in the dynamic range.
fn port(key: &str) -> u16 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in key.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    49152 + (hash % 16384) as u16
}

const ANSWER: &str = "ok";

/// This user's name, so two people on one computer each run their own app.
fn user() -> String {
    ["USER", "USERNAME", "LOGNAME"].iter().find_map(|v| std::env::var(v).ok()).unwrap_or_default()
}

/// Claim the app's single instance under `name`, for the user running it.
pub fn claim(name: &str) -> Claim {
    claim_as(name, &user())
}

/// Claim the single instance under `name` for `user`.
pub fn claim_as(name: &str, user: &str) -> Claim {
    let key = format!("{name}\u{1}{user}");
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port(&key)));
    let hello = format!("{key} show");
    // Twice: a launch started at the same moment may have just taken the port.
    for attempt in 0..3 {
        if asked_first(addr, &hello) {
            return Claim::Second;
        }
        if let Ok(listener) = TcpListener::bind(addr) {
            return Claim::First(Listener { shows: Some(listen(listener, hello)) });
        }
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    // Something else holds the port and isn't the app: run on its own.
    Claim::First(Listener { shows: None })
}

/// Answer later launches from now on, keeping their "show"s for the window.
fn listen(listener: TcpListener, hello: String) -> Arc<Shows> {
    let shows = Arc::new(Shows::default());
    let asked = Arc::clone(&shows);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let mut line = String::new();
            let Ok(reader) = stream.try_clone() else { continue };
            if BufReader::new(reader).read_line(&mut line).is_ok() && line.trim() == hello {
                let _ = writeln!(stream, "{ANSWER}");
                asked.ask();
            }
        }
    });
    shows
}

/// Whether the app is listening at `addr` and agreed to show itself.
fn asked_first(addr: SocketAddr, hello: &str) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    if writeln!(stream, "{hello}").is_err() {
        return false;
    }
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).is_ok() && answer.trim() == ANSWER
}

impl Listener {
    /// Run `show` (on a background thread) for each later launch: at once for those that
    /// already asked, then as they ask.
    pub fn on_show(self, show: impl Fn() + Send + 'static) {
        let Some(shows) = self.shows else { return };
        let mut state = shows.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for _ in 0..std::mem::take(&mut state.0) {
            show();
        }
        state.1 = Some(Box::new(show));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use super::*;

    #[test]
    fn a_second_claim_reaches_the_first() {
        let name = format!("music-app-test-{}", std::process::id());
        let Claim::First(listener) = claim(&name) else { panic!("the first claim is the first") };
        let shown = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&shown);
        listener.on_show(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        assert!(matches!(claim(&name), Claim::Second));
        let start = Instant::now();
        while shown.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(shown.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_stranger_on_the_port_is_not_mistaken_for_the_app() {
        let name = format!("music-app-stranger-{}", std::process::id());
        // Something else holds the port and answers nothing useful.
        let _stranger = TcpListener::bind((Ipv4Addr::LOCALHOST, port(&format!("{name}\u{1}someone")))).unwrap();
        assert!(matches!(claim_as(&name, "someone"), Claim::First(_)), "runs on its own rather than exiting");
    }

    #[test]
    fn another_users_app_is_not_mistaken_for_ours() {
        let name = format!("music-app-users-{}", std::process::id());
        let Claim::First(alice) = claim_as(&name, "alice") else { panic!("alice's first launch") };
        alice.on_show(|| {});
        assert!(matches!(claim_as(&name, "bob"), Claim::First(_)), "bob runs his own app");
        assert!(matches!(claim_as(&name, "alice"), Claim::Second), "alice's second launch finds hers");
    }

    #[test]
    fn a_launch_that_asks_before_the_window_is_up_is_answered_and_shown_later() {
        let name = format!("music-app-early-{}", std::process::id());
        let Claim::First(first) = claim(&name) else { panic!("the first claim is the first") };
        // The second launch asks while the first is still starting (no on_show yet).
        assert!(matches!(claim(&name), Claim::Second), "answered right away");
        let shown = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&shown);
        first.on_show(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let start = Instant::now();
        while shown.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(shown.load(Ordering::SeqCst), 1, "shown once the window is up");
    }

    #[test]
    fn ports_differ_by_name_and_stay_in_the_dynamic_range() {
        let (a, b) = (port("com.musicplayer.desktop.egui"), port("something else"));
        assert_ne!(a, b);
        assert!((49152..=65535).contains(&a) && (49152..=65535).contains(&b));
        assert_eq!(a, port("com.musicplayer.desktop.egui"));
    }
}
