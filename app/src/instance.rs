//! One window at a time: a second launch asks the first to show itself and
//! exits. The first listens on a loopback port named after the app (the same
//! on every system, std only); a handshake tells it apart from anything else
//! that might use that port.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

/// What a launch found.
pub enum Claim {
    /// This is the first: show the window, and listen for later launches.
    First(Listener),
    /// Another is running and was asked to show itself: exit.
    Second,
}

pub struct Listener {
    listener: Option<TcpListener>,
    hello: String,
}

/// The loopback port for `name`: the same for every launch, in the dynamic range.
fn port(name: &str) -> u16 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    49152 + (hash % 16384) as u16
}

/// What a later launch says, and what the first answers.
fn hello(name: &str) -> String {
    format!("{name} show")
}
const ANSWER: &str = "ok";

/// Claim the app's single instance under `name`.
pub fn claim(name: &str) -> Claim {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port(name)));
    if asked_first(addr, &hello(name)) {
        return Claim::Second;
    }
    // Nobody answered as the app: be the first. If something else holds the port, run all the same.
    Claim::First(Listener { listener: TcpListener::bind(addr).ok(), hello: hello(name) })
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
    /// Run `show` (on a background thread) each time a later launch asks.
    pub fn on_show(self, show: impl Fn() + Send + 'static) {
        let Some(listener) = self.listener else { return };
        let hello = self.hello;
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let mut line = String::new();
                let Ok(reader) = stream.try_clone() else { continue };
                if BufReader::new(reader).read_line(&mut line).is_ok() && line.trim() == hello {
                    let _ = writeln!(stream, "{ANSWER}");
                    show();
                }
            }
        });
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
        let _stranger = TcpListener::bind((Ipv4Addr::LOCALHOST, port(&name))).unwrap();
        assert!(matches!(claim(&name), Claim::First(_)), "runs on its own rather than exiting");
    }

    #[test]
    fn ports_differ_by_name_and_stay_in_the_dynamic_range() {
        let (a, b) = (port("com.musicplayer.desktop.egui"), port("something else"));
        assert_ne!(a, b);
        assert!((49152..=65535).contains(&a) && (49152..=65535).contains(&b));
        assert_eq!(a, port("com.musicplayer.desktop.egui"));
    }
}
