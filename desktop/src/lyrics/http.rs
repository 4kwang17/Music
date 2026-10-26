//! What the lyrics services' clients share: a second between requests, one
//! retry when the service is busy, and how the app introduces itself.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use super::lrclib::{Clock, LookupError};

/// The services ask for at most a request a second or so; each client keeps to it.
const MIN_INTERVAL: Duration = Duration::from_millis(1000);
const TIMEOUT: Duration = Duration::from_secs(15);
/// A service answers "busy, retry in a moment" now and then.
const BUSY_RETRY: Duration = Duration::from_secs(2);

/// How the app introduces itself to the lyrics services.
pub fn user_agent() -> String {
    format!("Music Player/{} (personal music player)", env!("CARGO_PKG_VERSION"))
}

/// GET requests to one service; every request waits until a second after the previous one.
pub struct Http {
    base: String,
    agent: ureq::Agent,
    headers: Vec<(&'static str, String)>,
    clock: Arc<dyn Clock>,
    last_request_ms: Mutex<Option<u64>>,
}

impl Http {
    pub fn new(base_url: &str, clock: Arc<dyn Clock>, headers: Vec<(&'static str, String)>) -> Http {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .user_agent(user_agent())
            .build()
            .into();
        Http { base: base_url.trim_end_matches('/').to_string(), agent, headers, clock, last_request_ms: Mutex::new(None) }
    }

    /// A request; a "busy" answer (503, 429) is tried once more after a short wait.
    pub fn request(&self, path: &str, query: &[(&str, String)]) -> Result<(u16, String), LookupError> {
        let answer = self.send(path, query)?;
        if matches!(answer.0, 429 | 503) {
            self.clock.sleep(BUSY_RETRY);
            return self.send(path, query);
        }
        Ok(answer)
    }

    fn send(&self, path: &str, query: &[(&str, String)]) -> Result<(u16, String), LookupError> {
        {
            let mut last = self.last_request_ms.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(previous) = *last {
                let ready = previous + MIN_INTERVAL.as_millis() as u64;
                let now = self.clock.now_ms();
                if now < ready {
                    self.clock.sleep(Duration::from_millis(ready - now));
                }
            }
            *last = Some(self.clock.now_ms());
        }
        let mut request = self.agent.get(format!("{}{path}", self.base));
        for (key, value) in query {
            request = request.query(*key, value);
        }
        for (name, value) in &self.headers {
            request = request.header(*name, value);
        }
        let mut response = request.call().map_err(|e| LookupError::Network(e.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| LookupError::Network(e.to_string()))?;
        Ok((status, body))
    }
}
