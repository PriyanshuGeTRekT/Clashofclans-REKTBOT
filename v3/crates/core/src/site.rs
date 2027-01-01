//! The website of the project: downloads, guides, and the panel people watch and control their bots with.

/// With None nothing in the program mentions the website or talks to it.
const ADDRESS: Option<&str> = Some("https://clashrektbot.com");

/// Without a slash at the end. CRB_SITE is for tests with a copy of the website on this computer, or with none when it is empty.
pub fn address() -> Option<String> {
    let set = std::env::var("CRB_SITE").ok();
    if set.as_deref() == Some("") {
        return None;
    }
    set.filter(|a| good(a)).or(ADDRESS.map(String::from)).map(|a| a.trim_end_matches('/').to_string())
}

/// A key and what a bot does never go over an open line.
fn good(a: &str) -> bool {
    let host = |s: &str| s.split(['/', '?', '#']).next().unwrap_or_default().to_string();
    match (a.strip_prefix("https://"), a.strip_prefix("http://")) {
        (Some(r), _) => !host(r).is_empty() && !host(r).contains('@'),
        (_, Some(r)) => matches!(host(r).split(':').next(), Some("localhost" | "127.0.0.1")) && !host(r).contains('@'),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_closed_line() {
        for a in ["https://example.com", "https://example.com/", "http://localhost:4400", "http://127.0.0.1:1/"] {
            assert!(super::good(a), "{a}");
        }
        for a in ["http://example.com", "http://localhost.evil.org", "http://localhost@evil.org", "https://a@evil.org", "ftp://x", "https://", ""] {
            assert!(!super::good(a), "{a}");
        }
    }
}
