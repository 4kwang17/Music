//! The web page for phones on the home network.

use crate::backend::{self, Backend};
use crate::host::control::{self, HostDto};

impl Backend {
    /// Where the web page for phones is, as of now (the network can change).
    pub fn get_host(&self) -> Result<HostDto, String> {
        Ok(control::dto(self))
    }

    /// Serve the web page for phones, or stop. Saved at once.
    pub fn set_hosting(&self, on: bool) -> Result<HostDto, String> {
        let host = control::set_hosting(self, on);
        backend::save_settings_now(self).map_err(|_| "Couldn't save the hosting setting".to_string())?;
        Ok(host)
    }

    /// Replace the web page's code, signing every device out. Saved at once.
    pub fn new_host_code(&self) -> Result<HostDto, String> {
        let host = control::new_code(self);
        backend::save_settings_now(self).map_err(|_| "Couldn't save the new code".to_string())?;
        Ok(host)
    }
}
