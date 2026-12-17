//! Only explicit HTTP(S) top-level navigations; never dispatch file paths,
//! JavaScript URLs, embedded credentials or custom protocols.
pub fn parse(input: &str) -> Option<url::Url> {
    let s = input.trim();
    if s.is_empty()
        || s.len() > 8192
        || s.chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    let mut url = if s.contains("://") {
        url::Url::parse(s).ok()?
    } else {
        if s.starts_with('/') || s.contains('@') {
            return None;
        }
        let mut u = url::Url::parse(&format!("https://{s}")).ok()?;
        if matches!(u.host_str(), Some("localhost" | "[::1]"))
            || u.host_str()?
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
        {
            // Re-parse so an explicit port 443 on localhost also survives.
            u = url::Url::parse(&format!("http://{s}")).ok()?;
        }
        u
    };
    if !allowed(&url) {
        return None;
    }
    if url.path().is_empty() {
        url.set_path("/")
    }
    Some(url)
}
pub fn allowed(url: &url::Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
}
#[cfg(test)]
mod tests {
    #[test]
    fn local_and_external_web_addresses() {
        for (src, dst) in [
            ("localhost:8787/test", "http://localhost:8787/test"),
            ("[::1]:8080", "http://[::1]:8080/"),
            ("example.test", "https://example.test/"),
            ("127.0.0.1:443", "http://127.0.0.1:443/"),
        ] {
            assert_eq!(super::parse(src).unwrap().as_str(), dst)
        }
        for url in [
            "file:///etc/hosts",
            "data:text/plain,abc",
            "javascript:alert(1)",
            "https://alex:secret@example.test",
            "https://bad host",
            "/tmp/demo",
            "https:\\\\example.test",
            "ssh://remote",
        ] {
            assert!(super::parse(url).is_none(), "{url}")
        }
    }
}
