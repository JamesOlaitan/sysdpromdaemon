use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

/// Everything the daemon needs to start, parsed from a TOML file.
#[derive(Debug, Deserialize)]
pub struct Config {
    /// systemd unit names to watch, e.g. ["sshd", "cron"].
    pub services: Vec<String>,

    /// Address the /metrics endpoint binds to. Use 0.0.0.0 to allow remote
    /// scrapers. 127.0.0.1 keeps it local-only.
    #[serde(default = "default_listen_addr")]
    pub listen_addr: String,

    /// How often to poll each service, in seconds.
    #[serde(default = "default_poll_interval_secs")]
    pub poll_interval_secs: u64,
}

fn default_listen_addr() -> String {
    "127.0.0.1:9100".to_string()
}

fn default_poll_interval_secs() -> u64 {
    10
}

impl Config {
    pub fn load(path: &Path) -> Result<Config> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("reading config at {}", path.display()))?;
        let config: Config = toml::from_str(&raw)
            .with_context(|| format!("parsing config at {}", path.display()))?;

        // Allows it to fail loudly if the daemon is configured to watch nothing
        // (rather than being hidden by an empty /metrics page).
        if config.services.is_empty() {
            bail!("config lists no services to watch");
        }

        Ok(config)
    }

    pub fn poll_interval(&self) -> Duration {
        Duration::from_secs(self.poll_interval_secs)
    }
}
