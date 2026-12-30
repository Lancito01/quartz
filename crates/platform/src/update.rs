//! Looks for newer versions of this program on GitHub, and gets them. Nothing counts that isn't signed with our key, whoever
//! it comes from.

use crate::http::{Host, fetch};
use quartz_core::update::{Release, bytes, is_news, read};
use std::{
    path::PathBuf,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::Duration,
};
use windows::Win32::Security::Cryptography::*;

/// The public half of the key that releases are signed with, as X and Y on the curve P-256.
const KEY: &str = "75932e046eba50a5c3a51641dc7ac2a2fab5347581f830a18cb588a517ee8d5c25c697853eb5f2a24eb0f4a9ce93136fe92e56795f319fc091d5881ed9866551";
const PLACE: &str = "/Lancito01/quartz/releases";
/// Not at once, as there's enough to do when Windows starts.
const FIRST: Duration = Duration::from_secs(30);
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// After one that failed, as without a network.
const AGAIN: Duration = Duration::from_secs(60 * 60);

type Outcome<T> = std::result::Result<T, String>;

fn key() -> Option<[u8; 64]> {
    // So that tests can sign with one of their own. A program that's released only knows ours.
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("QUARTZ_UPDATE_KEY") {
        return bytes(&key);
    }
    bytes(KEY)
}

/// Tests have a stand-in on this PC.
fn stand_in() -> Option<u16> {
    std::env::var("QUARTZ_UPDATE_PORT").ok()?.parse().ok()
}

fn ask(path: &str, most: usize) -> Outcome<Vec<u8>> {
    let host = match stand_in() {
        Some(port) => Host {
            name: "127.0.0.1".into(),
            port,
            secure: false,
            strict: false,
        },
        None => Host::of("github.com"),
    };
    let path = format!("{PLACE}{path}");
    match fetch(&host, &path, most).map_err(|error| error.message())? {
        (200, body) => Ok(body),
        (status, _) => Err(format!("GitHub answered {status}")),
    }
}

/// Whether this was signed with the private half of the key.
fn is_signed(key: &[u8; 64], data: &[u8], signature: &[u8; 64]) -> bool {
    let mut blob = BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes().to_vec();
    blob.extend(32u32.to_le_bytes());
    blob.extend(key);
    let hash = sha256(data);
    unsafe {
        let mut handle = BCRYPT_KEY_HANDLE::default();
        let taken = BCryptImportKeyPair(
            BCRYPT_ECDSA_P256_ALG_HANDLE,
            None,
            BCRYPT_ECCPUBLIC_BLOB,
            &mut handle,
            &blob,
            0,
        );
        if taken.is_err() {
            return false;
        }
        let good = BCryptVerifySignature(handle, None, &hash, signature, BCRYPT_FLAGS(0)).is_ok();
        _ = BCryptDestroyKey(handle);
        good
    }
}

/// All zeros if it can't be worked out, which nothing has.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hash = [0; 32];
    _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) };
    hash
}

fn newest() -> Outcome<Release> {
    let text = ask("/latest/download/update.txt", 4096)?;
    let text = String::from_utf8(text).map_err(|_| "it isn't text")?;
    let (release, line, signature) = read(&text).ok_or("it can't be read")?;
    let key = key().ok_or("there's no key to check it with")?;
    if !is_signed(&key, line, &signature) {
        return Err("it isn't signed by us".into());
    }
    Ok(release)
}

/// Looks once a day for as long as it's there.
pub struct Lookout(#[expect(dead_code, reason = "its end is what stops the thread")] Sender<()>);

impl Lookout {
    /// Calls `found` with a version that's newer than `now`, unless it's the one that `failed`.
    pub fn start(
        now: &'static str,
        failed: Option<String>,
        found: impl Fn(Release) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let run = move || {
            let mut wait = if stand_in().is_some() {
                Duration::ZERO
            } else {
                FIRST
            };
            let mut silent = false;
            while rx.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
                wait = match newest() {
                    Ok(release) => {
                        silent = false;
                        if is_news(&release, now, failed.as_deref()) {
                            found(release);
                        }
                        EVERY
                    }
                    Err(error) => {
                        // Once is enough while there's no network.
                        if !std::mem::replace(&mut silent, true) {
                            log(format!("updates: {error}"));
                        }
                        AGAIN
                    }
                };
            }
        };
        _ = std::thread::Builder::new()
            .name("updates".into())
            .stack_size(256 << 10)
            .spawn(run);
        Self(tx)
    }
}

/// Gets the program of this version and writes it to `to`, if it's the one that was signed.
pub fn get(release: &Release, to: PathBuf, done: impl FnOnce(Outcome<PathBuf>) + Send + 'static) {
    let release = release.clone();
    let run = move || {
        let path = format!("/download/v{}/quartz.exe", release.version);
        let program = ask(&path, release.size + 1)?;
        if program.len() != release.size || sha256(&program) != release.hash {
            return Err("what came isn't what was signed".into());
        }
        std::fs::write(&to, program).map_err(|error| error.to_string())?;
        Ok(to)
    };
    // One that can't start leaves things as they are, and `done` is never called: there's no memory for anything then.
    _ = std::thread::Builder::new()
        .name("update".into())
        .spawn(move || done(run()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_as_everyone_else_has_them() {
        let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(Some(sha256(b"abc")), bytes(known));
    }

    /// From RFC 6979, A.2.5: the key, and what it signed as `sample` with SHA-256.
    #[test]
    fn only_what_was_signed_with_the_key_counts() {
        let key = bytes(
            "60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb67903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299",
        )
        .unwrap();
        let signature: [u8; 64] = bytes(
            "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8",
        )
        .unwrap();
        assert!(is_signed(&key, b"sample", &signature));
        assert!(!is_signed(&key, b"samples", &signature));
        let mut other = signature;
        other[40] ^= 1;
        assert!(!is_signed(&key, b"sample", &other));
        assert!(!is_signed(&super::key().unwrap(), b"sample", &signature));
        assert!(!is_signed(&[0; 64], b"sample", &signature));
    }
}
