//! Puts two changes of the settings file together: one made here that isn't written yet, and one someone else made meanwhile.

use serde_json::{Map, Value};

/// The file with both. `base` is what both started from, and `ours` wins where they changed the same. None if any of them
/// can't be read.
pub fn merged(base: &str, ours: &str, theirs: &str) -> Option<String> {
    let read = |text: &str| match text.trim_start_matches('\u{feff}').trim() {
        "" => Some(Map::new()),
        text => serde_json::from_str(text).ok(),
    };
    let all = both(&read(base)?, &read(ours)?, read(theirs)?);
    Some(serde_json::to_string_pretty(&all).ok()? + "\n")
}

fn both(
    base: &Map<String, Value>,
    ours: &Map<String, Value>,
    theirs: Map<String, Value>,
) -> Map<String, Value> {
    let mut all = theirs;
    for key in base.keys().chain(ours.keys()) {
        let (before, now) = (base.get(key), ours.get(key));
        if before == now {
            continue;
        }
        let none = Map::new();
        let new = match (now, all.get(key)) {
            // Both say something in it, which may be about different things.
            (Some(Value::Object(now)), Some(Value::Object(other))) => {
                let before = before.and_then(Value::as_object).unwrap_or(&none);
                Some(Value::Object(both(before, now, other.clone())))
            }
            (now, _) => now.cloned(),
        };
        match new {
            Some(new) => _ = all.insert(key.clone(), new),
            None => _ = all.remove(key),
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn both_changes_stay_and_ours_wins_over_the_same() {
        let base = json!({"skin": "glass", "bar": {"height": 40, "margin": 8}, "clock": {"dot": "none"}, "gone": 1});
        let ours = json!({"skin": "glass", "bar": {"height": 50, "margin": 8}, "keys": {"mute": "F9"}, "gone": 1});
        let theirs = json!({"skin": "solid", "bar": {"height": 45, "margin": 9}, "clock": {"dot": "none"},
            "keys": {"next": "F8"}});
        let merge = |base: &Value, ours: &Value, theirs: &Value| -> Value {
            let text = merged(&base.to_string(), &ours.to_string(), &theirs.to_string());
            serde_json::from_str(&text.unwrap()).unwrap()
        };
        assert_eq!(
            merge(&base, &ours, &theirs),
            json!({"skin": "solid", "bar": {"height": 50, "margin": 9}, "keys": {"mute": "F9", "next": "F8"}})
        );
        assert_eq!(merge(&base, &base, &theirs), theirs);
        assert_eq!(merge(&base, &ours, &base), ours);
        // Without a file, or with everything put back.
        assert_eq!(merged("", "{\"a\":1}", "").unwrap(), "{\n  \"a\": 1\n}\n");
        assert_eq!(
            merged("{\"a\":1}", "", "{\"a\":1,\"b\":2}").unwrap(),
            "{\n  \"b\": 2\n}\n"
        );
        assert_eq!(merged("{}", "{\"a\":1}", "{\"a\":"), None);
    }
}
