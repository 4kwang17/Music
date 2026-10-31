//! Age-restricted videos: YouTube wants a signed-in person, so yt-dlp borrows
//! the login from the browsers on this computer, only for videos that need it.
//! When none has one, the video opens in the browser to sign in there.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

use super::tools::Tools;
use super::ytdlp::CANCELLED;

const AGE: &str = "confirm your age";
/// What the person sees when no browser has a login.
pub const SIGN_IN: &str = "This video is age-restricted. Sign in to YouTube in your browser, then try again.";

/// The browsers to try, and what's been learned about them.
pub struct SignIn {
    browsers: Box<dyn Fn() -> Vec<String> + Send + Sync>,
    open: Box<dyn Fn(&str) + Send + Sync>,
    /// The browser whose login worked, tried first from then on.
    working: Mutex<Option<String>>,
    /// The browser opens once per run of the app, however many videos ask.
    opened: AtomicBool,
}

/// yt-dlp couldn't use a browser's login (the next may do).
fn no_login(error: &str) -> bool {
    error.contains(AGE) || error.to_ascii_lowercase().contains("cookie")
}

impl SignIn {
    pub fn new(browsers: Box<dyn Fn() -> Vec<String> + Send + Sync>, open: Box<dyn Fn(&str) + Send + Sync>) -> Self {
        SignIn { browsers, open, working: Mutex::new(None), opened: AtomicBool::new(false) }
    }

    pub fn system() -> Self {
        SignIn::new(Box::new(installed_browsers), Box::new(open_in_browser))
    }

    /// `run`, and again with a browser's login if YouTube asks for one. `url` is
    /// what opens when no browser has a login.
    pub fn attempt<T>(&self, tools: &Tools, url: &str, mut run: impl FnMut(&Tools) -> Result<T, String>) -> Result<T, String> {
        let first = run(tools);
        if !first.as_ref().err().is_some_and(|error| error.contains(AGE)) {
            return first;
        }
        let working = self.working.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let mut browsers = (self.browsers)();
        if let Some(browser) = working {
            browsers.retain(|other| *other != browser);
            browsers.insert(0, browser);
        }
        for browser in browsers {
            let signed_in = Tools { cookies_from: Some(browser.clone()), ..tools.clone() };
            match run(&signed_in) {
                Ok(done) => {
                    *self.working.lock().unwrap_or_else(PoisonError::into_inner) = Some(browser);
                    return Ok(done);
                }
                Err(error) if error != CANCELLED && no_login(&error) => {}
                Err(error) => return Err(error),
            }
        }
        if !self.opened.swap(true, Ordering::SeqCst) {
            (self.open)(url);
        }
        Err(SIGN_IN.to_string())
    }
}

/// The browsers yt-dlp can read, the person's default first.
fn installed_browsers() -> Vec<String> {
    let mut browsers: Vec<String> = ["firefox", "chrome", "chromium", "brave", "edge", "vivaldi", "opera"]
        .into_iter()
        .map(str::to_string)
        .collect();
    if cfg!(target_os = "macos") {
        browsers.insert(0, "safari".to_string());
    }
    if cfg!(target_os = "linux")
        && let Ok(output) = Command::new("xdg-settings").args(["get", "default-web-browser"]).output()
    {
        let default = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
        if let Some(at) = browsers.iter().position(|browser| default.contains(browser.as_str())) {
            let browser = browsers.remove(at);
            browsers.insert(0, browser);
        }
    }
    browsers
}

fn open_in_browser(url: &str) {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    command.arg(url);
    thread::spawn(move || {
        if let Err(e) = command.status() {
            eprintln!("youtube: couldn't open the browser: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::*;

    const AGE_ERROR: &str = "Sign in to confirm your age. This video may be inappropriate for some users.";

    fn tools() -> Tools {
        Tools { ytdlp: PathBuf::new(), ffmpeg_dir: PathBuf::new(), js_runtime: None, cookies_from: None }
    }

    fn sign_in(opened: &Arc<Mutex<Vec<String>>>) -> SignIn {
        let opened = Arc::clone(opened);
        SignIn::new(
            Box::new(|| vec!["firefox".to_string(), "chrome".to_string()]),
            Box::new(move |url| opened.lock().unwrap().push(url.to_string())),
        )
    }

    /// Runs answering per browser; returns which browsers were tried in order.
    fn attempt(s: &SignIn, answer: impl Fn(Option<&str>) -> Result<(), String>) -> (Result<(), String>, Vec<Option<String>>) {
        let mut tried = Vec::new();
        let result = s.attempt(&tools(), "URL", |tools| {
            tried.push(tools.cookies_from.clone());
            answer(tools.cookies_from.as_deref())
        });
        (result, tried)
    }

    #[test]
    fn no_browser_is_touched_unless_youtube_asks() {
        let opened = Arc::default();
        let s = sign_in(&opened);
        assert_eq!(attempt(&s, |_| Ok(())).1, [None]);
        let (result, tried) = attempt(&s, |_| Err("Video unavailable".into()));
        assert_eq!((result, tried), (Err("Video unavailable".to_string()), vec![None]));
        assert!(opened.lock().unwrap().is_empty());
    }

    #[test]
    fn the_first_browser_with_a_login_is_used_and_remembered() {
        let opened = Arc::default();
        let s = sign_in(&opened);
        let answer = |browser: Option<&str>| match browser {
            Some("chrome") => Ok(()),
            Some(_) => Err("ERROR: could not find firefox cookies database".to_string()),
            None => Err(AGE_ERROR.to_string()),
        };
        let (result, tried) = attempt(&s, answer);
        assert!(result.is_ok());
        assert_eq!(tried, [None, Some("firefox".into()), Some("chrome".into())]);
        assert_eq!(attempt(&s, answer).1, [None, Some("chrome".into())]);
        assert!(opened.lock().unwrap().is_empty());
    }

    #[test]
    fn with_no_login_the_browser_opens_once_and_the_person_is_told() {
        let opened = Arc::default();
        let s = sign_in(&opened);
        for _ in 0..2 {
            let (result, tried) = attempt(&s, |_| Err(AGE_ERROR.to_string()));
            assert_eq!(result, Err(SIGN_IN.to_string()));
            assert_eq!(tried.len(), 3);
        }
        assert_eq!(*opened.lock().unwrap(), ["URL"]);
    }

    #[test]
    fn a_cancel_or_other_failure_with_a_login_stops_at_once() {
        for error in [CANCELLED, "Video unavailable"] {
            let opened = Arc::default();
            let s = sign_in(&opened);
            let (result, tried) = attempt(&s, |browser| Err(if browser.is_none() { AGE_ERROR.to_string() } else { error.to_string() }));
            assert_eq!(result, Err(error.to_string()));
            assert_eq!(tried.len(), 2);
            assert!(opened.lock().unwrap().is_empty());
        }
    }
}
