//! Talking to web servers: always with a time limit, and errors that never show an address (it can hold a secret).
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Error};

/// The old kind of address first. Where the new one (IPv6) is switched on but leads nowhere, the time was over before
/// the old one had its turn; browsers try both at once.
#[derive(Debug, Default)]
struct OldFirst(DefaultResolver);

impl Resolver for OldFirst {
    fn resolve(&self, uri: &Uri, config: &Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, Error> {
        let mut all = self.0.resolve(uri, config, timeout)?;
        old_first(&mut all);
        Ok(all)
    }
}

fn old_first(all: &mut ResolvedSocketAddrs) {
    all.sort_by_key(|a| a.is_ipv6());
}

/// Connections with this time limit for a whole request. Redirects are not followed: none of our servers sends one.
#[allow(deprecated)] // ring lacks the newest key exchange, but it builds without cmake
pub fn agent(seconds: u64) -> Agent {
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider())).build();
    let config = Agent::config_builder().timeout_global(Some(Duration::from_secs(seconds))).timeout_connect(Some(Duration::from_secs(seconds.min(15))))
        .http_status_as_error(false).max_redirects(0).tls_config(tls).build();
    Agent::with_parts(config, DefaultConnector::default(), OldFirst::default())
}

pub fn why(e: &Error) -> String {
    match e {
        Error::Timeout(_) => "no answer in time".into(),
        Error::HostNotFound => "the server was not found, is the internet connection on?".into(),
        Error::Io(e) => format!("connection problem: {:?}", e.kind()),
        Error::Tls(e) => format!("no secure connection: {e}"),
        Error::Rustls(e) => format!("no secure connection: {e}"), // a wrong clock, or a program that looks into https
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_kind_of_address_has_its_turn_first() {
        let mut all = OldFirst::default().empty();
        for a in ["[::1]:443", "[::2]:443", "10.0.0.1:443", "10.0.0.2:443"] {
            all.push(a.parse().unwrap());
        }
        old_first(&mut all);
        assert_eq!(all.iter().map(|a| a.to_string()).collect::<Vec<_>>(), ["10.0.0.1:443", "10.0.0.2:443", "[::1]:443", "[::2]:443"]);
    }
}
