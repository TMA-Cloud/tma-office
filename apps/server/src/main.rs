//! `tma-office` serves the built pages on port 3200. TMA Cloud passes `/office/` on to it, so
//! browsers never reach it themselves, and it holds no file, account or key.

mod pages;

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

/// TMA Cloud and its compose file name the same port; changing it takes a change in both.
const PORT: u16 = 3200;
const IMAGE_PAGES: &str = "/app/pages";

#[tokio::main]
async fn main() -> ExitCode {
    let result = match std::env::args().nth(1).as_deref() {
        None => serve().await,
        Some("healthcheck") => healthcheck(),
        Some("--version") => {
            println!("tma-office {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some(_) => Err("usage: tma-office [healthcheck | --version]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// The image's pages, or in a checkout the ones `cargo xtask pages` built.
fn folder() -> PathBuf {
    let image = PathBuf::from(IMAGE_PAGES);
    if image.is_dir() { image } else { PathBuf::from("dist") }
}

async fn serve() -> Result<(), String> {
    let folder = folder();
    if !folder.join("office").is_dir() {
        return Err(format!("No pages in {}. Build them with `cargo xtask pages`.", folder.display()));
    }
    // In the image every address, since TMA Cloud is another container; elsewhere this computer only.
    let address = if folder.starts_with(IMAGE_PAGES) { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
    let listener = tokio::net::TcpListener::bind((address, PORT))
        .await
        .map_err(|e| format!("Can't listen on port {PORT}: {e}"))?;
    println!("tma-office {} on port {PORT}", env!("CARGO_PKG_VERSION"));
    axum::serve(listener, pages::router(folder)).with_graceful_shutdown(stopped()).await.map_err(|e| e.to_string())
}

/// Docker stops a container with SIGTERM, which a container's first process has to ask for.
async fn stopped() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
        return;
    }
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// The image has no shell or curl, so its health check is this.
fn healthcheck() -> Result<(), String> {
    let ask = || -> std::io::Result<String> {
        let wait = Duration::from_secs(3);
        let mut stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)), wait)?;
        stream.set_read_timeout(Some(wait))?;
        stream.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer)
    };
    match ask() {
        Ok(answer) if answer.starts_with("HTTP/1.1 200") => Ok(()),
        Ok(answer) => Err(format!("unhealthy: {}", answer.lines().next().unwrap_or("no answer"))),
        Err(e) => Err(format!("unhealthy: {e}")),
    }
}
