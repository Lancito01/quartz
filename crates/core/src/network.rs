//! What's found of the adapters there are.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    Wired,
    Wireless,
    Vpn,
    Mobile,
    #[default]
    Other,
}

/// One that's up and has an address, or the one everything goes through.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Adapter {
    /// What Windows calls it, which someone may have chosen.
    pub name: String,
    pub kind: Kind,
    /// The way to the internet.
    pub main: bool,
    pub ipv4: Vec<String>,
    pub gateway: Vec<String>,
    pub dns: Vec<String>,
    /// Bits a second it can take in and send, if it says.
    pub link: Option<(u64, u64)>,
    /// Bytes since it came up, of the main one.
    pub totals: Option<(u64, u64)>,
    /// Of Wi-Fi, from 0 to 5.
    pub bars: Option<u8>,
}

/// What was found at one look.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Reading {
    pub adapters: Vec<Adapter>,
    /// Bytes a second of the main one.
    pub down: f64,
    pub up: f64,
}
