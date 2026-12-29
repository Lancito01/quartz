//! What programs send to the tray, byte for byte, and what the tray sends back when an icon is clicked. The first part isn't
//! documented; it's what `Shell_NotifyIconW` of Windows 11 sends, and has been the same since Windows XP.

/// The numbers `COPYDATASTRUCT::dwData` has for what the shell functions send.
pub const APP_BAR: usize = 0;
pub const ICON: usize = 1;
pub const PLACE: usize = 3;

const MAGIC: u32 = 0x3475_3423;
/// Up to the end of `NOTIFYICONDATA`. What's after it isn't about the icon.
const LEAST: usize = 0x3c4;

const HAS_CALLBACK: u32 = 1;
const HAS_ICON: u32 = 2;
const HAS_TIP: u32 = 4;
const HAS_STATE: u32 = 8;
const HAS_GUID: u32 = 0x20;
const HIDDEN: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Add,
    Change,
    Remove,
    /// Gives the keyboard back to the tray.
    Focus,
    Version,
}

/// Which icon it is: by its own name if it has one, and else by its window and its number there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Named([u8; 16]),
    Of(u32, u32),
}

/// What one message says. Handles have 32 bits that count.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub does: Does,
    pub window: u32,
    pub id: u32,
    pub named: Option<[u8; 16]>,
    pub callback: Option<u32>,
    /// The handle of its picture, 0 for none.
    pub picture: Option<u32>,
    pub tip: Option<String>,
    pub hidden: Option<bool>,
    pub version: u32,
}

fn number(from: &[u8], at: usize) -> u32 {
    let four = from[at..at + 4].try_into().expect("four of them");
    u32::from_le_bytes(four)
}

fn guid(from: &[u8], at: usize) -> [u8; 16] {
    from[at..at + 16].try_into().expect("sixteen of them")
}

/// Up to the first zero.
fn text(from: &[u8]) -> String {
    let units = from
        .chunks_exact(2)
        .map(|two| u16::from_le_bytes([two[0], two[1]]));
    let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
    String::from_utf16_lossy(&units)
}

impl Said {
    /// None for anything that isn't about an icon, or not as it's known.
    pub fn read(from: &[u8]) -> Option<Self> {
        if from.len() < LEAST || number(from, 0) != MAGIC {
            return None;
        }
        let does = match number(from, 4) {
            0 => Does::Add,
            1 => Does::Change,
            2 => Does::Remove,
            3 => Does::Focus,
            4 => Does::Version,
            _ => return None,
        };
        let has = number(from, 0x14);
        let given = |flag: u32| has & flag != 0;
        let (state, mask) = (number(from, 0x120), number(from, 0x124));
        Some(Self {
            does,
            window: number(from, 0xc),
            id: number(from, 0x10),
            named: given(HAS_GUID).then(|| guid(from, 0x3b0)),
            callback: given(HAS_CALLBACK).then(|| number(from, 0x18)),
            picture: given(HAS_ICON).then(|| number(from, 0x1c)),
            tip: given(HAS_TIP).then(|| text(&from[0x20..0x120])),
            hidden: (given(HAS_STATE) && mask & HIDDEN != 0).then_some(state & HIDDEN != 0),
            version: number(from, 0x328),
        })
    }

    pub fn owner(&self) -> Owner {
        match self.named {
            Some(name) => Owner::Named(name),
            None => Owner::Of(self.window, self.id),
        }
    }

    /// The bytes of this, as a program would send them.
    pub fn write(&self) -> Vec<u8> {
        let mut to = vec![0; 0x5cc];
        let mut put = |at: usize, value: u32| to[at..at + 4].copy_from_slice(&value.to_le_bytes());
        let flags = [
            (self.callback.is_some(), HAS_CALLBACK),
            (self.picture.is_some(), HAS_ICON),
            (self.tip.is_some(), HAS_TIP),
            (self.hidden.is_some(), HAS_STATE),
            (self.named.is_some(), HAS_GUID),
        ];
        let flags = flags.iter().filter(|(on, _)| *on).map(|(_, flag)| flag);
        put(0, MAGIC);
        put(4, self.does as u32);
        put(8, 0x3bc);
        put(0xc, self.window);
        put(0x10, self.id);
        put(0x14, flags.sum());
        put(0x18, self.callback.unwrap_or_default());
        put(0x1c, self.picture.unwrap_or_default());
        put(0x120, u32::from(self.hidden == Some(true)));
        put(0x124, u32::from(self.hidden.is_some()));
        put(0x328, self.version);
        let tip = self.tip.as_deref().unwrap_or_default();
        for (at, unit) in tip.encode_utf16().take(127).enumerate() {
            to[0x20 + 2 * at..0x22 + 2 * at].copy_from_slice(&unit.to_le_bytes());
        }
        to[0x3b0..0x3c0].copy_from_slice(&self.named.unwrap_or_default());
        to
    }
}

/// Which icon a program asks for the place of, and whether it wants the size of it instead of the corner.
pub fn asked_place(from: &[u8]) -> Option<(Owner, bool)> {
    if from.len() < 0x28 || number(from, 0) != MAGIC {
        return None;
    }
    let size = match number(from, 4) {
        1 => false,
        2 => true,
        _ => return None,
    };
    let name = guid(from, 0x18);
    let owner = if name == [0; 16] {
        Owner::Of(number(from, 0x10), number(from, 0x14))
    } else {
        Owner::Named(name)
    };
    Some((owner, size))
}

/// What someone does to an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Left,
    /// The second of two, after a `Left` for the first.
    Double,
    Right,
    Middle,
    /// The same by keyboard as the left button, and as the right one.
    Key,
    Menu,
    /// The pointer has come.
    Hover,
}

impl Click {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Double => "double",
            Self::Right => "right",
            Self::Middle => "middle",
            Self::Key => "key",
            Self::Menu => "menu",
            Self::Hover => "hover",
        }
    }

    /// What to post to the window of the icon, as `wParam` and `lParam`, for it to do what it does in the real tray. `at` is on
    /// the screen, and `version` what the program said it goes by.
    pub fn posts(self, version: u32, id: u32, at: (i32, i32)) -> Vec<(usize, isize)> {
        const MOVE: u32 = 0x200;
        const LEFT: [u32; 3] = [0x201, 0x202, 0x203];
        const RIGHT: [u32; 2] = [0x204, 0x205];
        const MIDDLE: [u32; 2] = [0x207, 0x208];
        const MENU: u32 = 0x7b;
        const SELECT: u32 = 0x400;
        const KEY_SELECT: u32 = 0x401;
        let newer = version >= 3;
        let [down, up, twice] = LEFT;
        let mut all = match self {
            Self::Hover => vec![MOVE],
            Self::Left | Self::Key if !newer => vec![down, up],
            Self::Left => vec![down, up, SELECT],
            Self::Key => vec![KEY_SELECT],
            Self::Double => vec![twice, up],
            Self::Right => RIGHT.to_vec(),
            Self::Menu if newer => Vec::new(),
            Self::Menu => RIGHT.to_vec(),
            Self::Middle => MIDDLE.to_vec(),
        };
        if newer && matches!(self, Self::Right | Self::Menu) {
            all.push(MENU);
        }
        let post = |message: u32| {
            if version >= 4 {
                let place = (at.0 as u32 & 0xffff) | (at.1 as u32 & 0xffff) << 16;
                (place as usize, (message | (id & 0xffff) << 16) as isize)
            } else {
                (id as usize, message as isize)
            }
        };
        all.into_iter().map(post).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_program_sends_is_read_and_nothing_else() {
        let said = Said {
            does: Does::Change,
            window: 0x000a_0b0c,
            id: 7,
            named: Some([3; 16]),
            callback: Some(0x8001),
            picture: Some(0xffff_1234),
            tip: Some("Größe 72%\nsecond".into()),
            hidden: Some(true),
            version: 4,
        };
        assert_eq!(Said::read(&said.write()), Some(said.clone()));
        let bare = Said {
            does: Does::Remove,
            named: None,
            callback: None,
            picture: None,
            tip: None,
            hidden: None,
            ..said.clone()
        };
        let bytes = bare.write();
        assert_eq!(Said::read(&bytes), Some(bare.clone()));
        assert_eq!(
            (said.owner(), bare.owner()),
            (Owner::Named([3; 16]), Owner::Of(0xa0b0c, 7))
        );
        // An older Windows, or a program of another size, ends earlier.
        assert!(Said::read(&bytes[..LEAST]).is_some() && Said::read(&bytes[..LEAST - 1]).is_none());
        for (at, wrong) in [(0, 1), (4, 9)] {
            let mut bytes = bytes.clone();
            bytes[at] = wrong;
            assert_eq!(Said::read(&bytes), None);
        }
        assert_eq!(Said::read(&[]), None);
        // A tip without an end is as long as it can be.
        let long = Said {
            tip: Some("x".repeat(400)),
            ..said
        };
        assert_eq!(Said::read(&long.write()).unwrap().tip.unwrap().len(), 127);
    }

    #[test]
    fn a_place_can_be_asked_for() {
        let ask = |what: u32, name: [u8; 16]| {
            let mut bytes = vec![0; 0x28];
            for (at, value) in [(0, MAGIC), (4, what), (0x10, 5), (0x14, 6)] {
                bytes[at..at + 4].copy_from_slice(&u32::to_le_bytes(value));
            }
            bytes[0x18..0x28].copy_from_slice(&name);
            asked_place(&bytes)
        };
        assert_eq!(ask(1, [0; 16]), Some((Owner::Of(5, 6), false)));
        assert_eq!(ask(2, [9; 16]), Some((Owner::Named([9; 16]), true)));
        assert_eq!(ask(3, [0; 16]), None);
        assert_eq!(asked_place(&[0; 0x28]), None);
    }

    #[test]
    fn clicks_are_told_as_each_version_wants_them() {
        let at = (-1200, 1050);
        assert_eq!(
            Click::Left.posts(0, 70000, at),
            [(70000, 0x201), (70000, 0x202)]
        );
        assert_eq!(
            Click::Left.posts(3, 7, at),
            [(7, 0x201), (7, 0x202), (7, 0x400)]
        );
        assert_eq!(Click::Right.posts(0, 7, at), [(7, 0x204), (7, 0x205)]);
        let new = Click::Right.posts(4, 7, at);
        assert_eq!(new.len(), 3);
        let (place, what) = new[2];
        assert_eq!((place as u16 as i16, (place >> 16) as i16), (-1200, 1050));
        assert_eq!((what & 0xffff, what >> 16), (0x7b, 7));
        assert_eq!(Click::Double.posts(0, 7, at), [(7, 0x203), (7, 0x202)]);
        assert_eq!(Click::Middle.posts(0, 7, at), [(7, 0x207), (7, 0x208)]);
        assert_eq!(Click::Key.posts(3, 7, at), [(7, 0x401)]);
        assert_eq!(Click::Menu.posts(3, 7, at), [(7, 0x7b)]);
        assert_eq!(Click::Menu.posts(0, 7, at), Click::Right.posts(0, 7, at));
        assert_eq!(Click::Hover.posts(0, 7, at), [(7, 0x200)]);
    }
}
