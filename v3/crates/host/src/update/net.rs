//! The downloads: only from GitHub, our own website (and adb from Google), only over https, and nothing about the user or the computer is sent.
use serde_json::Value;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const MOST_REDIRECTS: usize = 6;
const MOST_TEXT: u64 = 8 * 1024 * 1024;

pub struct Net(ureq::Agent);

/// (is it https, the name of the host)
fn parts(url: &str) -> Option<(bool, String)> {
    let u: ureq::http::Uri = url.parse().ok()?;
    let secure = match u.scheme_str()? {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    // a name with an @ in front of it is a trick
    let whole = u.authority()?;
    (!whole.as_str().contains('@')).then(|| (secure, whole.host().trim_matches(['[', ']']).to_lowercase()))
}

fn allowed(url: &str, tests: &[String]) -> bool {
    let Some((secure, host)) = parts(url) else { return false };
    if secure && (matches!(host.as_str(), "github.com" | "api.github.com" | "codeload.github.com") || host.ends_with(".githubusercontent.com")) {
        return true;
    }
    // what comes from there is checked against the checksum GitHub gives
    if core3::site::address().is_some_and(|s| url.starts_with(&format!("{s}/files/"))) {
        return true;
    }
    if url.starts_with(super::super::tools::PLACE) {
        return true;
    }
    tests.contains(&host) && (secure || matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1"))
}

/// Hosts of the addresses that are set for a test.
fn test_hosts() -> Vec<String> {
    ["CRB_UPDATE_URL", "CRB_UPDATE_API"].iter().filter_map(|v| Some(parts(&std::env::var(v).ok()?)?.1)).collect()
}

impl Net {
    pub fn new(version: &str) -> Net {
        // ring is easier to build than the default, and GitHub speaks its algorithms
        #[allow(deprecated)]
        let crypto = Arc::new(rustls::crypto::ring::default_provider());
        // the certificates the system trusts, so a virus scanner that looks into https does not stop updates
        let tls = TlsConfig::builder().provider(TlsProvider::Rustls).root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(crypto).build();
        let second = |n| Some(Duration::from_secs(n));
        Net(ureq::Agent::config_builder().tls_config(tls).user_agent(format!("ClashRektBot/{version}")).http_status_as_error(false).max_redirects(0)
            .timeout_connect(second(10)).timeout_recv_response(second(30)).timeout_per_read(second(60)).build().into())
    }

    fn get(&self, url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
        let (tests, mut url) = (test_hosts(), url.to_string());
        for _ in 0..=MOST_REDIRECTS {
            if !allowed(&url, &tests) {
                return Err(format!("not downloading from {}: only GitHub is allowed", parts(&url).map_or("there".into(), |p| p.1)));
            }
            let r = self.0.get(&url).call().map_err(|e| format!("GitHub could not be reached ({e}): is the internet connected?"))?;
            let next = r.headers().get("location").and_then(|l| l.to_str().ok()).filter(|_| r.status().is_redirection());
            match next {
                Some(l) if l.starts_with('/') && !l.starts_with("//") => {
                    let end = url.find("://").and_then(|s| url[s + 3..].find('/').map(|e| s + 3 + e)).unwrap_or(url.len());
                    url = format!("{}{l}", &url[..end]);
                }
                Some(l) => url = l.to_string(),
                None => return Ok(r),
            }
        }
        Err("GitHub sent the download round in circles".into())
    }

    /// The JSON at an address. None when there is nothing (404) or something else.
    pub fn json(&self, url: &str) -> Result<Option<Value>, String> {
        let r = self.get(url)?;
        match r.status().as_u16() {
            200 => {
                let mut t = vec![];
                r.into_body().into_reader().take(MOST_TEXT).read_to_end(&mut t).map_err(|e| format!("the answer of GitHub stopped: {e}"))?;
                Ok(serde_json::from_slice(&t).ok())
            }
            404 => Ok(None),
            403 | 429 => Err("GitHub is limiting requests from this connection: try again in an hour".into()),
            n => Err(format!("GitHub answered with error {n}")),
        }
    }

    pub fn open(&self, url: &str) -> Result<impl Read, String> {
        let r = self.get(url)?;
        match r.status().as_u16() {
            200 => Ok(r.into_body().into_reader()),
            n => Err(format!("the download failed (error {n})")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_github() {
        let ok = |u| allowed(u, &["127.0.0.1".into(), "example.com".into()]);
        for good in ["https://github.com/a/b", "https://objects.githubusercontent.com/x?y=1", "http://127.0.0.1:99/x", "https://example.com/x",
            "https://dl.google.com/android/repository/platform-tools-latest-darwin.zip"] {
            assert!(ok(good), "{good}");
        }
        for bad in ["http://github.com/a", "https://github.com.evil.org/a", "https://evilgithubusercontent.com/", "https://github.com@evil.org/", "http://example.com/x",
            "file:///c:/x", "http://localhost/x", "https://dl.google.com/other.zip", "http://dl.google.com/android/repository/platform-tools-latest-darwin.zip", "github.com/a", ""] {
            assert!(!ok(bad), "{bad}");
        }
    }
}
