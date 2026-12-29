//! Talking to web servers: always with a time limit, and errors that never show an address (it can hold a secret).
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Error};

/// Connections with this time limit for a whole request. Redirects are not followed: none of our servers sends one.
#[allow(deprecated)] // ring lacks the newest key exchange, but it builds without cmake
pub fn agent(seconds: u64) -> Agent {
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider())).build();
    Agent::config_builder().timeout_global(Some(Duration::from_secs(seconds))).timeout_connect(Some(Duration::from_secs(seconds.min(15))))
        .http_status_as_error(false).max_redirects(0).tls_config(tls).build().new_agent()
}

pub fn why(e: &Error) -> String {
    match e {
        Error::Timeout(_) => "no answer in time".into(),
        Error::HostNotFound => "the server was not found, is the internet connection on?".into(),
        Error::Io(e) => format!("connection problem: {:?}", e.kind()),
        Error::Tls(_) | Error::Rustls(_) => "no secure connection".into(),
        Error::BadUri(_) | Error::Http(_) => "the address is not valid".into(),
        _ => "no connection".into(),
    }
}

/// The status and the JSON of an answer (null when it is something else), at most `limit` bytes.
pub fn json(answer: Result<ureq::http::Response<ureq::Body>, Error>, limit: u64) -> Result<(u16, Value), String> {
    let mut r = answer.map_err(|e| why(&e))?;
    let body = r.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| why(&e))?;
    Ok((r.status().as_u16(), serde_json::from_slice(&body).unwrap_or_default()))
}
