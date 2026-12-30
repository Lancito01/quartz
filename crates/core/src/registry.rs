//! Which names can be on the bar besides Quartz's own: the widgets that are built in, those the owner has dropped in, and
//! those that are gone but still named in the file, which keep their place.

use crate::widget::{self, Spec};
use std::sync::{
    LazyLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard,
    atomic::{AtomicU32, Ordering},
};

pub struct Entry {
    pub name: &'static str,
    /// `None` while nothing provides it.
    pub spec: Option<&'static Spec>,
}

static ENTRIES: LazyLock<RwLock<Vec<Entry>>> = LazyLock::new(|| {
    let built_in = widget::ALL.iter().map(|spec| Entry {
        name: spec.name,
        spec: Some(spec),
    });
    RwLock::new(built_in.collect())
});

static CHANGES: AtomicU32 = AtomicU32::new(0);

fn read() -> RwLockReadGuard<'static, Vec<Entry>> {
    ENTRIES.read().unwrap_or_else(PoisonError::into_inner)
}

fn write() -> RwLockWriteGuard<'static, Vec<Entry>> {
    ENTRIES.write().unwrap_or_else(PoisonError::into_inner)
}

/// Goes up whenever another set of widgets is there.
pub fn changes() -> u32 {
    CHANGES.load(Ordering::Acquire)
}

pub fn len() -> usize {
    read().len()
}

pub fn name(at: usize) -> &'static str {
    read()[at].name
}

pub fn spec(at: usize) -> Option<&'static Spec> {
    read().get(at)?.spec
}

/// Whether a name can be a widget's: small letters, digits and hyphens.
pub fn plain(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !name.is_empty() && name.len() <= 40 && name.chars().all(plain)
}

pub fn find(name: &str) -> Option<usize> {
    read().iter().position(|entry| entry.name == name)
}

/// The place of a name, which gets one if it has none yet. As many as this are remembered, far more than anyone has.
pub fn remember(name: &str) -> Option<usize> {
    if let Some(at) = find(name) {
        return Some(at);
    }
    let mut all = write();
    if !plain(name) || all.len() >= 500 {
        return None;
    }
    all.push(Entry {
        name: name.to_owned().leak(),
        spec: None,
    });
    Some(all.len() - 1)
}

/// The widgets the owner has dropped in are now these. A built-in one of the same name stays as it is.
pub fn set_user(specs: &[&'static Spec]) {
    for spec in specs {
        remember(spec.name);
    }
    let mut all = write();
    let mut changed = false;
    for entry in all.iter_mut() {
        if entry.spec.is_some_and(|spec| spec.user.is_none()) {
            continue;
        }
        let now = specs.iter().find(|spec| spec.name == entry.name).copied();
        if entry.spec.map(std::ptr::from_ref) != now.map(std::ptr::from_ref) {
            (entry.spec, changed) = (now, true);
        }
    }
    drop(all);
    if changed {
        CHANGES.fetch_add(1, Ordering::Release);
    }
}

/// Every widget that's there now.
pub fn specs() -> Vec<&'static Spec> {
    read().iter().filter_map(|entry| entry.spec).collect()
}
