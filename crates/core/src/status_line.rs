//! Claude Code's status line, in its own settings file: putting our command there and taking it away again, without touching
//! a byte of anything else in it. What it did before goes on, as our command runs the old one.

use serde_json::{Value, json};
use std::ops::Range;

const KEY: &str = "statusLine";
/// What our command ends with.
const OURS: &str = "quartz.exe statusline";

/// One thing in an object: its key, and where it and its value are.
struct Entry {
    key: String,
    start: usize,
    value: Range<usize>,
}

/// Past what starts here, in text that's known to be JSON.
fn skip(text: &str, from: usize) -> usize {
    let bytes = text.as_bytes();
    let string = |from: usize| {
        let mut at = from + 1;
        while bytes[at] != b'"' {
            at += if bytes[at] == b'\\' { 2 } else { 1 };
        }
        at + 1
    };
    match bytes[from] {
        b'"' => string(from),
        b'{' | b'[' => {
            let (mut depth, mut at) = (0, from);
            loop {
                match bytes[at] {
                    b'"' => {
                        at = string(at);
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => depth -= 1,
                    _ => {}
                }
                at += 1;
                if depth == 0 {
                    return at;
                }
            }
        }
        _ => {
            from + text[from..]
                .find([',', '}', ']', ' ', '\n', '\r', '\t'])
                .unwrap_or(text.len() - from)
        }
    }
}

/// Everything in the outermost object. None if the text isn't one.
fn entries(text: &str) -> Option<Vec<Entry>> {
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
        .ok()?
        .as_object()?;
    let mut at = text.find('{')? + 1;
    let mut all = Vec::new();
    loop {
        at += text[at..].find(['"', '}'])?;
        if text[at..].starts_with('}') {
            return Some(all);
        }
        let (start, end) = (at, skip(text, at));
        let colon = end + text[end..].find(':')? + 1;
        let from = colon + text[colon..].find(|letter: char| !letter.is_ascii_whitespace())?;
        at = skip(text, from);
        all.push(Entry {
            key: serde_json::from_str(&text[start..end]).ok()?,
            start,
            value: from..at,
        });
    }
}

/// With two of the same, the last one counts.
fn find<'a>(all: &'a [Entry], key: &str) -> Option<&'a Entry> {
    all.iter().rev().find(|entry| entry.key == key)
}

fn swap(text: &str, place: Range<usize>, with: &str) -> String {
    [&text[..place.start], with, &text[place.end..]].concat()
}

/// The command in what's set for the status line, and where that is in it.
fn command(line: &str) -> Option<(String, Range<usize>)> {
    let all = entries(line)?;
    let entry = find(&all, "command")?;
    Some((
        serde_json::from_str(&line[entry.value.clone()]).ok()?,
        entry.value.clone(),
    ))
}

/// What the old status line ran.
pub fn old_command(before: &str) -> Option<String> {
    command(before)
        .map(|(command, _)| command)
        .filter(|command| !command.trim().is_empty())
}

fn is_ours(line: &str) -> bool {
    command(line).is_some_and(|(command, _)| {
        command
            .to_lowercase()
            .replace(['\'', '"'], "")
            .contains(OURS)
    })
}

/// Whether our command is in these settings.
pub fn is_connected(text: &str) -> bool {
    let all = entries(text).unwrap_or_default();
    find(&all, KEY).is_some_and(|entry| is_ours(&text[entry.value.clone()]))
}

/// The settings with our command in them, and what was set before, which has to be kept to take it out again.
pub fn connect(text: &str, ours: &str) -> Result<(String, Option<String>), &'static str> {
    let text = if text.trim_start_matches('\u{feff}').trim().is_empty() {
        "{}"
    } else {
        text
    };
    let all = entries(text).ok_or("its settings.json can't be read, so nothing was changed")?;
    let ours = json!(ours).to_string();
    let fresh = format!(r#"{{"type": "command", "command": {ours}}}"#);
    if let Some(entry) = find(&all, KEY) {
        let before = &text[entry.value.clone()];
        if is_ours(before) {
            return Err("its status line is Quartz's already, but not from here");
        }
        // How far it's moved in and such stays as it is.
        let line = match command(before) {
            Some((_, place)) => swap(before, place, &ours),
            None => fresh,
        };
        return Ok((swap(text, entry.value.clone(), &line), Some(before.into())));
    }
    let open = text.find('{').unwrap_or_default() + 1;
    let entry = format!("\"{KEY}\": {fresh}");
    let text = match all.first() {
        Some(first) => {
            let space = &text[open..first.start];
            format!("{}{space}{entry},{}", &text[..open], &text[open..])
        }
        None => format!(
            "{}\n  {entry}\n}}{}",
            &text[..open],
            &text[text.rfind('}').map_or(open, |at| at + 1)..]
        ),
    };
    Ok((text, None))
}

/// The settings with what was there `before`. None if there's nothing of ours in them any more, so that they stay.
pub fn disconnect(text: &str, before: Option<&str>) -> Result<Option<String>, &'static str> {
    if text.trim_start_matches('\u{feff}').trim().is_empty() {
        return Ok(None);
    }
    let all = entries(text).ok_or("its settings.json can't be read, so nothing was changed")?;
    let Some(at) = all.iter().rposition(|entry| entry.key == KEY) else {
        return Ok(None);
    };
    let line = &text[all[at].value.clone()];
    if !is_ours(line) {
        return Ok(None);
    }
    if let Some(before) = before {
        // What was changed beside the command meanwhile stays.
        let line = match (command(line), command(before)) {
            (Some((_, place)), Some((_, old))) => swap(line, place, &before[old]),
            _ => before.into(),
        };
        return Ok(Some(swap(text, all[at].value.clone(), &line)));
    }
    let place = match (all.get(at + 1), at.checked_sub(1)) {
        (Some(next), _) => all[at].start..next.start,
        (None, Some(last)) => all[last].value.end..all[at].value.end,
        (None, None) => {
            let open = text.find('{').unwrap_or_default() + 1;
            open..text.rfind('}').unwrap_or(open)
        }
    };
    Ok(Some(swap(text, place, "")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMAND: &str = "C:/a/quartz.exe statusline";

    fn line(text: &str) -> Value {
        serde_json::from_str::<Value>(text).unwrap()[KEY].clone()
    }

    #[test]
    fn connecting_changes_one_key_and_disconnecting_brings_it_back() {
        for text in [
            "{\r\n\t\"a\": [1, {\"statusLine\": \"}\"}],\r\n\t\"b\\\"{\": \"x, }\"\r\n}\r\n",
            r#"{"b":-1.5e3,"a":null}"#,
            "{\n  \"statusLine\": {\"type\": \"command\", \"padding\": 2, \"command\": \"~/x.sh \\\"a b\\\" | cat\"},\n  \"z\": true\n}",
            r#"{"z":{}, "statusLine" : {"command":"x","refreshInterval":5}}"#,
            r#"{"statusLine":null,"z":1}"#,
            "\u{feff}{\"z\":1}",
        ] {
            let plain = text.trim_start_matches('\u{feff}');
            let (with, before) = connect(text, COMMAND).unwrap();
            let there = line(with.trim_start_matches('\u{feff}'));
            assert_eq!(there["command"], json!(COMMAND));
            let kind = if line(plain).is_object() {
                line(plain)["type"].clone()
            } else {
                json!("command")
            };
            assert_eq!(there["type"], kind);
            for kept in ["padding", "refreshInterval"] {
                assert_eq!(there[kept], line(plain)[kept]);
            }
            assert_eq!(
                disconnect(&with, before.as_deref()),
                Ok(Some(text.to_owned()))
            );
            assert!(is_connected(&with) && !is_connected(text));
            // Twice does nothing.
            assert!(connect(&with, COMMAND).is_err());
            assert_eq!(disconnect(text, before.as_deref()), Ok(None));
        }
        let old = r#"{"statusLine":{"command":"a \"b\""}}"#;
        assert_eq!(
            old_command(&connect(old, COMMAND).unwrap().1.unwrap()).as_deref(),
            Some("a \"b\"")
        );
        assert_eq!(old_command(r#"{"command":" "}"#), None);
    }

    #[test]
    fn a_file_that_is_new_empty_or_broken() {
        for text in ["", "{}", " { } "] {
            let (with, before) = connect(text, COMMAND).unwrap();
            assert_eq!(
                (line(&with)["command"].as_str(), before),
                (Some(COMMAND), None)
            );
            assert_eq!(disconnect(&with, None).unwrap().unwrap().trim(), "{}");
        }
        for text in ["{", "[]", "// mine\n{}", r#"{"a":1,}"#] {
            assert!(
                connect(text, COMMAND).is_err()
                    && disconnect(text, None).is_err()
                    && !is_connected(text)
            );
        }
    }

    #[test]
    fn what_changed_meanwhile_stays() {
        let (with, before) =
            connect(r#"{"statusLine":{"command":"old","padding":1}}"#, COMMAND).unwrap();
        let moved = with
            .replace("\"padding\":1", "\"padding\":4")
            .replace('}', "}\n");
        let back = disconnect(&moved, before.as_deref()).unwrap().unwrap();
        assert_eq!(line(&back), json!({"command": "old", "padding": 4}));
        // Someone put their own there since.
        assert_eq!(
            disconnect(r#"{"statusLine":{"command":"new"}}"#, before.as_deref()),
            Ok(None)
        );
        assert_eq!(disconnect("", None), Ok(None));
        // Ours came last by now.
        let last = format!(r#"{{"a": 1, "statusLine": {{"command": "{COMMAND}"}} }}"#);
        assert_eq!(disconnect(&last, None).unwrap().unwrap(), r#"{"a": 1 }"#);
    }
}
