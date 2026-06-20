use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};

use crate::service::{lock, SharedStatuses};
use crate::{log, metrics};

/// Serves HTTP until `shutdown` is set. Accept is non-blocking so the loop can
/// notice the shutdown flag instead of parking forever on a quiet socket.
pub fn run_server(
    listener: TcpListener,
    statuses: SharedStatuses,
    shutdown: Arc<AtomicBool>,
) -> Result<()> {
    listener
        .set_nonblocking(true)
        .context("switching listener to non-blocking")?;

    while !shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                if let Err(err) = handle_connection(stream, &statuses) {
                    log::event("warn", &format!("event=request_failed error={err:#}"));
                }
            }
            Err(ref err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(200));
            }
            Err(err) => {
                log::event("warn", &format!("event=accept_failed error={err}"));
            }
        }
    }

    Ok(())
}

fn handle_connection(mut stream: TcpStream, statuses: &SharedStatuses) -> Result<()> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .context("setting read timeout")?;

    let request_line = read_request_line(&mut stream)?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let (status, content_type, body) = route(method, path, statuses);

    let response = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .context("writing response")?;
    stream.flush().context("flushing response")?;
    Ok(())
}

fn route(
    method: &str,
    path: &str,
    statuses: &SharedStatuses,
) -> (&'static str, &'static str, String) {
    if method != "GET" {
        return (
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            "only GET is supported\n".to_string(),
        );
    }

    match path {
        "/metrics" => (
            "200 OK",
            "text/plain; version=0.0.4; charset=utf-8",
            metrics::render(&lock(statuses)),
        ),
        "/" => (
            "200 OK",
            "text/plain; charset=utf-8",
            "sysdpromdaemon: metrics live at /metrics\n".to_string(),
        ),
        _ => (
            "404 Not Found",
            "text/plain; charset=utf-8",
            "not found\n".to_string(),
        ),
    }
}

/// Reads just the request line (the first CRLF-terminated line). A Prometheus
/// scrape is a small bodyless GET, so a single read is enough.
fn read_request_line(stream: &mut TcpStream) -> Result<String> {
    let mut buffer = [0u8; 1024];
    let read = stream.read(&mut buffer).context("reading request")?;
    let text = String::from_utf8_lossy(&buffer[..read]);
    Ok(text.lines().next().unwrap_or("").to_string())
}
