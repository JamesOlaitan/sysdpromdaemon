mod config;
mod http;
mod log;
mod metrics;
mod service;

use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result};

use config::Config;
use service::{ServiceStatus, SharedStatuses};

fn main() -> Result<()> {
    let config_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "config.toml".to_string());
    let config = Config::load(Path::new(&config_path))?;

    let statuses: SharedStatuses = Arc::new(Mutex::new(
        config
            .services
            .iter()
            .cloned()
            .map(ServiceStatus::new)
            .collect(),
    ));

    // Bind here so a failure (port in use, bad address) exits with a clear
    // message instead of dying inside a worker thread.
    let listener = TcpListener::bind(&config.listen_addr)
        .with_context(|| format!("binding metrics endpoint to {}", config.listen_addr))?;

    let shutdown = Arc::new(AtomicBool::new(false));
    // SIGINT too, so Ctrl-C during a foreground run shuts down just as cleanly.
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        signal_hook::flag::register(signal, Arc::clone(&shutdown))
            .with_context(|| format!("registering handler for signal {signal}"))?;
    }

    log::event(
        "info",
        &format!(
            "event=startup listen_addr={} services={} poll_interval_secs={}",
            config.listen_addr,
            config.services.len(),
            config.poll_interval_secs,
        ),
    );

    let poll_handle = {
        let statuses = Arc::clone(&statuses);
        let shutdown = Arc::clone(&shutdown);
        let interval = config.poll_interval();
        thread::spawn(move || service::run_poll_loop(statuses, interval, shutdown))
    };

    let server_handle = {
        let statuses = Arc::clone(&statuses);
        let shutdown = Arc::clone(&shutdown);
        thread::spawn(move || http::run_server(listener, statuses, shutdown))
    };

    // Both threads watch the shutdown flag. once a signal sets it, they wind down
    // on their own and these joins return.
    let _ = poll_handle.join();
    let server_result = server_handle.join();

    log::event("info", "event=shutdown");

    match server_result {
        Ok(result) => result, // propagate a real server error as the exit code
        Err(_) => Ok(()),     // server thread panicked. we're shutting down anyway
    }
}
