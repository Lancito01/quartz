//! What the owner has said about widgets that were dropped in: `approved.json`. Allowed, one isn't asked about again until
//! its file changes or it wants more; denied, it never runs and isn't asked about again.

use crate::widget::{Permission, State};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub allow: bool,
    /// Of the file that was allowed.
    pub hash: String,
    #[serde(default)]
    pub permissions: Vec<String>,
}

/// By the widget's name.
pub type Approved = BTreeMap<String, Answer>;

/// A file with a mistake in it allows nothing.
pub fn read(text: &str) -> Approved {
    serde_json::from_str(text).unwrap_or_default()
}

pub fn state(approved: &Approved, name: &str, hash: &str, wants: &[Permission]) -> State {
    match approved.get(name) {
        Some(answer) if !answer.allow => State::Denied,
        Some(answer)
            if answer.hash == hash
                && wants
                    .iter()
                    .all(|one| answer.permissions.iter().any(|given| given == one.name())) =>
        {
            State::Allowed
        }
        _ => State::Waiting,
    }
}

pub fn answer(approved: &mut Approved, name: &str, hash: &str, wants: &[Permission], allow: bool) {
    let permissions = wants.iter().map(|one| one.name().to_owned()).collect();
    let answer = Answer {
        allow,
        hash: hash.to_owned(),
        permissions,
    };
    approved.insert(name.to_owned(), answer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asked_again_only_when_it_changes_or_wants_more() {
        let home = [Permission::HomeNetwork];
        let mut all = read("nonsense");
        assert_eq!(state(&all, "a", "1", &home), State::Waiting);
        answer(&mut all, "a", "1", &home, true);
        let all = read(&serde_json::to_string(&all).unwrap());
        assert_eq!(state(&all, "a", "1", &home), State::Allowed);
        assert_eq!(state(&all, "a", "1", &[]), State::Allowed);
        assert_eq!(state(&all, "a", "2", &home), State::Waiting);
        assert_eq!(state(&all, "a", "1", &Permission::ALL), State::Waiting);
        let mut all = all;
        answer(&mut all, "a", "1", &home, false);
        assert_eq!(state(&all, "a", "2", &[]), State::Denied);
    }
}
