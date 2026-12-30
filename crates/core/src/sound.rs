//! The devices sound comes out of and goes into, as Windows tells of them. What shows them is `widgets\\volume`.

/// What it is, as far as Windows knows and it makes a difference to the eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Form {
    /// Speakers, or a microphone.
    #[default]
    Usual,
    Headphones,
    Screen,
    /// A socket that anything can be plugged into.
    Plug,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    /// As Windows knows it.
    pub id: String,
    /// Like `Speakers`.
    pub name: String,
    /// What it's part of, like `Realtek(R) Audio`.
    pub about: String,
    pub form: Form,
    pub input: bool,
    /// From 0 to 100.
    pub percent: f32,
    pub muted: bool,
    /// Whether it's the one that's used by everything that doesn't say.
    pub default: bool,
}
