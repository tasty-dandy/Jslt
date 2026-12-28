//! Playground JSLT : saisir un template et un document, voir le résultat.
//!
//! ```bash
//! cargo run -p urban-json-playground      # http://127.0.0.1:8000
//! ```
//!
//! Seules les fonctions du cœur sont disponibles : aucun plugin n'est lié à ce
//! programme, un template ne peut donc lire ni fichier, ni base, ni réseau.

mod app;
mod examples;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::ExitCode;
use std::time::Duration;

/// Adresse d'écoute, modifiable par la variable `PLAYGROUND_ADDR`.
const DEFAULT_ADDRESS: &str = "127.0.0.1:8000";

#[tokio::main]
async fn main() -> ExitCode {
    let address = std::env::var("PLAYGROUND_ADDR").unwrap_or_else(|_| DEFAULT_ADDRESS.to_string());
    let outcome = match std::env::args().nth(1).as_deref() {
        None => serve(&address).await,
        Some("--healthcheck") => check_health(&address),
        Some(other) => Err(std::io::Error::other(format!("argument inconnu : {other}"))),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("playground : {error}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(address: &str) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("Playground JSLT : http://{}", listener.local_addr()?);
    axum::serve(listener, app::router()).with_graceful_shutdown(stop_requested()).await
}

/// Attend Ctrl+C, ou le SIGTERM qu'envoie `docker stop`.
async fn stop_requested() {
    #[cfg(unix)]
    if let Ok(mut terminate) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Sonde du conteneur : interroge le serveur qui tourne à côté, sans curl.
fn check_health(address: &str) -> std::io::Result<()> {
    let limit = Some(Duration::from_secs(2));
    let mut stream = TcpStream::connect(address)?;
    stream.set_read_timeout(limit)?;
    stream.set_write_timeout(limit)?;
    stream.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    if response.starts_with("HTTP/1.1 200") { Ok(()) } else { Err(std::io::Error::other("le serveur ne va pas bien")) }
}
