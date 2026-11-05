//! Hosting as Settings sees it: turning it on and off, and what to show.

use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use music_core::{Library, TrackId};
use serde::Serialize;
use std::sync::Weak;

use super::{Access, PORTS, Server, Source, address, local_ip};
use crate::backend::{AppState, Backend, loaded_library, lock};
use crate::playlists::playlists_dto;

/// The Settings row: whether hosting is on, where the page is, and its code.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostDto {
    pub on: bool,
    /// The page's address; None while off, or with no network to be found on.
    pub address: Option<String>,
    pub code: Option<String>,
    pub error: Option<String>,
}

/// The app's library and settings, as the web page reads them. The server
/// lives in the backend, so it holds the backend weakly; once that's gone (the
/// app is closing) the page sees an empty library and lets nobody in.
struct AppSource(Weak<Backend>);

impl Source for AppSource {
    fn library(&self) -> Arc<Library> {
        self.0.upgrade().map(|b| loaded_library(&b)).unwrap_or_default()
    }

    fn scanning(&self) -> bool {
        self.0.upgrade().is_some_and(|b| b.scanning.load(Ordering::SeqCst))
    }

    fn playlists(&self) -> Vec<(String, Vec<TrackId>)> {
        let Some(backend) = self.0.upgrade() else { return Vec::new() };
        let playlists = playlists_dto(&backend).playlists;
        let songs = |entries: Vec<crate::playlists::EntryDto>| entries.into_iter().filter_map(|e| e.track_id).collect();
        playlists.into_iter().map(|p| (p.name, songs(p.entries))).collect()
    }

    fn access(&self) -> Access {
        // Made before the server starts; failing that, a new one lets nobody in.
        let access = self.0.upgrade().and_then(|b| lock(&b.settings).host_access.clone());
        access.unwrap_or_else(Access::new)
    }
}

/// Start hosting if Settings has it on (at launch).
pub fn start_if_on(backend: &Backend) {
    let on = lock(&backend.settings).host_on;
    if on {
        apply(backend, true, PORTS, || Arc::new(AppSource(backend.weak())));
    }
}

/// Turn hosting on or off from Settings.
pub fn set_hosting(backend: &Backend, on: bool) -> HostDto {
    apply(backend, on, PORTS, || Arc::new(AppSource(backend.weak())));
    dto(backend)
}

/// Stop serving (the app is closing, or the switch went off); the setting stays as it is.
pub fn stop(state: &AppState) {
    lock(&state.host).take();
}

fn apply(state: &AppState, on: bool, ports: RangeInclusive<u16>, source: impl FnOnce() -> Arc<dyn Source>) {
    {
        let mut settings = lock(&state.settings);
        settings.host_on = on;
        if on && settings.host_access.is_none() {
            settings.host_access = Some(Access::new());
        }
    }
    state.settings_dirty.store(true, Ordering::SeqCst);
    let mut host = lock(&state.host);
    // Stopped first: starting again finds its own port free.
    host.take();
    if on {
        *host = Some(Server::start(source(), ports));
    }
}

/// Replace the code; every device has to enter the new one.
pub fn new_code(state: &AppState) -> HostDto {
    lock(&state.settings).host_access = Some(Access::new());
    state.settings_dirty.store(true, Ordering::SeqCst);
    dto(state)
}

pub fn dto(state: &AppState) -> HostDto {
    dto_at(state, local_ip())
}

fn dto_at(state: &AppState, ip: Option<IpAddr>) -> HostDto {
    let settings = lock(&state.settings);
    let host = lock(&state.host);
    let code = settings.host_access.as_ref().filter(|_| settings.host_on).map(|access| access.code.clone());
    let (address, error) = match host.as_ref() {
        None => (None, None),
        Some(Err(e)) => (None, Some(format!("Couldn't start hosting: {e}"))),
        Some(Ok(server)) => match ip {
            Some(ip) => (Some(address(ip, server.port())), None),
            None => (None, Some("This PC isn't connected to a network".to_string())),
        },
    };
    HostDto { on: settings.host_on, address, code, error }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::test_state;

    struct Empty;

    impl Source for Empty {
        fn library(&self) -> Arc<Library> {
            Arc::new(Library::default())
        }
        fn scanning(&self) -> bool {
            false
        }
        fn playlists(&self) -> Vec<(String, Vec<TrackId>)> {
            Vec::new()
        }
        fn access(&self) -> Access {
            Access::new()
        }
    }

    fn turn(state: &AppState, on: bool) {
        apply(state, on, 0..=0, || Arc::new(Empty));
    }

    const HOME: Option<IpAddr> = Some(IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20)));

    #[test]
    fn off_shows_nothing_and_serves_nothing() {
        let state = test_state(Library::default(), 1);
        let shown = dto_at(&state, HOME);
        assert_eq!(shown, HostDto { on: false, address: None, code: None, error: None });
        assert!(lock(&state.host).is_none());
    }

    #[test]
    fn turning_on_serves_makes_a_code_and_shows_the_address() {
        let state = test_state(Library::default(), 1);
        turn(&state, true);
        let shown = dto_at(&state, HOME);
        assert!(shown.on);
        let port = lock(&state.host).as_ref().unwrap().as_ref().unwrap().port();
        assert_eq!(shown.address, Some(format!("http://192.168.1.20:{port}")));
        assert_eq!(shown.code.unwrap().len(), 6);
        assert!(lock(&state.settings).host_on);
        assert!(state.settings_dirty.load(Ordering::SeqCst));
    }

    #[test]
    fn the_code_outlasts_turning_off_and_on() {
        let state = test_state(Library::default(), 1);
        turn(&state, true);
        let first = dto_at(&state, HOME).code;
        turn(&state, false);
        let off = dto_at(&state, HOME);
        assert_eq!((off.on, off.address, off.code), (false, None, None));
        assert!(lock(&state.host).is_none());
        turn(&state, true);
        assert_eq!(dto_at(&state, HOME).code, first);
    }

    #[test]
    fn a_new_code_replaces_the_old_one_and_its_devices_secret() {
        let state = test_state(Library::default(), 1);
        turn(&state, true);
        let before = lock(&state.settings).host_access.clone().unwrap();
        new_code(&state);
        let after = lock(&state.settings).host_access.clone().unwrap();
        assert_ne!(before.token, after.token);
    }

    #[test]
    fn no_free_port_is_shown_and_stays_on_to_try_at_next_launch() {
        let state = test_state(Library::default(), 1);
        let taken = Server::start(Arc::new(Empty), 0..=0).unwrap();
        let port = taken.port();
        apply(&state, true, port..=port, || Arc::new(Empty));
        let shown = dto_at(&state, HOME);
        assert!(shown.on);
        assert_eq!(shown.address, None);
        assert!(shown.error.unwrap().starts_with("Couldn't start hosting"));
    }

    #[test]
    fn no_network_says_so() {
        let state = test_state(Library::default(), 1);
        turn(&state, true);
        let shown = dto_at(&state, None);
        assert_eq!(shown.address, None);
        assert_eq!(shown.error.as_deref(), Some("This PC isn't connected to a network"));
    }
}
