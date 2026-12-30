//! What the owner can type to say where something is.

use std::path::PathBuf;

/// The path someone gave, which Explorer copies with quotes around it.
pub fn path(given: &str) -> Result<Option<&str>, &'static str> {
    let path = given.trim().trim_matches('"');
    let bytes = path.as_bytes();
    let whole = bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    match (path, whole) {
        ("", _) => Ok(None),
        (_, true) => Ok(Some(path)),
        _ => Err("it has to be a whole path, like C:\\limits.json"),
    }
}

/// Where to ask for something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub host: String,
    pub port: u16,
    pub secure: bool,
    pub path: String,
}

/// Only what nobody on the way can read: https, or this PC.
pub fn address(given: &str) -> Result<Option<Address>, &'static str> {
    const HOW: &str = "it has to start with https://, or http://localhost";
    let given = given.trim();
    if given.is_empty() {
        return Ok(None);
    }
    let lower = given.to_ascii_lowercase();
    let secure = lower.starts_with("https://");
    if !secure && !lower.starts_with("http://") {
        return Err(HOW);
    }
    if !given.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err("it has a letter that can't be in an address");
    }
    let rest = &given[if secure { 8 } else { 7 }..];
    let rest = rest.split('#').next().unwrap_or_default();
    let (host, path) = rest.split_at(rest.find(['/', '?', '\\']).unwrap_or(rest.len()));
    if host.contains('@') {
        return Err("a name and a password can't be in it");
    }
    let (host, port) = match host.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => (host, port.parse().map_err(|_| HOW)?),
        _ => (host, if secure { 443 } else { 80 }),
    };
    let host = host.to_ascii_lowercase();
    if host.is_empty() || !(secure || ["localhost", "127.0.0.1", "[::1]"].contains(&host.as_str()))
    {
        return Err(HOW);
    }
    let slash = if path.starts_with('/') { "" } else { "/" };
    Ok(Some(Address {
        host,
        port,
        secure,
        path: format!("{slash}{path}"),
    }))
}

/// Where something is that's read from there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Address(Address),
    File(PathBuf),
}

/// Several of them, separated by semicolons.
pub fn sources(given: &str) -> Result<Vec<Source>, &'static str> {
    let all = given.split(';').map(str::trim);
    all.filter(|one| !one.is_empty())
        .map(|one| {
            let lower = one.to_ascii_lowercase();
            if lower.contains("://") {
                // How calendars say that they're one.
                let secure = lower
                    .starts_with("webcal://")
                    .then(|| format!("https://{}", &one[9..]));
                let found = address(secure.as_deref().unwrap_or(one))?;
                return found.map(Source::Address).ok_or("it has to be an address");
            }
            let path = PathBuf::from(one);
            if path.is_absolute() {
                Ok(Source::File(path))
            } else {
                Err("it has to start with https:// or be the whole path of a file")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_paths_and_safe_addresses_are_taken() {
        assert_eq!(path("  "), Ok(None));
        assert_eq!(path("\"C:\\a b.json\""), Ok(Some("C:\\a b.json")));
        for wrong in ["a.json", r"\\server\a.json", "C:", "https://a/b"] {
            assert!(path(wrong).is_err(), "{wrong}");
        }
        let there = |host: &str, port, secure, path: &str| {
            Ok(Some(Address {
                host: host.into(),
                port,
                secure,
                path: path.into(),
            }))
        };
        assert_eq!(address(""), Ok(None));
        assert_eq!(
            address("https://Example.com"),
            there("example.com", 443, true, "/")
        );
        assert_eq!(
            address("HTTPS://example.com:8443?a=1#b"),
            there("example.com", 8443, true, "/?a=1")
        );
        assert_eq!(
            address("http://localhost:80/x/y"),
            there("localhost", 80, false, "/x/y")
        );
        assert_eq!(address("http://[::1]:9/"), there("[::1]", 9, false, "/"));
        assert_eq!(address("http://[::1]/"), there("[::1]", 80, false, "/"));
        for wrong in [
            "example.com",
            "http://example.com",
            "http://localhost.example.com",
            "http://localhost@example.com/",
            "https://a:b@example.com",
            "https://",
            "https://example.com:x",
            "ftp://localhost",
            "file:///C:/a",
            "https://a b",
            "http://127.0.0.1.example.com",
            "https://é.com",
            "http://example.com\\@localhost",
        ] {
            assert!(address(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_setting_names_addresses_and_files() {
        let all =
            sources(" webcal://a.example/x.ics?k=1; C:\\My things\\b.ics;; https://c.example/ ")
                .unwrap();
        let [Source::Address(a), Source::File(b), Source::Address(c)] = &all[..] else {
            panic!("{all:?}")
        };
        assert_eq!(
            (a.host.as_str(), a.path.as_str(), a.secure),
            ("a.example", "/x.ics?k=1", true)
        );
        assert_eq!(
            (b.to_str(), c.path.as_str()),
            (Some("C:\\My things\\b.ics"), "/")
        );
        assert_eq!(sources(""), Ok(Vec::new()));
        for bad in ["b.ics", "http://a.example/x.ics", "ftp://a/b", "webcal://"] {
            assert!(sources(bad).is_err(), "{bad}");
        }
    }
}
