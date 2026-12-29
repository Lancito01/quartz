//! The colours of neosoft's ten presets, taken from its `src/themes` (MIT, see `NOTICE.md`).

use crate::color::Rgb;

/// What a theme colours, by neosoft's own names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub text: Rgb,
    pub accent: Rgb,
    pub bg: Rgb,
    /// Behind the islands, on the monitor with the focus and on others, and how opaque.
    pub bg_focused: (Rgb, f32),
    pub bg_unfocused: (Rgb, f32),
    pub muted: Rgb,
    pub icon: Rgb,
    pub memory: Rgb,
    pub cpu: Rgb,
    pub cpu_high_usage: Rgb,
    pub memory_high_usage: Rgb,
    pub disk: Rgb,
    pub disk_high_usage: Rgb,
    pub battery_good: Rgb,
    pub battery_mid: Rgb,
    pub battery_low: Rgb,
    pub focused_process: Rgb,
    pub process: Rgb,
    pub tiling_direction: Rgb,
    pub click_through: Rgb,
    pub paused: Rgb,
    pub network: Rgb,
    pub weather: Rgb,
    pub keyboard: Rgb,
    pub volume_start: Rgb,
    pub volume_end: Rgb,
    pub volume_inner: Rgb,
    /// The five workspace colours, in order.
    pub ws: [Rgb; 5],
}

/// The colour of an event by its number: the accent, or one of the rainbow, darker on a light ground.
pub fn mark(theme: &Theme, color: u8) -> Rgb {
    const DARK: [u32; 7] = [
        0xff6b6b, 0xff9f43, 0xffd43b, 0x51cf66, 0x4dabf7, 0x7c83fd, 0xda77f2,
    ];
    const LIGHT: [u32; 7] = [
        0xd6303a, 0xd9540f, 0xb08500, 0x2b8a3e, 0x1971c2, 0x4545c9, 0x9c36b5,
    ];
    let light = theme.bg.contrast(Rgb(0)) > theme.bg.contrast(Rgb(0xffffff));
    let of = if light { LIGHT } else { DARK };
    let one = usize::from(color).checked_sub(1).and_then(|at| of.get(at));
    one.map_or(theme.accent, |rgb| Rgb(*rgb))
}

/// One with the colours that most palettes have: background, text, muted, accent, red, orange, yellow, green, cyan, blue, purple.
const fn made(name: &'static str, colors: [u32; 11]) -> Theme {
    let [
        bg,
        text,
        muted,
        accent,
        red,
        orange,
        yellow,
        green,
        cyan,
        blue,
        purple,
    ] = colors;
    let (bg, text, muted, accent) = (Rgb(bg), Rgb(text), Rgb(muted), Rgb(accent));
    let (red, orange, yellow, green) = (Rgb(red), Rgb(orange), Rgb(yellow), Rgb(green));
    let (cyan, blue, purple) = (Rgb(cyan), Rgb(blue), Rgb(purple));
    Theme {
        name,
        text,
        accent,
        bg,
        bg_focused: (accent, 0.4),
        bg_unfocused: (bg, 0.5),
        muted,
        icon: red,
        memory: purple,
        cpu: blue,
        cpu_high_usage: red,
        memory_high_usage: red,
        disk: orange,
        disk_high_usage: red,
        battery_good: green,
        battery_mid: yellow,
        battery_low: red,
        focused_process: text,
        process: muted,
        tiling_direction: cyan,
        click_through: cyan,
        paused: cyan,
        network: text,
        weather: text,
        keyboard: text,
        volume_start: purple,
        volume_end: accent,
        volume_inner: accent,
        ws: [accent, purple, cyan, green, orange],
    }
}

pub const PRESETS: [Theme; 36] = [
    Theme {
        name: "tau",
        text: Rgb(0xe0e0e0),
        accent: Rgb(0xff7105),
        bg: Rgb(0x262626),
        bg_focused: (Rgb(0x9ca3af), 0.4),
        bg_unfocused: (Rgb(0x262626), 0.5),
        muted: Rgb(0x878787),
        icon: Rgb(0xda3445),
        memory: Rgb(0xff8f2e),
        cpu: Rgb(0xff7105),
        cpu_high_usage: Rgb(0xd72d28),
        memory_high_usage: Rgb(0xd72d28),
        disk: Rgb(0xe04b00),
        disk_high_usage: Rgb(0xd72d28),
        battery_good: Rgb(0xffb24d),
        battery_mid: Rgb(0xe04b00),
        battery_low: Rgb(0xd72d28),
        focused_process: Rgb(0xe0e0e0),
        process: Rgb(0x878787),
        tiling_direction: Rgb(0xffb24d),
        click_through: Rgb(0xffb24d),
        paused: Rgb(0xffb24d),
        network: Rgb(0xe0e0e0),
        weather: Rgb(0xe0e0e0),
        keyboard: Rgb(0xe0e0e0),
        volume_start: Rgb(0xd72d28),
        volume_end: Rgb(0xff7105),
        volume_inner: Rgb(0xff7105),
        ws: [
            Rgb(0xffb24d),
            Rgb(0xff8f2e),
            Rgb(0xff7105),
            Rgb(0xe04b00),
            Rgb(0xd72d28),
        ],
    },
    Theme {
        name: "rose-pine",
        text: Rgb(0xdeddf4),
        accent: Rgb(0x9dcfd8),
        bg: Rgb(0x252239),
        bg_focused: (Rgb(0x918daa), 0.4),
        bg_unfocused: (Rgb(0x1a1825), 0.5),
        muted: Rgb(0x1a1825),
        icon: Rgb(0xeb6f93),
        memory: Rgb(0xc4a7e7),
        cpu: Rgb(0xebbdbc),
        cpu_high_usage: Rgb(0xeb6f93),
        memory_high_usage: Rgb(0xeb6f93),
        disk: Rgb(0x9dcfd8),
        disk_high_usage: Rgb(0xeb6f93),
        battery_good: Rgb(0x317590),
        battery_mid: Rgb(0xf6c279),
        battery_low: Rgb(0xeb6f93),
        focused_process: Rgb(0xdeddf4),
        process: Rgb(0x6e6986),
        tiling_direction: Rgb(0xebbdbc),
        click_through: Rgb(0xebbdbc),
        paused: Rgb(0xebbdbc),
        network: Rgb(0xdeddf4),
        weather: Rgb(0xdeddf4),
        keyboard: Rgb(0xdeddf4),
        volume_start: Rgb(0xeb6f93),
        volume_end: Rgb(0x9dcfd8),
        volume_inner: Rgb(0x9dcfd8),
        ws: [
            Rgb(0xf6c279),
            Rgb(0xeb6f93),
            Rgb(0x317590),
            Rgb(0x9dcfd8),
            Rgb(0xc4a7e7),
        ],
    },
    Theme {
        name: "rose-pine-moon",
        text: Rgb(0xdeddf4),
        accent: Rgb(0x9dcfd8),
        bg: Rgb(0x383450),
        bg_focused: (Rgb(0x918daa), 0.4),
        bg_unfocused: (Rgb(0x232136), 0.5),
        muted: Rgb(0x232136),
        icon: Rgb(0xeb6f93),
        memory: Rgb(0xc4a7e7),
        cpu: Rgb(0xe99895),
        cpu_high_usage: Rgb(0xeb6f93),
        memory_high_usage: Rgb(0xeb6f93),
        disk: Rgb(0x9dcfd8),
        disk_high_usage: Rgb(0xeb6f93),
        battery_good: Rgb(0x3e91b1),
        battery_mid: Rgb(0xf6c279),
        battery_low: Rgb(0xeb6f93),
        focused_process: Rgb(0xdeddf4),
        process: Rgb(0x6e6986),
        tiling_direction: Rgb(0xe99895),
        click_through: Rgb(0xe99895),
        paused: Rgb(0xe99895),
        network: Rgb(0xdeddf4),
        weather: Rgb(0xdeddf4),
        keyboard: Rgb(0xdeddf4),
        volume_start: Rgb(0xeb6f93),
        volume_end: Rgb(0x9dcfd8),
        volume_inner: Rgb(0x9dcfd8),
        ws: [
            Rgb(0xf6c279),
            Rgb(0xeb6f93),
            Rgb(0x3e91b1),
            Rgb(0x9dcfd8),
            Rgb(0xc4a7e7),
        ],
    },
    Theme {
        name: "rose-pine-dawn",
        text: Rgb(0x585379),
        accent: Rgb(0x56949f),
        bg: Rgb(0xfaf3eb),
        bg_focused: (Rgb(0xf2e9de), 0.4),
        bg_unfocused: (Rgb(0x585379), 0.5),
        muted: Rgb(0xfaf3eb),
        icon: Rgb(0xb4647b),
        memory: Rgb(0x907aa8),
        cpu: Rgb(0xd7837e),
        cpu_high_usage: Rgb(0xb4647b),
        memory_high_usage: Rgb(0xb4647b),
        disk: Rgb(0x56949f),
        disk_high_usage: Rgb(0xb4647b),
        battery_good: Rgb(0x296b85),
        battery_mid: Rgb(0xea9e34),
        battery_low: Rgb(0xb4647b),
        focused_process: Rgb(0x585379),
        process: Rgb(0x9893a5),
        tiling_direction: Rgb(0xd7837e),
        click_through: Rgb(0xd7837e),
        paused: Rgb(0xd7837e),
        network: Rgb(0x585379),
        weather: Rgb(0x585379),
        keyboard: Rgb(0x585379),
        volume_start: Rgb(0xb4647b),
        volume_end: Rgb(0x56949f),
        volume_inner: Rgb(0x56949f),
        ws: [
            Rgb(0xea9e34),
            Rgb(0xb4647b),
            Rgb(0x296b85),
            Rgb(0x56949f),
            Rgb(0x907aa8),
        ],
    },
    Theme {
        name: "catppuccin-mocha",
        text: Rgb(0xcdd6f4),
        accent: Rgb(0xb4befe),
        bg: Rgb(0x1e1e2e),
        bg_focused: (Rgb(0xb4befe), 0.4),
        bg_unfocused: (Rgb(0x1e1e2e), 0.5),
        muted: Rgb(0xa6adc8),
        icon: Rgb(0xf38ba8),
        memory: Rgb(0xcba6f7),
        cpu: Rgb(0x89b4fa),
        cpu_high_usage: Rgb(0x74c7ec),
        memory_high_usage: Rgb(0x74c7ec),
        disk: Rgb(0xfab387),
        disk_high_usage: Rgb(0x74c7ec),
        battery_good: Rgb(0xa6e3a1),
        battery_mid: Rgb(0x94e2d5),
        battery_low: Rgb(0xf38ba8),
        focused_process: Rgb(0xcdd6f4),
        process: Rgb(0xa6adc8),
        tiling_direction: Rgb(0xf5e0dc),
        click_through: Rgb(0xf5e0dc),
        paused: Rgb(0xf5e0dc),
        network: Rgb(0xcdd6f4),
        weather: Rgb(0xcdd6f4),
        keyboard: Rgb(0xcdd6f4),
        volume_start: Rgb(0xcba6f7),
        volume_end: Rgb(0xf2cdcd),
        volume_inner: Rgb(0xb4befe),
        ws: [
            Rgb(0xb4befe),
            Rgb(0xcba6f7),
            Rgb(0x74c7ec),
            Rgb(0xa6e3a1),
            Rgb(0xfab387),
        ],
    },
    Theme {
        name: "catppuccin-macchiato",
        text: Rgb(0xcad3f5),
        accent: Rgb(0xb7bdf8),
        bg: Rgb(0x24273a),
        bg_focused: (Rgb(0xb7bdf8), 0.4),
        bg_unfocused: (Rgb(0x24273a), 0.5),
        muted: Rgb(0xa5adcb),
        icon: Rgb(0xed8796),
        memory: Rgb(0xc6a0f6),
        cpu: Rgb(0x8aadf4),
        cpu_high_usage: Rgb(0x7dc4e4),
        memory_high_usage: Rgb(0x7dc4e4),
        disk: Rgb(0xf5a97f),
        disk_high_usage: Rgb(0x7dc4e4),
        battery_good: Rgb(0xa6da95),
        battery_mid: Rgb(0x8bd5ca),
        battery_low: Rgb(0xed8796),
        focused_process: Rgb(0xcad3f5),
        process: Rgb(0xa5adcb),
        tiling_direction: Rgb(0xf4dbd6),
        click_through: Rgb(0xf4dbd6),
        paused: Rgb(0xf4dbd6),
        network: Rgb(0xcad3f5),
        weather: Rgb(0xcad3f5),
        keyboard: Rgb(0xcad3f5),
        volume_start: Rgb(0xc6a0f6),
        volume_end: Rgb(0xf0c6c6),
        volume_inner: Rgb(0xb7bdf8),
        ws: [
            Rgb(0xb7bdf8),
            Rgb(0xc6a0f6),
            Rgb(0x7dc4e4),
            Rgb(0xa6da95),
            Rgb(0xf5a97f),
        ],
    },
    Theme {
        name: "catppuccin-frappe",
        text: Rgb(0xc6d0f5),
        accent: Rgb(0xbabbf1),
        bg: Rgb(0x303446),
        bg_focused: (Rgb(0xbabbf1), 0.4),
        bg_unfocused: (Rgb(0x303446), 0.5),
        muted: Rgb(0xa5adce),
        icon: Rgb(0xe78284),
        memory: Rgb(0xca9ee6),
        cpu: Rgb(0x8caaee),
        cpu_high_usage: Rgb(0x85c1dc),
        memory_high_usage: Rgb(0x85c1dc),
        disk: Rgb(0xef9f76),
        disk_high_usage: Rgb(0x85c1dc),
        battery_good: Rgb(0xa6d189),
        battery_mid: Rgb(0x81c8be),
        battery_low: Rgb(0xe78284),
        focused_process: Rgb(0xc6d0f5),
        process: Rgb(0xa5adce),
        tiling_direction: Rgb(0xf2d5cf),
        click_through: Rgb(0xf2d5cf),
        paused: Rgb(0xf2d5cf),
        network: Rgb(0xc6d0f5),
        weather: Rgb(0xc6d0f5),
        keyboard: Rgb(0xc6d0f5),
        volume_start: Rgb(0xca9ee6),
        volume_end: Rgb(0xeebebe),
        volume_inner: Rgb(0xbabbf1),
        ws: [
            Rgb(0xbabbf1),
            Rgb(0xca9ee6),
            Rgb(0x85c1dc),
            Rgb(0xa6d189),
            Rgb(0xef9f76),
        ],
    },
    Theme {
        name: "catppuccin-latte",
        text: Rgb(0x4c4f69),
        accent: Rgb(0x7287fd),
        bg: Rgb(0xeff1f5),
        bg_focused: (Rgb(0x7287fd), 0.4),
        bg_unfocused: (Rgb(0xeff1f5), 0.5),
        muted: Rgb(0x6c6f85),
        icon: Rgb(0xd20f39),
        memory: Rgb(0x8839ef),
        cpu: Rgb(0x1e66f5),
        cpu_high_usage: Rgb(0x209fb5),
        memory_high_usage: Rgb(0x209fb5),
        disk: Rgb(0xfe640b),
        disk_high_usage: Rgb(0x209fb5),
        battery_good: Rgb(0x40a02b),
        battery_mid: Rgb(0x179299),
        battery_low: Rgb(0xd20f39),
        focused_process: Rgb(0x4c4f69),
        process: Rgb(0x6c6f85),
        tiling_direction: Rgb(0xdc8a78),
        click_through: Rgb(0xdc8a78),
        paused: Rgb(0xdc8a78),
        network: Rgb(0x4c4f69),
        weather: Rgb(0x4c4f69),
        keyboard: Rgb(0x4c4f69),
        volume_start: Rgb(0x8839ef),
        volume_end: Rgb(0xdd7878),
        volume_inner: Rgb(0x7287fd),
        ws: [
            Rgb(0x7287fd),
            Rgb(0x8839ef),
            Rgb(0x209fb5),
            Rgb(0x40a02b),
            Rgb(0xfe640b),
        ],
    },
    Theme {
        name: "nord",
        text: Rgb(0xeceff4),
        accent: Rgb(0x87bfcf),
        bg: Rgb(0x2f3541),
        bg_focused: (Rgb(0x4d576a), 0.4),
        bg_unfocused: (Rgb(0x2f3541), 0.5),
        muted: Rgb(0x4d576a),
        icon: Rgb(0xbe6069),
        memory: Rgb(0xb48ead),
        cpu: Rgb(0x87bfcf),
        cpu_high_usage: Rgb(0xbe6069),
        memory_high_usage: Rgb(0xbe6069),
        disk: Rgb(0xebca89),
        disk_high_usage: Rgb(0xbe6069),
        battery_good: Rgb(0xa4bf8d),
        battery_mid: Rgb(0xebca89),
        battery_low: Rgb(0xbe6069),
        focused_process: Rgb(0xeceff4),
        process: Rgb(0xd8dee9),
        tiling_direction: Rgb(0x8fbcbb),
        click_through: Rgb(0x8fbcbb),
        paused: Rgb(0x8fbcbb),
        network: Rgb(0xeceff4),
        weather: Rgb(0xeceff4),
        keyboard: Rgb(0xeceff4),
        volume_start: Rgb(0x5d81ac),
        volume_end: Rgb(0x87bfcf),
        volume_inner: Rgb(0x87bfcf),
        ws: [
            Rgb(0x87bfcf),
            Rgb(0xb48ead),
            Rgb(0xa4bf8d),
            Rgb(0xebca89),
            Rgb(0xd18771),
        ],
    },
    Theme {
        name: "material",
        text: Rgb(0xf5f5f5),
        accent: Rgb(0x4eb7ac),
        bg: Rgb(0x212121),
        bg_focused: (Rgb(0x616161), 0.4),
        bg_unfocused: (Rgb(0x212121), 0.5),
        muted: Rgb(0x9e9e9e),
        icon: Rgb(0xef5552),
        memory: Rgb(0xbb69c9),
        cpu: Rgb(0x65b5f6),
        cpu_high_usage: Rgb(0xef5552),
        memory_high_usage: Rgb(0xef5552),
        disk: Rgb(0xffd54d),
        disk_high_usage: Rgb(0xef5552),
        battery_good: Rgb(0x68bb6c),
        battery_mid: Rgb(0xffc929),
        battery_low: Rgb(0xef5552),
        focused_process: Rgb(0xf5f5f5),
        process: Rgb(0x9e9e9e),
        tiling_direction: Rgb(0x4ccfe1),
        click_through: Rgb(0x4ccfe1),
        paused: Rgb(0x4ccfe1),
        network: Rgb(0xf5f5f5),
        weather: Rgb(0xf5f5f5),
        keyboard: Rgb(0xf5f5f5),
        volume_start: Rgb(0xf06090),
        volume_end: Rgb(0x4eb7ac),
        volume_inner: Rgb(0x4eb7ac),
        ws: [
            Rgb(0x65b5f6),
            Rgb(0xbb69c9),
            Rgb(0x4eb7ac),
            Rgb(0xffd54d),
            Rgb(0xf06090),
        ],
    },
    made(
        "tau-light",
        [
            0xf6f3f0, 0x33302e, 0x7a736d, 0xd95a00, 0xc92a26, 0xd95a00, 0xb97700, 0x7d8a1e,
            0xa86400, 0xc44500, 0xb3402c,
        ],
    ),
    made(
        "nord-light",
        [
            0xe9edf3, 0x2e3440, 0x5b6880, 0x4c7fa3, 0xb0454f, 0xb8613f, 0x9a7416, 0x5c8145,
            0x3d8583, 0x4c78a8, 0x8f6389,
        ],
    ),
    made(
        "material-light",
        [
            0xfafafa, 0x263238, 0x607d8b, 0x00897b, 0xd32f2f, 0xe65100, 0xb27c00, 0x388e3c,
            0x00838f, 0x1976d2, 0x8e24aa,
        ],
    ),
    made(
        "gruvbox",
        [
            0x282828, 0xebdbb2, 0xa89984, 0xfe8019, 0xfb4934, 0xfe8019, 0xfabd2f, 0xb8bb26,
            0x8ec07c, 0x83a598, 0xd3869b,
        ],
    ),
    made(
        "gruvbox-hard",
        [
            0x1d2021, 0xebdbb2, 0xa89984, 0xfe8019, 0xfb4934, 0xfe8019, 0xfabd2f, 0xb8bb26,
            0x8ec07c, 0x83a598, 0xd3869b,
        ],
    ),
    made(
        "gruvbox-light",
        [
            0xfbf1c7, 0x3c3836, 0x7c6f64, 0xaf3a03, 0x9d0006, 0xaf3a03, 0xb57614, 0x79740e,
            0x427b58, 0x076678, 0x8f3f71,
        ],
    ),
    made(
        "tokyo-night",
        [
            0x1a1b26, 0xc0caf5, 0x787c99, 0x7aa2f7, 0xf7768e, 0xff9e64, 0xe0af68, 0x9ece6a,
            0x7dcfff, 0x7aa2f7, 0xbb9af7,
        ],
    ),
    made(
        "tokyo-night-storm",
        [
            0x24283b, 0xc0caf5, 0x8089b3, 0x7aa2f7, 0xf7768e, 0xff9e64, 0xe0af68, 0x9ece6a,
            0x7dcfff, 0x7aa2f7, 0xbb9af7,
        ],
    ),
    made(
        "tokyo-night-moon",
        [
            0x222436, 0xc8d3f5, 0x828bb8, 0x82aaff, 0xff757f, 0xff966c, 0xffc777, 0xc3e88d,
            0x86e1fc, 0x82aaff, 0xc099ff,
        ],
    ),
    made(
        "tokyo-night-day",
        [
            0xe1e2e7, 0x343b58, 0x6172b0, 0x2e7de9, 0xd2154f, 0xb15c00, 0x8c6c3e, 0x587539,
            0x007197, 0x2e7de9, 0x9854f1,
        ],
    ),
    made(
        "everforest",
        [
            0x2d353b, 0xe2d5b8, 0x9da9a0, 0xa7c080, 0xe67e80, 0xe69875, 0xdbbc7f, 0xa7c080,
            0x83c092, 0x7fbbb3, 0xd699b6,
        ],
    ),
    made(
        "everforest-light",
        [
            0xfdf6e3, 0x4a5760, 0x829181, 0x6f8500, 0xd8403c, 0xd9690f, 0xb98500, 0x6f8500,
            0x2b8a63, 0x2f7fa8, 0xc0569b,
        ],
    ),
    made(
        "kanagawa",
        [
            0x1f1f28, 0xdcd7ba, 0x938aa9, 0x7e9cd8, 0xe46876, 0xffa066, 0xe6c384, 0x98bb6c,
            0x7aa89f, 0x7e9cd8, 0x957fb8,
        ],
    ),
    made(
        "kanagawa-dragon",
        [
            0x181616, 0xc5c9c5, 0xa6a69c, 0x8ba4b0, 0xc4746e, 0xb6927b, 0xc4b28a, 0x8a9a7b,
            0x8ea4a2, 0x8ba4b0, 0xa292a3,
        ],
    ),
    made(
        "kanagawa-lotus",
        [
            0xf2ecbc, 0x43436c, 0x716e61, 0x4d699b, 0xc84053, 0xcc6d00, 0x98740f, 0x5b7a35,
            0x4e8ca2, 0x4d699b, 0xb35b79,
        ],
    ),
    made(
        "solarized",
        [
            0x002b36, 0xeee8d5, 0x93a1a1, 0x2aa198, 0xdc322f, 0xcb4b16, 0xb58900, 0x859900,
            0x2aa198, 0x268bd2, 0x8c90dc,
        ],
    ),
    made(
        "solarized-light",
        [
            0xfdf6e3, 0x073642, 0x657b83, 0x268bd2, 0xdc322f, 0xcb4b16, 0xb58900, 0x748600,
            0x23877f, 0x268bd2, 0x6c71c4,
        ],
    ),
    made(
        "dracula",
        [
            0x282a36, 0xf8f8f2, 0x8f9bc4, 0xbd93f9, 0xff5555, 0xffb86c, 0xf1fa8c, 0x50fa7b,
            0x8be9fd, 0x6fa8ff, 0xff79c6,
        ],
    ),
    made(
        "dracula-alucard",
        [
            0xfffbeb, 0x1f1f1f, 0x6c664b, 0x644ac9, 0xcb3a2a, 0xa34d14, 0x846e15, 0x14710a,
            0x036a96, 0x3a66c4, 0xa3144d,
        ],
    ),
    made(
        "one-dark",
        [
            0x282c34, 0xd7dae0, 0x8b93a3, 0x61afef, 0xe06c75, 0xd19a66, 0xe5c07b, 0x98c379,
            0x56b6c2, 0x61afef, 0xc678dd,
        ],
    ),
    made(
        "one-light",
        [
            0xfafafa, 0x383a42, 0x7c7f88, 0x4078f2, 0xe45649, 0xc1700a, 0xb07a00, 0x50a14f,
            0x0184bc, 0x4078f2, 0xa626a4,
        ],
    ),
    made(
        "quartz-smoky",
        [
            0x262120, 0xefe6e1, 0xa89a93, 0xe3b1a6, 0xe07a72, 0xe09a6a, 0xe6c07a, 0xa9b98a,
            0x9fc2bd, 0x9db3cf, 0xc9a3c0,
        ],
    ),
    made(
        "quartz-amethyst",
        [
            0x221a30, 0xece4f7, 0xa598bd, 0xc79bf2, 0xf07a9c, 0xf0a07a, 0xeccb86, 0x9fd0a0,
            0x8fd0dc, 0x93a8f5, 0xb683ea,
        ],
    ),
    made(
        "quartz-rose",
        [
            0xfbeff0, 0x4b3139, 0x8d6b76, 0xc2566f, 0xc03a4b, 0xbf6238, 0xa87511, 0x638048,
            0x3b8488, 0x5374b8, 0x9a559f,
        ],
    ),
    made(
        "midnight",
        [
            0x000000, 0xe8ecf2, 0x8b95a5, 0x5cc8ff, 0xff5f6d, 0xff9a4d, 0xffd25e, 0x5fe08a,
            0x4fe0d8, 0x5c9bff, 0xb48cff,
        ],
    ),
    made(
        "monokai",
        [
            0x232520, 0xf8f8f2, 0xa59f85, 0xa6e22e, 0xf92672, 0xfd971f, 0xe6db74, 0xa6e22e,
            0x66d9ef, 0x78b9f0, 0xae81ff,
        ],
    ),
];

/// Themes that belong together: the same colours for the dark and for the light, with one or more of either.
pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    /// The names of the presets, and what they're called beside each other.
    pub dark: &'static [(&'static str, &'static str)],
    pub light: &'static [(&'static str, &'static str)],
}

const fn palette(
    id: &'static str,
    name: &'static str,
    dark: &'static [(&'static str, &'static str)],
    light: &'static [(&'static str, &'static str)],
) -> Palette {
    Palette {
        id,
        name,
        dark,
        light,
    }
}

#[rustfmt::skip]
pub const PALETTES: &[Palette] = &[
    palette("tau", "Tau", &[("tau", "Dark")], &[("tau-light", "Light")]),
    palette("quartz", "Quartz", &[("quartz-smoky", "Smoky"), ("quartz-amethyst", "Amethyst")], &[("quartz-rose", "Rose")]),
    palette("catppuccin", "Catppuccin", &[("catppuccin-mocha", "Mocha"), ("catppuccin-macchiato", "Macchiato"), ("catppuccin-frappe", "Frappé")], &[("catppuccin-latte", "Latte")]),
    palette("rose-pine", "Rosé Pine", &[("rose-pine", "Main"), ("rose-pine-moon", "Moon")], &[("rose-pine-dawn", "Dawn")]),
    palette("tokyo-night", "Tokyo Night", &[("tokyo-night", "Night"), ("tokyo-night-storm", "Storm"), ("tokyo-night-moon", "Moon")], &[("tokyo-night-day", "Day")]),
    palette("nord", "Nord", &[("nord", "Dark")], &[("nord-light", "Light")]),
    palette("gruvbox", "Gruvbox", &[("gruvbox", "Medium"), ("gruvbox-hard", "Hard")], &[("gruvbox-light", "Light")]),
    palette("everforest", "Everforest", &[("everforest", "Dark")], &[("everforest-light", "Light")]),
    palette("kanagawa", "Kanagawa", &[("kanagawa", "Wave"), ("kanagawa-dragon", "Dragon")], &[("kanagawa-lotus", "Lotus")]),
    palette("solarized", "Solarized", &[("solarized", "Dark")], &[("solarized-light", "Light")]),
    palette("dracula", "Dracula", &[("dracula", "Dracula")], &[("dracula-alucard", "Alucard")]),
    palette("one", "One", &[("one-dark", "Dark")], &[("one-light", "Light")]),
    palette("material", "Material", &[("material", "Dark")], &[("material-light", "Light")]),
    palette("monokai", "Monokai", &[("monokai", "Dark")], &[]),
    palette("midnight", "Midnight", &[("midnight", "Dark")], &[]),
];

impl Palette {
    /// The one with a preset.
    pub fn of(preset: &str) -> Option<&'static Self> {
        PALETTES.iter().find(|palette| {
            palette
                .sides()
                .into_iter()
                .flatten()
                .any(|(name, _)| *name == preset)
        })
    }

    pub fn named(id: &str) -> Option<&'static Self> {
        PALETTES.iter().find(|palette| palette.id == id)
    }

    /// The dark ones, and the light ones.
    pub fn sides(&self) -> [&'static [(&'static str, &'static str)]; 2] {
        [self.dark, self.light]
    }

    /// Only these can go by what's behind the bar.
    pub fn has_both(&self) -> bool {
        !self.dark.is_empty() && !self.light.is_empty()
    }

    /// Its first preset of a side, or of the other if it has none.
    pub fn first(&self, light: bool) -> &'static str {
        let sides = self.sides();
        let side = sides[usize::from(light)];
        side.first()
            .or(sides[usize::from(!light)].first())
            .expect("a palette has something")
            .0
    }

    fn has(&self, light: bool, preset: &str) -> bool {
        self.sides()[usize::from(light)]
            .iter()
            .any(|(name, _)| *name == preset)
    }
}

/// Which presets are picked: the one that shows, and what was last picked of its palette for each side.
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    pub preset: String,
    /// Dark and light. Empty is the palette's first.
    pub last: [String; 2],
}

impl Picked {
    fn palette(&self) -> &'static Palette {
        Palette::of(&self.preset).expect("each preset is in a palette, as a test checks")
    }

    pub fn is_light(&self) -> bool {
        self.palette().has(true, &self.preset)
    }

    /// The preset for something dark or light behind it, if there's one.
    pub fn side(&self, light: bool) -> Option<&str> {
        let palette = self.palette();
        let last = &self.last[usize::from(light)];
        if palette.has(light, &self.preset) {
            Some(&self.preset)
        } else if palette.has(light, last) {
            Some(last)
        } else {
            palette.sides()[usize::from(light)]
                .first()
                .map(|(name, _)| *name)
        }
    }

    /// Goes to another preset, and remembers the one before if it's of the same palette.
    pub fn pick(&mut self, preset: &str) {
        let light = self.is_light();
        let before = std::mem::replace(&mut self.preset, preset.into());
        self.last[usize::from(light)] = before;
        let palette = self.palette();
        for (light, last) in [false, true].into_iter().zip(&mut self.last) {
            if !palette.has(light, last) {
                last.clear();
            }
        }
    }

    /// Changes what the settings offer: a palette, a side, or which one of a side. None if there's no such thing.
    pub fn change(&mut self, what: &str, value: &str) -> Option<()> {
        match what {
            "theme.preset" => {
                Palette::of(value)?;
                self.pick(value);
            }
            FAMILY => {
                let new = Palette::named(value)?;
                if new.id != self.palette().id {
                    self.pick(new.first(self.is_light()));
                }
            }
            SIDE => {
                let light = match value {
                    "light" => true,
                    "dark" => false,
                    _ => return None,
                };
                let to = self.side(light)?.to_owned();
                self.pick(&to);
            }
            DARK | LIGHT => {
                let light = what == LIGHT;
                if !self.palette().has(light, value) {
                    return None;
                }
                if self.is_light() == light {
                    self.pick(value);
                } else {
                    self.last[usize::from(light)] = value.into();
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// What those are set to.
    pub fn read(&self, what: &str) -> Option<&str> {
        match what {
            FAMILY => Some(self.palette().id),
            SIDE => Some(if self.is_light() { "light" } else { "dark" }),
            DARK | LIGHT => self.side(what == LIGHT),
            _ => None,
        }
    }
}

/// What the settings offer in place of the presets themselves.
pub const FAMILY: &str = "palette.family";
pub const SIDE: &str = "palette.side";
pub const DARK: &str = "palette.dark";
pub const LIGHT: &str = "palette.light";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_in_one_palette_and_on_its_side() {
        let mut all = Vec::new();
        for palette in PALETTES {
            for (light, side) in [false, true].into_iter().zip(palette.sides()) {
                for (name, _) in side {
                    let theme = crate::color::theme(name).unwrap_or_else(|| panic!("{name}"));
                    assert_eq!(theme.is_dark(), !light, "{name}");
                    all.push(*name);
                }
            }
        }
        let mut names = PRESETS.map(|theme| theme.name).to_vec();
        names.sort();
        all.sort();
        assert_eq!(all, names);
    }

    #[test]
    fn what_was_picked_of_a_side_is_kept_while_the_palette_stays() {
        let mut picked = Picked {
            preset: "tau".into(),
            last: Default::default(),
        };
        let mut change = |what, value| {
            let done = picked.change(what, value).is_some();
            (done, picked.preset.clone())
        };
        let to = |name: &str| (true, name.to_owned());
        assert_eq!(change(FAMILY, "catppuccin"), to("catppuccin-mocha"));
        assert_eq!(change(DARK, "catppuccin-frappe"), to("catppuccin-frappe"));
        assert_eq!(change(SIDE, "light"), to("catppuccin-latte"));
        assert_eq!(change(DARK, "catppuccin-macchiato"), to("catppuccin-latte"));
        assert_eq!(change(SIDE, "dark"), to("catppuccin-macchiato"));
        change(SIDE, "light");
        // The side stays with another palette, if that has it.
        assert_eq!(change(FAMILY, "rose-pine"), to("rose-pine-dawn"));
        assert_eq!(change(FAMILY, "rose-pine"), to("rose-pine-dawn"));
        assert_eq!(change(SIDE, "dark"), to("rose-pine"));
        assert_eq!(change(SIDE, "light"), to("rose-pine-dawn"));
        assert_eq!(change(FAMILY, "monokai"), to("monokai"));
        for (what, value) in [(SIDE, "light"), (SIDE, "x"), (DARK, "nord"), (FAMILY, "x")] {
            assert_eq!(change(what, value), (false, "monokai".into()));
        }
    }
}
