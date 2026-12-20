//! `gefuel healthcheck`: asks the running server for `/api/v1/health`.
//!
//! The distroless image has no shell and no curl, so the binary checks itself.
//! A bare HTTP/1.0 request over TCP is enough; no HTTP client crate needed.

use std::{net::SocketAddr, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use crate::config::Config;

const TIMEOUT: Duration = Duration::from_secs(3);

pub async fn check(config: &Config) -> Result<(), String> {
    let mut target = config.bind_addr;
    if target.ip().is_unspecified() {
        target.set_ip(if target.is_ipv4() {
            std::net::Ipv4Addr::LOCALHOST.into()
        } else {
            std::net::Ipv6Addr::LOCALHOST.into()
        });
    }
    timeout(TIMEOUT, request(target))
        .await
        .map_err(|_| "timed out".to_owned())?
}

async fn request(target: SocketAddr) -> Result<(), String> {
    let mut stream = TcpStream::connect(target)
        .await
        .map_err(|e| format!("connect: {e}"))?;
    stream
        .write_all(b"GET /api/v1/health HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .map_err(|e| format!("send: {e}"))?;
    let mut buffer = Vec::new();
    stream
        .take(4096)
        .read_to_end(&mut buffer)
        .await
        .map_err(|e| format!("receive: {e}"))?;
    let status_line = buffer.split(|&b| b == b'\r').next().unwrap_or_default();
    if status_line.starts_with(b"HTTP/1.") && status_line.ends_with(b" 200 OK") {
        Ok(())
    } else {
        Err(format!(
            "unexpected answer: {}",
            String::from_utf8_lossy(status_line)
        ))
    }
}
