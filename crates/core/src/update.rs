//! Newer versions of this program: what's written about one, and what's said of it.

/// The parts of a version, like 0.1.7.
pub type Version = [u32; 3];

pub fn version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|part| {
        let plain = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| part.parse().ok()).flatten()
    });
    let all = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(all)
}

/// A version there is to get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Of its `quartz.exe`: the SHA-256 and the size.
    pub hash: [u8; 32],
    pub size: usize,
}

/// No version is anywhere near this large.
const LARGEST: usize = 64 << 20;

/// What a release says about itself: a line that's signed, and one with the signature. Gives the release, the bytes that are
/// signed and the signature, which whoever asks has to check.
pub fn read(text: &str) -> Option<(Release, &[u8], [u8; 64])> {
    let mut lines = text.lines();
    let line = lines.next()?;
    let signature = bytes(lines.next()?)?;
    let mut words = line.split(' ');
    let (name, number, hash, size) = (words.next()?, words.next()?, words.next()?, words.next()?);
    let size = size
        .parse()
        .ok()
        .filter(|size| (1..=LARGEST).contains(size))?;
    if name != "quartz" || words.next().is_some() {
        return None;
    }
    version(number)?;
    let release = Release {
        version: number.into(),
        hash: bytes(hash)?,
        size,
    };
    Some((release, line.as_bytes(), signature))
}

/// From two hexadecimal digits for each.
pub fn bytes<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != 2 * N || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut all = [0; N];
    for (at, byte) in all.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * at..2 * at + 2], 16).ok()?;
    }
    Some(all)
}

/// Whether it's worth offering to someone who has `now`: never an older one, nor the one that didn't start here.
pub fn is_news(release: &Release, now: &str, failed: Option<&str>) -> bool {
    version(&release.version) > version(now) && failed != Some(release.version.as_str())
}

/// How far it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Step {
    #[default]
    Offered,
    Getting,
    /// Why it isn't there now.
    Failed(String),
}

/// What the settings say, with whether it's something wrong.
pub fn said(release: &Release, now: &str, step: &Step) -> Vec<(String, bool)> {
    let new = &release.version;
    match step {
        Step::Offered => vec![(format!("Quartz {new} is out. You have {now}."), false)],
        Step::Getting => vec![(format!("Getting Quartz {new}…"), false)],
        Step::Failed(why) => vec![
            (format!("Quartz {new} is out. You have {now}."), false),
            (format!("It couldn't be installed: {why}"), true),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Release {
        Release {
            version: version.into(),
            hash: [0xab; 32],
            size: 4_000_000,
        }
    }

    #[test]
    fn only_newer_ones_are_news() {
        let news = |new: &str, now| is_news(&release(new), now, Some("0.1.12"));
        assert!(news("0.1.10", "0.1.9") && news("0.2.0", "0.1.99") && news("1.0.0", "0.9.9"));
        assert!(!news("0.1.9", "0.1.9") && !news("0.1.9", "0.1.10"));
        // It was tried, and didn't start.
        assert!(!news("0.1.12", "0.1.9") && news("0.1.13", "0.1.9"));
    }

    #[test]
    fn what_is_odd_is_not_a_version() {
        assert_eq!(version("0.1.7"), Some([0, 1, 7]));
        for odd in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "+1.2.3",
            "1..3",
            "1.2.99999999999",
            "../1.2.3",
        ] {
            assert_eq!(version(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_release_is_read_as_a_whole_or_not_at_all() {
        let (hash, signature) = ("ab".repeat(32), "0c".repeat(64));
        let line = format!("quartz 0.1.7 {hash} 4000000");
        for end in ["\n", "\r\n", ""] {
            let text = format!("{line}\n{signature}{end}");
            let read = read(&text).unwrap();
            assert_eq!(read, (release("0.1.7"), line.as_bytes(), [0x0c; 64]));
        }
        for odd in [
            line.clone(),
            format!("{line}\n{}", &signature[2..]),
            format!("{line} more\n{signature}"),
            format!("other 0.1.7 {hash} 5\n{signature}"),
            format!("quartz 0.1.7/.. {hash} 5\n{signature}"),
            format!("quartz 0.1.7 {hash} 0\n{signature}"),
            format!("quartz 0.1.7 {hash} 99999999999\n{signature}"),
            format!("quartz 0.1.7 {}é 5\n{signature}", &hash[2..]),
            "Not Found".into(),
        ] {
            assert_eq!(super::read(&odd), None, "{odd}");
        }
    }
}
