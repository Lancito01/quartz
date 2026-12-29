//! A line of text that's being typed.

use crate::keys::Combo;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub text: String,
    /// How many letters are before the caret.
    pub caret: usize,
    /// And before the other end of what's selected. The same if nothing is.
    pub anchor: usize,
    /// How many letters it can have.
    most: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Left,
    Right,
    LeftWord,
    RightWord,
    Start,
    End,
    /// Takes away the letter before the caret.
    Back,
    /// Takes away everything up to the start of the word before it.
    BackWord,
    /// Takes away the letter after it, or the rest of the word.
    Delete,
    DeleteWord,
}

/// What a key does while something is typed. Letters come by themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// With what it goes over selected, if it's `true`.
    Edit(Edit, bool),
    All,
    Copy,
    Cut,
    Paste,
    Enter,
    Escape,
    Tab,
}

/// More than most places have, so that nothing pasted by accident goes far.
const LONGEST: usize = 100;

/// Windows' numbers of keys.
pub fn key(combo: Combo) -> Option<Key> {
    let Combo {
        ctrl,
        alt,
        shift,
        win,
        key,
    } = combo;
    // Ctrl+Alt is AltGr, which types.
    if alt || win {
        return None;
    }
    let edit = |edit| Some(Key::Edit(edit, false));
    let go = |to, word| Some(Key::Edit(if ctrl { word } else { to }, shift));
    match key {
        0x0d => Some(Key::Enter),
        0x1b => Some(Key::Escape),
        0x09 => Some(Key::Tab),
        0x41 if ctrl => Some(Key::All),
        0x43 if ctrl => Some(Key::Copy),
        0x58 if ctrl => Some(Key::Cut),
        0x56 if ctrl => Some(Key::Paste),
        0x2d if ctrl => Some(Key::Copy),
        0x2d if shift => Some(Key::Paste),
        0x08 => edit(if ctrl { Edit::BackWord } else { Edit::Back }),
        0x2e if shift => Some(Key::Cut),
        0x2e => edit(if ctrl { Edit::DeleteWord } else { Edit::Delete }),
        0x25 => go(Edit::Left, Edit::LeftWord),
        0x27 => go(Edit::Right, Edit::RightWord),
        0x24 => go(Edit::Start, Edit::Start),
        0x23 => go(Edit::End, Edit::End),
        _ => None,
    }
}

/// Whether a text starts at the right, by its first letter that says so.
pub fn is_from_right(text: &str) -> bool {
    let right = |c: char| {
        matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}'
            | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
    };
    text.chars().find(|c| c.is_alphabetic()).is_some_and(right)
}

/// What only changes the letter before it: accents, the parts of an emoji, and what's written above or below.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5bd}' | '\u{5bf}' | '\u{5c1}'..='\u{5c7}'
        | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6ed}'
        | '\u{900}'..='\u{903}' | '\u{93a}'..='\u{94f}' | '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}'
        | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{200d}' | '\u{20d0}'..='\u{20ff}'
        | '\u{3099}' | '\u{309a}' | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}'
        | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}')
}

/// Whether the caret can stand before letter `at`, and not in the middle of what's one sign to whoever reads it.
fn stands(letters: &[char], at: usize) -> bool {
    let (Some(before), Some(after)) = (at.checked_sub(1).map(|at| letters[at]), letters.get(at))
    else {
        return true;
    };
    let flag = |c: &char| ('\u{1f1e6}'..='\u{1f1ff}').contains(c);
    if flag(&before) && flag(after) {
        // Two make a flag.
        return letters[..at].iter().rev().take_while(|c| flag(c)).count() % 2 == 0;
    }
    !is_mark(*after) && before != '\u{200d}'
}

impl Default for Field {
    fn default() -> Self {
        Self::new("")
    }
}

impl Field {
    pub fn new(text: &str) -> Self {
        Self::with(text, LONGEST)
    }

    /// With room for `most` letters.
    pub fn with(text: &str, most: usize) -> Self {
        let caret = text.chars().count();
        Self {
            text: text.into(),
            caret,
            anchor: caret,
            most,
        }
    }

    fn byte(&self, letter: usize) -> usize {
        let mut places = self.text.char_indices().map(|(at, _)| at);
        places.nth(letter).unwrap_or(self.text.len())
    }

    /// What's before the caret.
    pub fn before(&self) -> &str {
        &self.text[..self.byte(self.caret)]
    }

    /// The letters that are selected, from the first to after the last.
    pub fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn selected(&self) -> &str {
        let (from, to) = self.range();
        &self.text[self.byte(from)..self.byte(to)]
    }

    /// Puts the caret before this letter, with everything from where it was selected if it `extends`.
    pub fn place(&mut self, letter: usize, extends: bool) {
        let letters: Vec<char> = self.text.chars().collect();
        let mut at = letter.min(letters.len());
        while !stands(&letters, at) {
            at -= 1;
        }
        self.caret = at;
        if !extends {
            self.anchor = at;
        }
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.text.chars().count());
    }

    /// The word here, for two clicks.
    pub fn select_word(&mut self) {
        let letters: Vec<char> = self.text.chars().collect();
        let space = |at: &usize| letters[*at].is_whitespace();
        let from = (0..self.caret).rev().take_while(|at| !space(at)).last();
        let to = (self.caret..letters.len())
            .take_while(|at| !space(at))
            .last();
        (self.anchor, self.caret) = (
            from.unwrap_or(self.caret),
            to.map_or(self.caret, |to| to + 1),
        );
    }

    /// Takes away what's selected, and says whether anything was.
    pub fn remove(&mut self) -> bool {
        let (from, to) = self.range();
        self.text.replace_range(self.byte(from)..self.byte(to), "");
        (self.caret, self.anchor) = (from, from);
        from != to
    }

    /// Puts typed or pasted text in place of what's selected, on one line.
    pub fn insert(&mut self, text: &str) {
        let mut new = String::new();
        // Keys like Enter send letters too, which nobody wants to see.
        for letter in text.chars() {
            let letter = if letter.is_whitespace() { ' ' } else { letter };
            if !letter.is_control() {
                new.push(letter);
            }
        }
        if new.is_empty() {
            return;
        }
        self.remove();
        let mut count = self.most.saturating_sub(self.text.chars().count());
        let letters: Vec<char> = new.chars().collect();
        count = count.min(letters.len());
        while !stands(&letters, count) {
            count -= 1;
        }
        self.text.insert_str(
            self.byte(self.caret),
            &letters[..count].iter().collect::<String>(),
        );
        self.caret += count;
        self.anchor = self.caret;
    }

    /// Where the caret goes from here.
    fn to(&self, edit: Edit) -> usize {
        let letters: Vec<char> = self.text.chars().collect();
        let on = || (self.caret + 1..=letters.len()).find(|at| stands(&letters, *at));
        let back = || (0..self.caret).rev().find(|at| stands(&letters, *at));
        let starts = |at: &usize| {
            *at > 0 && letters[*at - 1].is_whitespace() && !letters[*at].is_whitespace()
        };
        match edit {
            Edit::Left | Edit::Back => back().unwrap_or(0),
            Edit::Right | Edit::Delete => on().unwrap_or(letters.len()),
            Edit::LeftWord | Edit::BackWord => (0..self.caret).rev().find(starts).unwrap_or(0),
            Edit::RightWord | Edit::DeleteWord => (self.caret + 1..letters.len())
                .find(starts)
                .unwrap_or(letters.len()),
            Edit::Start => 0,
            Edit::End => letters.len(),
        }
    }

    pub fn edit(&mut self, edit: Edit) {
        self.go(edit, false);
    }

    /// The same, with what the caret goes over selected if it `extends`.
    pub fn go(&mut self, edit: Edit, extends: bool) {
        // Where the text goes to the left, so does the key that goes on in it.
        let edit = match edit {
            _ if !is_from_right(&self.text) => edit,
            Edit::Left => Edit::Right,
            Edit::Right => Edit::Left,
            Edit::LeftWord => Edit::RightWord,
            Edit::RightWord => Edit::LeftWord,
            edit => edit,
        };
        let (from, to) = self.range();
        let takes = matches!(
            edit,
            Edit::Back | Edit::BackWord | Edit::Delete | Edit::DeleteWord
        );
        if takes && self.remove() {
            return;
        }
        self.caret = match edit {
            // Out of what's selected first, to that end of it.
            Edit::Left if from != to && !extends => from,
            Edit::Right if from != to && !extends => to,
            // An accent goes by itself, so that a wrong one can be typed again. An emoji goes as one.
            Edit::Back
                if self
                    .before()
                    .chars()
                    .next_back()
                    .is_some_and(|c| ('\u{300}'..='\u{36f}').contains(&c)) =>
            {
                self.caret - 1
            }
            edit => self.to(edit),
        };
        if takes {
            self.remove();
        } else if !extends {
            self.anchor = self.caret;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_and_edits_around_the_caret() {
        let mut field = Field::new("Köln");
        field.insert(", De\r\n");
        assert_eq!(field.text, "Köln, De  ");
        for _ in 0..3 {
            field.edit(Edit::Back);
        }
        field.edit(Edit::Start);
        field.edit(Edit::Right);
        field.edit(Edit::Right);
        assert_eq!(field.before(), "Kö");
        field.edit(Edit::Delete);
        field.edit(Edit::Back);
        assert_eq!((field.text.as_str(), field.caret), ("Kn, D", 1));
        field.insert("ö");
        assert_eq!(field.text, "Kön, D");
        field.edit(Edit::End);
        field.edit(Edit::Right);
        field.edit(Edit::Delete);
        assert_eq!((field.text.as_str(), field.caret), ("Kön, D", 6));
        field.edit(Edit::Start);
        for edit in [Edit::Left, Edit::Back, Edit::BackWord] {
            field.edit(edit);
        }
        assert_eq!((field.text.as_str(), field.caret), ("Kön, D", 0));
    }

    #[test]
    fn takes_away_a_word_at_a_time() {
        let mut field = Field::new("São Paulo  Brazil");
        field.place(11, false);
        field.edit(Edit::BackWord);
        assert_eq!((field.text.as_str(), field.caret), ("São Brazil", 4));
        field.edit(Edit::BackWord);
        assert_eq!((field.text.as_str(), field.caret), ("Brazil", 0));
    }

    #[test]
    fn stays_short() {
        let mut field = Field::default();
        field.insert(&"é".repeat(500));
        assert_eq!(
            (field.text.chars().count(), field.caret),
            (LONGEST, LONGEST)
        );
    }

    #[test]
    fn what_is_selected_is_replaced() {
        let mut field = Field::new("one two three");
        for edit in [Edit::LeftWord, Edit::LeftWord] {
            field.go(edit, true);
        }
        assert_eq!(field.selected(), "two three");
        field.go(Edit::Right, true);
        assert_eq!(field.selected(), "wo three");
        field.insert("X\n");
        assert_eq!(
            (field.text.as_str(), field.caret, field.selected()),
            ("one tX ", 7, "")
        );
        field.select_all();
        field.insert("\u{1b}\u{8}");
        assert_eq!(field.selected(), "one tX ");
        field.edit(Edit::Left);
        assert_eq!((field.caret, field.selected()), (0, ""));
        field.select_all();
        field.edit(Edit::Right);
        assert_eq!((field.caret, field.selected()), (7, ""));
        field.place(5, false);
        field.select_word();
        assert_eq!(field.selected(), "tX");
        field.edit(Edit::Back);
        assert_eq!((field.text.as_str(), field.caret), ("one  ", 4));
        field.edit(Edit::Start);
        field.edit(Edit::DeleteWord);
        assert_eq!(field.text, "");
        field.edit(Edit::DeleteWord);
        field.select_word();
        assert!(!field.remove());
    }

    #[test]
    fn what_is_one_sign_stays_whole() {
        // A woman at a computer, a hand with a skin, two flags, a key with a sign around, and an accent of its own.
        let signs = [
            "\u{1f469}\u{200d}\u{1f4bb}",
            "\u{1f44d}\u{1f3fd}",
            "\u{1f1e9}\u{1f1ea}",
            "\u{1f1eb}\u{1f1f7}",
            "1\u{fe0f}\u{20e3}",
            "e\u{301}",
        ];
        let mut field = Field::new(&signs.concat());
        let mut there = Vec::new();
        for sign in signs.iter().rev() {
            let before = field.caret;
            field.edit(Edit::Left);
            assert_eq!(before - field.caret, sign.chars().count(), "{sign}");
            there.push(field.caret);
        }
        assert_eq!(field.caret, 0);
        for at in there.iter().rev().skip(1) {
            field.edit(Edit::Right);
            assert_eq!(field.caret, *at);
        }
        field.place(1, false);
        assert_eq!(field.caret, 0);
        field.edit(Edit::Delete);
        assert_eq!(field.text, signs[1..].concat());
        field.edit(Edit::End);
        field.edit(Edit::Back);
        assert!(field.text.ends_with("\u{20e3}e"));
        field.edit(Edit::Back);
        field.edit(Edit::Back);
        field.edit(Edit::Back);
        assert_eq!(field.text, [signs[1], signs[2]].concat());
        // Neither does the end of what fits cut one.
        let mut field = Field::with("ab", 4);
        field.insert(signs[0]);
        assert_eq!(field.text, "ab");
        field.insert(signs[1]);
        assert_eq!(field.text, format!("ab{}", signs[1]));
    }

    #[test]
    fn keys_go_the_way_the_text_does() {
        let mut field = Field::new("שלום abc");
        field.edit(Edit::Right);
        assert_eq!(field.caret, 7);
        field.edit(Edit::Start);
        field.edit(Edit::Left);
        assert_eq!(field.caret, 1);
        assert!(
            !is_from_right("1. abc שלום")
                && is_from_right("1. שלום abc")
                && !is_from_right("12 \u{1f600}")
        );
    }

    #[test]
    fn keys_do_what_they_do_elsewhere() {
        let press = |mods: &str, key: u16| {
            let has = |c| mods.contains(c);
            let (ctrl, alt, shift) = (has('c'), has('a'), has('s'));
            super::key(Combo {
                ctrl,
                alt,
                shift,
                win: false,
                key,
            })
        };
        for (mods, key, wanted) in [
            ("c", 0x41, Some(Key::All)),
            ("c", 0x56, Some(Key::Paste)),
            ("s", 0x2d, Some(Key::Paste)),
            ("ca", 0x56, None),
            ("", 0x56, None),
            ("cs", 0x25, Some(Key::Edit(Edit::LeftWord, true))),
            ("c", 0x08, Some(Key::Edit(Edit::BackWord, false))),
            ("s", 0x23, Some(Key::Edit(Edit::End, true))),
        ] {
            assert_eq!(press(mods, key), wanted, "{mods} {key}");
        }
    }
}
