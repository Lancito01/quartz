//! Text and small pictures, painted with Direct2D on Windows' software device. They're small and rarely change, and a
//! hardware device would bring the graphics driver's memory with it.

use crate::outline::Shape;
use quartz_core::{color::Rgb, field::is_from_right, weather::Sky};
use std::{cell::RefCell, rc::Rc};
use windows::{
    Foundation::Size,
    Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat},
    UI::Composition::{
        CompositionBrush, CompositionDrawingSurface, CompositionGraphicsDevice, CompositionStretch,
        Compositor,
    },
    Win32::{
        Foundation::{E_POINTER, HMODULE, POINT},
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
                    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
                },
                *,
            },
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_SINGLETHREADED,
                D3D11_SDK_VERSION, D3D11CreateDevice,
            },
            DirectWrite::*,
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
        },
        System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop},
    },
};
use windows_core::{HSTRING, Interface, Result, h};
use windows_numerics::{Matrix3x2, Vector2};

const FONT: &[u8] = include_bytes!("../../../assets/figtree.woff2");

/// What painting needs, once for the whole program, as the device and the font take a few megabytes.
struct Tools {
    compositor: Compositor,
    device: CompositionGraphicsDevice,
    d2d: ID2D1Factory1,
    write: IDWriteFactory6,
    fonts: IDWriteFontCollection2,
    family: HSTRING,
    /// The installed one that was asked for instead of ours, with the collection it's in.
    chosen: RefCell<Option<(IDWriteFontCollection, HSTRING)>>,
    formats: RefCell<Vec<((u32, i32), IDWriteTextFormat)>>,
}

pub struct Painter {
    tools: Rc<Tools>,
    /// The size of a pixel at 100% scaling.
    pub scale: f32,
}

/// A text with its size known, in pixels of the screen.
pub struct Text {
    layout: IDWriteTextLayout,
    pub width: f32,
    pub height: f32,
}

/// How many units of Windows' are before a letter of a text.
fn units(text: &str, letter: usize) -> u32 {
    let before = text.chars().take(letter);
    before.map(|c| c.len_utf16() as u32).sum()
}

/// Places in a text that was made from `text`, in screen pixels from its start.
impl Text {
    /// Where a caret before this letter is.
    pub fn caret(&self, text: &str, letter: usize) -> Result<f32> {
        let (mut x, mut y, mut metrics) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe {
            self.layout.HitTestTextPosition(
                units(text, letter),
                false,
                &mut x,
                &mut y,
                &mut metrics,
            )?
        };
        Ok(x)
    }

    /// Which letter a caret put here would be before.
    pub fn letter_at(&self, text: &str, x: f32) -> Result<usize> {
        let (mut after, mut inside) = Default::default();
        let mut metrics = DWRITE_HIT_TEST_METRICS::default();
        let middle = self.height / 2.0;
        unsafe {
            self.layout
                .HitTestPoint(x, middle, &mut after, &mut inside, &mut metrics)?
        };
        let unit = metrics.textPosition + if after.as_bool() { metrics.length } else { 0 };
        let count = text.chars().count();
        Ok((0..=count)
            .find(|letter| units(text, *letter) >= unit)
            .unwrap_or(count))
    }

    /// Where these letters are, each stretch from its left and how wide. Text both ways can make several of one selection.
    pub fn stretches(&self, text: &str, from: usize, to: usize) -> Result<Vec<(f32, f32)>> {
        let (from, to) = (units(text, from), units(text, to));
        let mut all = vec![DWRITE_HIT_TEST_METRICS::default(); 64];
        let mut count = 0;
        if from >= to {
            return Ok(Vec::new());
        }
        unsafe {
            self.layout
                .HitTestTextRange(from, to - from, 0.0, 0.0, Some(&mut all), &mut count)?
        };
        let all = all.iter().take(count as usize);
        Ok(all.map(|one| (one.left, one.width)).collect())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Previous,
    Next,
    Close,
    Processor,
    Memory,
    Disk,
    Battery,
    Charging,
    Wireless,
    Offline,
    Down,
    Up,
    Earlier,
    Later,
    Muted,
    /// With this many waves, up to 2.
    Volume(u8),
    Microphone,
    MicrophoneOff,
    Camera,
    /// A box with a speaker in it.
    Speakers,
    Headphones,
    Screen,
    Plug,
    Workspaces,
    Clock,
    Music,
    Drop,
    /// A bar in pieces.
    Parts,
    Panel,
    Keyboard,
    File,
    /// A pointer that's crossed out.
    NoPointer,
    /// A triangle with an exclamation mark.
    Warning,
    /// An arrow into a tray.
    Update,
    /// Windows that fill a screen together.
    Tiles,
    /// Any window.
    Window,
    Gear,
    Lock,
    Moon,
    /// Out of a door.
    Leave,
    Restart,
    /// Back to how it was: round against the clock.
    Rewind,
    Power,
    /// Four points, as programs that think are marked.
    Spark,
    /// Where commands are typed.
    Prompt,
    Gauge,
    /// Icons in a tray.
    Tray,
    /// Up, or else down.
    Chevron(bool),
    Home,
    /// What runs in it: a timer, work, and a break.
    Timer,
    Target,
    Cup,
    /// Still to do, and done.
    Open,
    Done,
    Add,
    Stop,
    /// To the next one.
    Skip,
    /// By day or by night.
    Weather(Sky, bool),
}

/// A part of an icon, on a grid of 24.
#[derive(Clone, Copy)]
enum Stroke {
    Line(&'static [(f32, f32)]),
    /// Left, top, right, bottom, and how round its corners are.
    Box(f32, f32, f32, f32, f32),
    /// Middle, radius, and the angles it goes between, in degrees clockwise from the right.
    Arc(f32, f32, f32, f32, f32),
}

impl Icon {
    fn strokes(self) -> &'static [Stroke] {
        use Stroke::{Arc, Box, Line};
        const SPEAKER: Stroke = Line(&[
            (3.0, 9.5),
            (6.5, 9.5),
            (11.0, 5.5),
            (11.0, 18.5),
            (6.5, 14.5),
            (3.0, 14.5),
            (3.0, 9.5),
        ]);
        const MICROPHONE: Stroke = Box(9.0, 2.5, 15.0, 14.5, 3.0);
        const STAND: Stroke = Arc(12.0, 11.2, 7.0, 0.0, 180.0);
        const FOOT: Stroke = Line(&[(12.0, 18.2), (12.0, 21.5)]);
        // A cloud with something falling from it, or a larger one, each with the sun or the moon behind.
        macro_rules! cloud {
            (small, $($more:tt)*) => { &[
                Arc(6.8, 11.4, 3.3, 90.0, 265.0),
                Arc(11.3, 8.6, 4.8, 186.0, 350.0),
                Arc(16.6, 11.2, 3.5, -99.0, 90.0),
                Line(&[(6.8, 14.7), (16.6, 14.7)]),
                $($more)*
            ] };
            (large, $($more:tt)*) => { &[
                Arc(6.6, 15.2, 3.8, 90.0, 264.0),
                Arc(11.6, 11.9, 5.4, 185.0, 350.0),
                Arc(17.4, 15.0, 4.0, -97.0, 90.0),
                Line(&[(6.6, 19.0), (17.4, 19.0)]),
                $($more)*
            ] };
            (sun, $($more:tt)*) => { cloud!(small,
                Arc(18.0, 6.0, 2.2, 135.0, 435.0),
                Line(&[(18.0, 2.1), (18.0, 1.4)]),
                Line(&[(20.8, 3.2), (21.3, 2.7)]),
                Line(&[(21.9, 6.0), (22.6, 6.0)]),
                $($more)*
            ) };
            (moon, $($more:tt)*) => { cloud!(small,
                Arc(17.5, 5.8, 3.4, 195.0, 270.0),
                Arc(17.5, 5.8, 3.4, 0.0, 55.0),
                Arc(20.9, 2.4, 3.4, 90.0, 180.0),
                $($more)*
            ) };
        }
        const DROP: [Stroke; 2] = [
            Line(&[(8.6, 17.9), (7.8, 20.2)]),
            Line(&[(14.6, 17.9), (13.8, 20.2)]),
        ];
        const RAIN: [Stroke; 3] = [
            Line(&[(7.6, 17.8), (6.2, 21.8)]),
            Line(&[(12.4, 17.8), (11.0, 21.8)]),
            Line(&[(17.2, 17.8), (15.8, 21.8)]),
        ];
        const FLAKES: [Stroke; 5] = [
            Line(&[(7.0, 18.2), (7.1, 18.2)]),
            Line(&[(11.7, 18.2), (11.8, 18.2)]),
            Line(&[(16.4, 18.2), (16.5, 18.2)]),
            Line(&[(9.3, 21.6), (9.4, 21.6)]),
            Line(&[(14.0, 21.6), (14.1, 21.6)]),
        ];
        const BOLT: Stroke = Line(&[(12.8, 16.6), (10.2, 19.6), (13.4, 19.6), (10.8, 22.6)]);
        match self {
            Icon::Weather(Sky::Clear, true) => &[
                Arc(12.0, 12.0, 4.5, 0.0, 360.0),
                Line(&[(19.6, 12.0), (21.6, 12.0)]),
                Line(&[(17.4, 17.4), (18.8, 18.8)]),
                Line(&[(12.0, 19.6), (12.0, 21.6)]),
                Line(&[(6.6, 17.4), (5.2, 18.8)]),
                Line(&[(4.4, 12.0), (2.4, 12.0)]),
                Line(&[(6.6, 6.6), (5.2, 5.2)]),
                Line(&[(12.0, 4.4), (12.0, 2.4)]),
                Line(&[(17.4, 6.6), (18.8, 5.2)]),
            ],
            Icon::Weather(Sky::Clear, false) => &[
                Arc(12.0, 12.0, 8.5, 15.0, 255.0),
                Arc(15.54, 8.46, 7.4, 51.0, 219.0),
            ],
            Icon::Weather(Sky::Cloudy, true) => cloud!(
                large,
                Arc(18.3, 8.0, 2.2, 0.0, 360.0),
                Line(&[(18.3, 4.1), (18.3, 3.4)]),
                Line(&[(21.1, 5.2), (21.6, 4.7)]),
                Line(&[(22.2, 8.0), (22.9, 8.0)]),
            ),
            Icon::Weather(Sky::Cloudy, false) => cloud!(
                large,
                Arc(18.0, 8.0, 3.4, 195.0, 270.0),
                Arc(18.0, 8.0, 3.4, 0.0, 60.0),
                Arc(21.4, 4.6, 3.4, 90.0, 180.0),
            ),
            Icon::Weather(Sky::LightRain, true) => cloud!(sun, DROP[0], DROP[1],),
            Icon::Weather(Sky::LightRain, false) => cloud!(moon, DROP[0], DROP[1],),
            Icon::Weather(Sky::HeavyRain, true) => cloud!(sun, RAIN[0], RAIN[1], RAIN[2],),
            Icon::Weather(Sky::HeavyRain, false) => cloud!(moon, RAIN[0], RAIN[1], RAIN[2],),
            Icon::Weather(Sky::Snow, true) => {
                cloud!(sun, FLAKES[0], FLAKES[1], FLAKES[2], FLAKES[3], FLAKES[4],)
            }
            Icon::Weather(Sky::Snow, false) => {
                cloud!(moon, FLAKES[0], FLAKES[1], FLAKES[2], FLAKES[3], FLAKES[4],)
            }
            Icon::Weather(Sky::Thunder, true) => cloud!(sun, BOLT,),
            Icon::Weather(Sky::Thunder, false) => cloud!(moon, BOLT,),
            Icon::Processor => &[
                Box(5.0, 5.0, 19.0, 19.0, 2.5),
                Box(9.5, 9.5, 14.5, 14.5, 0.5),
                Line(&[(9.0, 2.0), (9.0, 5.0)]),
                Line(&[(15.0, 2.0), (15.0, 5.0)]),
                Line(&[(9.0, 19.0), (9.0, 22.0)]),
                Line(&[(15.0, 19.0), (15.0, 22.0)]),
                Line(&[(2.0, 9.0), (5.0, 9.0)]),
                Line(&[(2.0, 15.0), (5.0, 15.0)]),
                Line(&[(19.0, 9.0), (22.0, 9.0)]),
                Line(&[(19.0, 15.0), (22.0, 15.0)]),
            ],
            Icon::Memory => &[
                Box(2.5, 6.0, 21.5, 16.0, 2.0),
                Line(&[(7.0, 9.5), (7.0, 12.5)]),
                Line(&[(12.0, 9.5), (12.0, 12.5)]),
                Line(&[(17.0, 9.5), (17.0, 12.5)]),
                Line(&[(6.0, 16.0), (6.0, 19.0)]),
                Line(&[(12.0, 16.0), (12.0, 19.0)]),
                Line(&[(18.0, 16.0), (18.0, 19.0)]),
            ],
            Icon::Disk => &[
                Box(3.0, 5.0, 21.0, 19.0, 3.0),
                Line(&[(3.0, 13.0), (21.0, 13.0)]),
                Line(&[(7.0, 16.0), (7.1, 16.0)]),
                Line(&[(11.0, 16.0), (11.1, 16.0)]),
            ],
            Icon::Battery => &[
                Box(2.5, 7.0, 18.5, 17.0, 2.5),
                Line(&[(22.0, 11.0), (22.0, 13.0)]),
                Line(&[(6.5, 11.0), (6.5, 13.0)]),
                Line(&[(10.5, 11.0), (10.5, 13.0)]),
            ],
            Icon::Charging => &[
                Box(2.5, 7.0, 18.5, 17.0, 2.5),
                Line(&[(22.0, 11.0), (22.0, 13.0)]),
                Line(&[(11.5, 9.5), (8.5, 12.0), (12.5, 12.0), (9.5, 14.5)]),
            ],
            Icon::Wireless => &[
                Arc(12.0, 19.0, 14.0, 225.0, 315.0),
                Arc(12.0, 19.0, 9.3, 225.0, 315.0),
                Arc(12.0, 19.0, 4.7, 225.0, 315.0),
                Line(&[(12.0, 19.0), (12.1, 19.0)]),
            ],
            Icon::Offline => &[
                Arc(12.0, 12.0, 9.5, 0.0, 360.0),
                Line(&[(5.5, 5.5), (18.5, 18.5)]),
            ],
            Icon::Down => &[
                Line(&[(7.0, 6.0), (12.0, 11.0), (17.0, 6.0)]),
                Line(&[(7.0, 13.0), (12.0, 18.0), (17.0, 13.0)]),
            ],
            Icon::Up => &[
                Line(&[(7.0, 11.0), (12.0, 6.0), (17.0, 11.0)]),
                Line(&[(7.0, 18.0), (12.0, 13.0), (17.0, 18.0)]),
            ],
            Icon::Earlier => &[Line(&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)])],
            Icon::Later => &[Line(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)])],
            Icon::Muted => &[
                SPEAKER,
                Line(&[(16.0, 9.5), (21.0, 14.5)]),
                Line(&[(21.0, 9.5), (16.0, 14.5)]),
            ],
            Icon::Microphone => &[MICROPHONE, STAND, FOOT],
            Icon::MicrophoneOff => &[MICROPHONE, STAND, FOOT, Line(&[(4.0, 3.5), (20.0, 20.5)])],
            Icon::Camera => &[
                Box(2.0, 6.0, 15.5, 18.0, 3.0),
                Line(&[(15.5, 11.0), (21.5, 7.5), (21.5, 16.5), (15.5, 13.0)]),
            ],
            Icon::Speakers => &[
                Box(5.5, 2.5, 18.5, 21.5, 2.5),
                Arc(12.0, 14.5, 3.5, 0.0, 360.0),
                Line(&[(12.0, 7.0), (12.1, 7.0)]),
            ],
            Icon::Headphones => &[
                Arc(12.0, 12.5, 9.0, 180.0, 360.0),
                Line(&[(3.0, 12.5), (3.0, 16.5)]),
                Line(&[(21.0, 12.5), (21.0, 16.5)]),
                Box(3.0, 14.0, 7.5, 20.5, 2.0),
                Box(16.5, 14.0, 21.0, 20.5, 2.0),
            ],
            Icon::Screen => &[
                Box(2.5, 4.0, 21.5, 16.5, 2.5),
                Line(&[(12.0, 16.5), (12.0, 20.5)]),
                Line(&[(8.0, 20.5), (16.0, 20.5)]),
            ],
            Icon::Plug => &[
                Line(&[(8.5, 2.5), (8.5, 7.5)]),
                Line(&[(15.5, 2.5), (15.5, 7.5)]),
                Line(&[(5.0, 7.5), (19.0, 7.5)]),
                Line(&[(6.5, 7.5), (6.5, 11.5)]),
                Line(&[(17.5, 7.5), (17.5, 11.5)]),
                Arc(12.0, 11.5, 5.5, 0.0, 180.0),
                Line(&[(12.0, 17.0), (12.0, 21.5)]),
            ],
            Icon::Volume(0) => &[SPEAKER],
            Icon::Volume(1) => &[SPEAKER, Arc(12.0, 12.0, 4.5, -42.0, 42.0)],
            Icon::Volume(_) => &[
                SPEAKER,
                Arc(12.0, 12.0, 4.5, -42.0, 42.0),
                Arc(12.0, 12.0, 9.5, -42.0, 42.0),
            ],
            Icon::Workspaces => &[
                Line(&[
                    (12.0, 3.0),
                    (21.0, 8.0),
                    (12.0, 13.0),
                    (3.0, 8.0),
                    (12.0, 3.0),
                ]),
                Line(&[(3.0, 12.5), (12.0, 17.5), (21.0, 12.5)]),
                Line(&[(3.0, 17.0), (12.0, 22.0), (21.0, 17.0)]),
            ],
            Icon::Clock => &[
                Arc(12.0, 12.0, 9.5, 0.0, 360.0),
                Line(&[(12.0, 6.5), (12.0, 12.0), (15.5, 14.0)]),
            ],
            Icon::Music => &[
                Arc(6.5, 17.5, 3.0, 0.0, 360.0),
                Arc(17.5, 15.5, 3.0, 0.0, 360.0),
                Line(&[(9.5, 17.5), (9.5, 5.5), (20.5, 3.5), (20.5, 15.5)]),
            ],
            Icon::Drop => &[
                Arc(12.0, 14.0, 7.5, -30.0, 210.0),
                Line(&[(5.5, 10.25), (12.0, 2.5), (18.5, 10.25)]),
                Arc(12.0, 14.0, 3.5, 90.0, 180.0),
            ],
            Icon::Parts => &[
                Box(1.5, 7.0, 22.5, 17.0, 5.0),
                Line(&[(8.0, 7.0), (8.0, 17.0)]),
                Line(&[(16.0, 7.0), (16.0, 17.0)]),
            ],
            Icon::Panel => &[
                Box(3.0, 4.0, 21.0, 20.0, 3.0),
                Line(&[(7.0, 16.0), (17.0, 16.0)]),
            ],
            Icon::Keyboard => &[
                Box(2.0, 5.5, 22.0, 18.5, 2.5),
                Line(&[(6.0, 9.5), (6.1, 9.5)]),
                Line(&[(10.0, 9.5), (10.1, 9.5)]),
                Line(&[(14.0, 9.5), (14.1, 9.5)]),
                Line(&[(18.0, 9.5), (18.1, 9.5)]),
                Line(&[(8.0, 14.5), (16.0, 14.5)]),
            ],
            Icon::NoPointer => &[
                Line(&[
                    (7.5, 5.0),
                    (18.5, 11.0),
                    (13.5, 13.0),
                    (11.0, 18.0),
                    (7.5, 5.0),
                ]),
                Line(&[(3.5, 3.5), (20.5, 20.5)]),
            ],
            Icon::Window => &[
                Box(3.0, 4.5, 21.0, 19.5, 3.0),
                Line(&[(3.0, 9.5), (21.0, 9.5)]),
            ],
            Icon::Lock => &[
                Box(4.5, 10.5, 19.5, 21.0, 2.5),
                Arc(12.0, 7.5, 4.5, 180.0, 360.0),
                Line(&[(7.5, 7.5), (7.5, 10.5)]),
                Line(&[(16.5, 7.5), (16.5, 10.5)]),
            ],
            Icon::Moon => Icon::Weather(Sky::Clear, false).strokes(),
            Icon::Leave => &[
                Line(&[(10.0, 3.5), (4.0, 3.5), (4.0, 20.5), (10.0, 20.5)]),
                Line(&[(9.5, 12.0), (20.5, 12.0)]),
                Line(&[(16.0, 7.5), (20.5, 12.0), (16.0, 16.5)]),
            ],
            Icon::Restart => &[
                Arc(12.0, 12.0, 8.5, 0.0, 315.0),
                Line(&[(18.0, 1.5), (18.0, 6.0), (13.5, 6.0)]),
            ],
            Icon::Warning => &[
                Line(&[(12.0, 3.0), (22.0, 20.5), (2.0, 20.5), (12.0, 3.0)]),
                Line(&[(12.0, 9.5), (12.0, 14.0)]),
                Line(&[(12.0, 17.3), (12.0, 17.5)]),
            ],
            Icon::Update => &[
                Line(&[(12.0, 3.0), (12.0, 15.0)]),
                Line(&[(7.0, 10.5), (12.0, 15.5), (17.0, 10.5)]),
                Line(&[(4.0, 16.5), (4.0, 20.5), (20.0, 20.5), (20.0, 16.5)]),
            ],
            Icon::Rewind => &[
                Arc(12.0, 12.0, 8.5, -135.0, 180.0),
                Line(&[(6.0, 1.5), (6.0, 6.0), (10.5, 6.0)]),
            ],
            Icon::Power => &[
                Arc(12.0, 13.0, 8.5, -52.0, 232.0),
                Line(&[(12.0, 2.5), (12.0, 11.5)]),
            ],
            Icon::Gear => &[
                Line(&[
                    (9.7, 2.7),
                    (14.3, 2.7),
                    (14.1, 5.0),
                    (15.4, 5.6),
                    (16.9, 3.8),
                    (20.2, 7.1),
                    (18.4, 8.6),
                    (19.0, 9.9),
                    (21.3, 9.7),
                    (21.3, 14.3),
                    (19.0, 14.1),
                    (18.4, 15.4),
                    (20.2, 16.9),
                    (16.9, 20.2),
                    (15.4, 18.4),
                    (14.1, 19.0),
                    (14.3, 21.3),
                    (9.7, 21.3),
                    (9.9, 19.0),
                    (8.6, 18.4),
                    (7.1, 20.2),
                    (3.8, 16.9),
                    (5.6, 15.4),
                    (5.0, 14.1),
                    (2.7, 14.3),
                    (2.7, 9.7),
                    (5.0, 9.9),
                    (5.6, 8.6),
                    (3.8, 7.1),
                    (7.1, 3.8),
                    (8.6, 5.6),
                    (9.9, 5.0),
                    (9.7, 2.7),
                ]),
                Arc(12.0, 12.0, 3.0, 0.0, 360.0),
            ],
            Icon::Spark => &[Line(&[
                (12.0, 2.5),
                (14.3, 9.7),
                (21.5, 12.0),
                (14.3, 14.3),
                (12.0, 21.5),
                (9.7, 14.3),
                (2.5, 12.0),
                (9.7, 9.7),
                (12.0, 2.5),
            ])],
            Icon::Prompt => &[
                Line(&[(4.0, 5.5), (10.5, 12.0), (4.0, 18.5)]),
                Line(&[(12.5, 18.5), (20.5, 18.5)]),
            ],
            Icon::Tiles => &[
                Box(3.0, 4.0, 11.0, 20.0, 2.0),
                Box(14.5, 4.0, 21.0, 10.5, 2.0),
                Box(14.5, 14.0, 21.0, 20.0, 2.0),
            ],
            Icon::Gauge => &[
                Arc(12.0, 13.5, 9.0, 150.0, 390.0),
                Line(&[(12.0, 13.5), (16.0, 8.5)]),
            ],
            // One to put letters in.
            Icon::Tray => &[
                Line(&[
                    (3.5, 13.0),
                    (6.5, 5.5),
                    (17.5, 5.5),
                    (20.5, 13.0),
                    (20.5, 18.5),
                    (3.5, 18.5),
                    (3.5, 13.0),
                ]),
                Line(&[
                    (3.5, 13.0),
                    (8.5, 13.0),
                    (10.0, 15.5),
                    (14.0, 15.5),
                    (15.5, 13.0),
                    (20.5, 13.0),
                ]),
            ],
            Icon::Home => &[
                Line(&[(3.0, 11.5), (12.0, 3.5), (21.0, 11.5)]),
                Line(&[(5.5, 9.5), (5.5, 20.5), (18.5, 20.5), (18.5, 9.5)]),
                Line(&[(10.0, 20.5), (10.0, 14.5), (14.0, 14.5), (14.0, 20.5)]),
            ],
            Icon::Timer => &[
                Arc(12.0, 13.5, 8.0, 0.0, 360.0),
                Line(&[(12.0, 13.5), (12.0, 9.0)]),
                Line(&[(9.5, 2.5), (14.5, 2.5)]),
                Line(&[(12.0, 2.5), (12.0, 5.5)]),
            ],
            Icon::Target => &[
                Arc(12.0, 12.0, 9.0, 0.0, 360.0),
                Arc(12.0, 12.0, 4.5, 0.0, 360.0),
                Line(&[(12.0, 12.0), (12.1, 12.0)]),
            ],
            Icon::Cup => &[
                Line(&[
                    (4.5, 9.0),
                    (4.5, 16.0),
                    (7.5, 19.5),
                    (13.0, 19.5),
                    (16.0, 16.0),
                    (16.0, 9.0),
                    (4.5, 9.0),
                ]),
                Arc(16.0, 12.5, 3.2, -90.0, 90.0),
                Line(&[(8.0, 3.0), (8.0, 5.5)]),
                Line(&[(12.5, 3.0), (12.5, 5.5)]),
            ],
            Icon::Open => &[Arc(12.0, 12.0, 9.0, 0.0, 360.0)],
            Icon::Done => &[
                Arc(12.0, 12.0, 9.0, 0.0, 360.0),
                Line(&[(7.8, 12.3), (10.8, 15.2), (16.2, 9.2)]),
            ],
            Icon::Add => &[
                Line(&[(12.0, 5.0), (12.0, 19.0)]),
                Line(&[(5.0, 12.0), (19.0, 12.0)]),
            ],
            Icon::Stop => &[Box(6.5, 6.5, 17.5, 17.5, 2.0)],
            Icon::Skip => &[
                Line(&[(5.0, 6.0), (11.0, 12.0), (5.0, 18.0)]),
                Line(&[(12.5, 6.0), (18.5, 12.0), (12.5, 18.0)]),
            ],
            Icon::Chevron(true) => &[Line(&[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)])],
            Icon::Chevron(false) => &[Line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)])],
            Icon::File => &[
                Line(&[(8.0, 6.5), (3.0, 12.0), (8.0, 17.5)]),
                Line(&[(16.0, 6.5), (21.0, 12.0), (16.0, 17.5)]),
                Line(&[(13.5, 4.5), (10.5, 19.5)]),
            ],
            _ => &[],
        }
    }
}

impl Painter {
    pub fn new(compositor: &Compositor, scale: f32) -> Result<Self> {
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice = d3d.ok_or(E_POINTER)?.cast()?;
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device = d2d.CreateDevice(&dxgi)?;
            let device = compositor
                .cast::<ICompositorInterop>()?
                .CreateGraphicsDevice(&device)?;

            let write: IDWriteFactory6 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let (fonts, family) = load_font(&write)?;
            let tools = Tools {
                compositor: compositor.clone(),
                device,
                d2d,
                write,
                fonts,
                family,
                chosen: RefCell::default(),
                formats: RefCell::default(),
            };
            Ok(Self {
                tools: Rc::new(tools),
                scale,
            })
        }
    }

    /// Another one for this scale, with the same tools.
    pub fn at(&self, scale: f32) -> Self {
        Self {
            tools: self.tools.clone(),
            scale,
        }
    }

    pub fn px(&self, length: f32) -> f32 {
        (length * self.scale).round()
    }

    /// The fonts of Windows, and those installed for this user.
    fn installed(&self) -> Result<IDWriteFontCollection> {
        let mut fonts = None;
        unsafe {
            self.tools
                .write
                .cast::<IDWriteFactory>()?
                .GetSystemFontCollection(&mut fonts, false)?;
        }
        fonts.ok_or_else(|| E_POINTER.into())
    }

    /// The names of the installed font families, in order.
    pub fn families(&self) -> Result<Vec<String>> {
        let fonts = self.installed()?;
        let mut all = Vec::new();
        for index in 0..unsafe { fonts.GetFontFamilyCount() } {
            let names = unsafe { fonts.GetFontFamily(index)?.GetFamilyNames()? };
            let (mut at, mut there) = (0, Default::default());
            unsafe { names.FindLocaleName(h!("en-us"), &mut at, &mut there)? };
            let at = if there.as_bool() { at } else { 0 };
            let mut name = vec![0; unsafe { names.GetStringLength(at)? } as usize + 1];
            unsafe { names.GetString(at, &mut name)? };
            all.push(String::from_utf16_lossy(&name[..name.len() - 1]));
        }
        all.sort_by_key(|name| name.to_lowercase());
        all.dedup();
        Ok(all)
    }

    /// Whether a font has letters, so that its name can be written in it.
    pub fn has_letters(&self, family: &str) -> bool {
        let look = || -> Result<bool> {
            let fonts = self.installed()?;
            let (mut at, mut there) = (0, Default::default());
            unsafe {
                fonts.FindFamilyName(&HSTRING::from(family), &mut at, &mut there)?;
                if !there.as_bool() {
                    return Ok(false);
                }
                let font = fonts.GetFontFamily(at)?.GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )?;
                let has = |letter: char| font.HasCharacter(letter as u32);
                Ok(!font.IsSymbolFont().as_bool()
                    && family
                        .chars()
                        .all(|letter| has(letter).is_ok_and(|has| has.as_bool())))
            }
        };
        look().unwrap_or(false)
    }

    /// Writes everything in this family from now on, for all painters of this one's tools. Empty is ours. False, and ours,
    /// if it isn't installed.
    pub fn set_family(&self, name: &str) -> bool {
        let found = || -> Option<(IDWriteFontCollection, HSTRING)> {
            let fonts = self.installed().ok()?;
            let family = HSTRING::from(name);
            let (mut at, mut there) = (0, Default::default());
            unsafe { fonts.FindFamilyName(&family, &mut at, &mut there).ok()? };
            there.as_bool().then_some((fonts, family))
        };
        let chosen = (!name.is_empty()).then(found).flatten();
        let ok = name.is_empty() || chosen.is_some();
        let before = self
            .tools
            .chosen
            .borrow()
            .as_ref()
            .map(|(_, name)| name.clone());
        if before != chosen.as_ref().map(|(_, name)| name.clone()) {
            *self.tools.chosen.borrow_mut() = chosen;
            self.tools.formats.borrow_mut().clear();
        }
        ok
    }

    fn format(&self, size: f32, weight: DWRITE_FONT_WEIGHT) -> Result<IDWriteTextFormat> {
        let key = ((size * 64.0) as u32, weight.0);
        if let Some((_, format)) = self.tools.formats.borrow().iter().find(|(k, _)| *k == key) {
            return Ok(format.clone());
        }
        let chosen = self.tools.chosen.borrow();
        let ours = self.tools.fonts.cast::<IDWriteFontCollection>()?;
        let (fonts, family) = chosen
            .as_ref()
            .map_or((&ours, &self.tools.family), |(fonts, family)| {
                (fonts, family)
            });
        let format = unsafe {
            self.tools
                .write
                .cast::<IDWriteFactory>()?
                .CreateTextFormat(
                    family,
                    fonts,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    h!(""),
                )?
        };
        unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)? };
        self.tools.formats.borrow_mut().push((key, format.clone()));
        Ok(format)
    }

    /// One line, with digits of one width so that a clock doesn't shake.
    pub fn text(&self, text: &str, size: f32, bold: bool) -> Result<Text> {
        self.text_in(None, text, size, bold)
    }

    /// The same in an installed font of this name.
    pub fn text_in(&self, family: Option<&str>, text: &str, size: f32, bold: bool) -> Result<Text> {
        // Titles can hold anything, and a line break would hide the rest.
        let units: Vec<u16> = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(512)
            .collect::<String>()
            .encode_utf16()
            .collect();
        unsafe {
            let weight = if bold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_MEDIUM
            };
            let layout = self.tools.write.CreateTextLayout(
                &units,
                &self.format(size * self.scale, weight)?,
                1e5,
                1e4,
            )?;
            let typography = self.tools.write.CreateTypography()?;
            typography.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            layout.SetTypography(
                &typography,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: units.len() as u32,
                },
            )?;
            if let Some(family) = family {
                let all = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: units.len() as u32,
                };
                layout.SetFontCollection(&self.installed()?, all)?;
                layout.SetFontFamilyName(&HSTRING::from(family), all)?;
            }
            // One that's read from the right has its stops and brackets there too. It still starts where it's put.
            if is_from_right(text) {
                layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(Text {
                layout,
                width: metrics.widthIncludingTrailingWhitespace.ceil(),
                height: metrics.height.ceil(),
            })
        }
    }

    /// A surface of this many screen pixels, painted by `draw`.
    pub fn surface(
        &self,
        width: f32,
        height: f32,
        draw: impl FnOnce(&Canvas) -> Result<()>,
    ) -> Result<CompositionDrawingSurface> {
        let size = Size {
            Width: width.max(1.0).ceil(),
            Height: height.max(1.0).ceil(),
        };
        let surface = self.tools.device.CreateDrawingSurface(
            size,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        unsafe {
            let mut offset = POINT::default();
            let context: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
            // The surface is a part of a bigger one that others share.
            let origin = Vector2 {
                X: offset.x as f32,
                Y: offset.y as f32,
            };
            context.SetDpi(96.0, 96.0);
            context.SetTransform(&Matrix3x2::translation(origin.X, origin.Y));
            context.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: size.Width,
                    bottom: size.Height,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
            context.Clear(None);
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let drawn = draw(&Canvas {
                context: &context,
                painter: self,
            });
            context.PopAxisAlignedClip();
            interop.EndDraw()?;
            drawn?;
        }
        Ok(surface)
    }

    /// The surface as it is, from its top left corner.
    pub fn brush(
        &self,
        surface: &CompositionDrawingSurface,
    ) -> Result<windows::UI::Composition::CompositionSurfaceBrush> {
        let brush = self
            .tools
            .compositor
            .CreateSurfaceBrushWithSurface(surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        Ok(brush)
    }

    pub fn text_brush(&self, text: &Text, color: Rgb) -> Result<CompositionBrush> {
        self.brush(&self.surface(text.width, text.height, |canvas| {
            canvas.text(text, 0.0, 0.0, color)
        })?)?
        .cast()
    }

    /// A line through these points, back to the first one if it's closed.
    pub fn path(&self, points: &[Vector2], closed: bool) -> Result<ID2D1Geometry> {
        unsafe {
            let path = self.tools.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&points[1..]);
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close()?;
            path.cast()
        }
    }

    /// An upright bar with round ends, which keep their shape at any height.
    pub fn bar(&self, compositor: &Compositor, width: f32, color: Rgb) -> Result<CompositionBrush> {
        let surface = self.surface(width, width + 2.0, |canvas| {
            let half = width / 2.0;
            let shape = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: width,
                    bottom: width + 2.0,
                },
                radiusX: half,
                radiusY: half,
            };
            unsafe {
                canvas
                    .context
                    .FillRoundedRectangle(&shape, &canvas.solid(color, 1.0)?)
            };
            Ok(())
        })?;
        let brush = self.brush(&surface)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        let nine = compositor.CreateNineGridBrush()?;
        nine.SetSource(&brush)?;
        nine.SetTopInset(width / 2.0)?;
        nine.SetBottomInset(width / 2.0)?;
        nine.cast()
    }

    pub fn picture(
        &self,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> Result<CompositionDrawingSurface> {
        assert_eq!(bgra.len(), width as usize * height as usize * 4);
        self.surface(width as f32, height as f32, |canvas| unsafe {
            let properties = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let size = D2D_SIZE_U { width, height };
            let bitmap = canvas.context.CreateBitmap(
                size,
                Some(bgra.as_ptr().cast()),
                width * 4,
                &properties,
            )?;
            canvas.context.DrawBitmap(
                &bitmap,
                None,
                1.0,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
                None,
            );
            Ok(())
        })
    }
}

fn load_font(write: &IDWriteFactory6) -> Result<(IDWriteFontCollection2, HSTRING)> {
    unsafe {
        let unpacked = write.UnpackFontFile(
            DWRITE_CONTAINER_TYPE_WOFF2,
            FONT.as_ptr().cast(),
            FONT.len() as u32,
        )?;
        let size = unpacked.GetFileSize()?;
        let (mut data, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
        unpacked.ReadFileFragment(&mut data, 0, size, &mut context)?;
        let loader = write.CreateInMemoryFontFileLoader()?;
        write.RegisterFontFileLoader(&loader)?;
        // Without an owner the loader makes its own copy.
        let file = loader.CreateInMemoryFontFileReference(write, data, size as u32, None);
        unpacked.ReleaseFileFragment(context);
        let builder = write.CreateFontSetBuilder()?;
        builder
            .cast::<IDWriteFontSetBuilder1>()?
            .AddFontFile(&file?)?;
        let fonts = write.CreateFontCollectionFromFontSet(
            &builder.CreateFontSet()?,
            DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC,
        )?;
        let names = fonts.GetFontFamily(0)?.GetFamilyNames()?;
        let mut name = vec![0; names.GetStringLength(0)? as usize + 1];
        names.GetString(0, &mut name)?;
        Ok((fonts, HSTRING::from_wide(&name[..name.len() - 1])))
    }
}

fn d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
    let [r, g, b] = rgb.channels();
    D2D1_COLOR_F { r, g, b, a: alpha }
}

pub struct Canvas<'a> {
    context: &'a ID2D1DeviceContext,
    painter: &'a Painter,
}

impl Canvas<'_> {
    fn solid(&self, rgb: Rgb, alpha: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe {
            self.context
                .CreateSolidColorBrush(&d2d_color(rgb, alpha), None)
        }
    }

    pub fn text(&self, text: &Text, x: f32, y: f32, color: Rgb) -> Result<()> {
        let brush = self.solid(color, 1.0)?;
        unsafe {
            self.context.DrawTextLayout(
                Vector2 { X: x, Y: y },
                &text.layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            )
        };
        Ok(())
    }

    /// The logo: a window with the bar's three islands at its bottom, as in `assets/logo.svg`.
    pub fn logo(&self, size: f32, [from, to, on]: [Rgb; 3]) -> Result<()> {
        let unit = size / 32.0;
        let round = |x: f32, y: f32, width: f32, height: f32, radius: f32| D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x * unit,
                top: y * unit,
                right: (x + width) * unit,
                bottom: (y + height) * unit,
            },
            radiusX: radius * unit,
            radiusY: radius * unit,
        };
        let stop = |position, rgb| D2D1_GRADIENT_STOP {
            position,
            color: d2d_color(rgb, 1.0),
        };
        unsafe {
            let stops = self.context.CreateGradientStopCollection(
                &[stop(0.0, from), stop(1.0, to)],
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            )?;
            let corner = |at: f32| Vector2 {
                X: at * unit,
                Y: at * unit,
            };
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: corner(2.0),
                endPoint: corner(30.0),
            };
            let body = self
                .context
                .CreateLinearGradientBrush(&ends, None, &stops)?;
            self.context
                .FillRoundedRectangle(&round(2.0, 2.0, 28.0, 28.0, 7.0), &body);
            let ink = self
                .context
                .CreateSolidColorBrush(&d2d_color(on, 1.0), None)?;
            for (x, width) in [(6.0, 4.0), (12.0, 8.0), (22.0, 4.0)] {
                self.context
                    .FillRoundedRectangle(&round(x, 22.0, width, 4.0, 2.0), &ink);
            }
        }
        Ok(())
    }

    /// A gradient over the whole surface, across or down it. Stops are places and opacities of `rgb`.
    pub fn gradient(
        &self,
        width: f32,
        height: f32,
        down: bool,
        rgb: Rgb,
        stops: &[(f32, f32)],
    ) -> Result<()> {
        let brush =
            self.gradient_brush(if down { (0.0, height) } else { (width, 0.0) }, rgb, stops)?;
        unsafe {
            self.context.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: width,
                    bottom: height,
                },
                &brush,
            )
        };
        Ok(())
    }

    fn gradient_brush(
        &self,
        end: (f32, f32),
        rgb: Rgb,
        stops: &[(f32, f32)],
    ) -> Result<ID2D1LinearGradientBrush> {
        let stops: Vec<_> = stops
            .iter()
            .map(|&(position, alpha)| D2D1_GRADIENT_STOP {
                position,
                color: d2d_color(rgb, alpha),
            })
            .collect();
        unsafe {
            let stops = self.context.CreateGradientStopCollection(
                &stops,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            )?;
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2::default(),
                endPoint: Vector2 { X: end.0, Y: end.1 },
            };
            self.context.CreateLinearGradientBrush(&ends, None, &stops)
        }
    }

    /// A line just inside a rounded box that fills the surface, with these opacities at its top and bottom.
    pub fn rim(
        &self,
        width: f32,
        height: f32,
        radius: f32,
        line: f32,
        rgb: Rgb,
        top: f32,
        bottom: f32,
    ) -> Result<()> {
        let brush = self.gradient_brush(
            (0.0, height),
            rgb,
            &[(0.0, top), (0.5, bottom), (1.0, bottom)],
        )?;
        let half = line / 2.0;
        let shape = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: half,
                top: half,
                right: width - half,
                bottom: height - half,
            },
            radiusX: radius - half,
            radiusY: radius - half,
        };
        unsafe {
            self.context
                .DrawRoundedRectangle(&shape, &brush, line, None)
        };
        Ok(())
    }

    /// A soft shadow `spread` around a shape, left out where the shape itself is, as glass would show it. It starts at `at`.
    pub fn shadow(
        &self,
        shape: &Shape,
        at: (f32, f32),
        size: (f32, f32),
        spread: f32,
        alpha: f32,
    ) -> Result<()> {
        for step in 0..spread.ceil() as i32 {
            let out = step as f32 + 0.5;
            let fade = 1.0 - out / spread;
            let brush = self.solid(Rgb(0), alpha * fade * fade)?;
            self.line(shape, at, size, out, &brush, 1.0)?;
        }
        Ok(())
    }

    /// A line just inside a shape, with these opacities at its top and bottom. None is at an edge it hangs from.
    pub fn shape_rim(
        &self,
        shape: &Shape,
        at: (f32, f32),
        size: (f32, f32),
        line: f32,
        rgb: Rgb,
        (top, bottom): (f32, f32),
    ) -> Result<()> {
        let stops = [(0.0, top), (0.5, bottom), (1.0, bottom)];
        let brush = self.gradient_brush((0.0, size.1), rgb, &stops)?;
        self.line(shape, at, size, -line / 2.0, &brush, line)
    }

    fn line(
        &self,
        shape: &Shape,
        at: (f32, f32),
        size: (f32, f32),
        out: f32,
        brush: &ID2D1Brush,
        width: f32,
    ) -> Result<()> {
        let mut points = shape.points(size.0, size.1, out);
        for point in &mut points {
            point.X += at.0;
            point.Y += at.1;
        }
        let path = self.painter.path(&points, shape.edge.is_none())?;
        unsafe { self.context.DrawGeometry(&path, brush, width, None) };
        Ok(())
    }

    pub fn fill(&self, points: &[Vector2], rgb: Rgb, alpha: f32) -> Result<()> {
        let (path, brush) = (self.painter.path(points, true)?, self.solid(rgb, alpha)?);
        unsafe { self.context.FillGeometry(&path, &brush, None) };
        Ok(())
    }

    /// A line through these points, with round turns.
    pub fn stroke(&self, points: &[Vector2], rgb: Rgb, width: f32) -> Result<()> {
        let (path, brush) = (self.painter.path(points, false)?, self.solid(rgb, 1.0)?);
        unsafe {
            let round = self.painter.tools.d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    ..Default::default()
                },
                None,
            )?;
            self.context.DrawGeometry(&path, &brush, width, &round)
        };
        Ok(())
    }

    /// An icon in a box of `size`.
    pub fn icon(&self, icon: Icon, x: f32, y: f32, size: f32, color: Rgb) -> Result<()> {
        // On a grid of 24, like the icons neosoft has. Corners are rounded by the line around them.
        let shapes: &[&[(f32, f32)]] = match icon {
            Icon::Play => &[&[(7.0, 4.5), (19.0, 12.0), (7.0, 19.5)]],
            Icon::Pause => &[
                &[(6.5, 5.0), (9.0, 5.0), (9.0, 19.0), (6.5, 19.0)],
                &[(15.0, 5.0), (17.5, 5.0), (17.5, 19.0), (15.0, 19.0)],
            ],
            Icon::Previous => &[
                &[(18.5, 5.0), (18.5, 19.0), (8.5, 12.0)],
                &[(5.0, 5.5), (5.2, 5.5), (5.2, 18.5), (5.0, 18.5)],
            ],
            Icon::Close => &[&[(6.0, 6.0), (18.0, 18.0)], &[(18.0, 6.0), (6.0, 18.0)]],
            Icon::Next => &[
                &[(5.5, 5.0), (15.5, 12.0), (5.5, 19.0)],
                &[(18.8, 5.5), (19.0, 5.5), (19.0, 18.5), (18.8, 18.5)],
            ],
            _ => &[],
        };
        let brush = self.solid(color, 1.0)?;
        let unit = size / 24.0;
        unsafe {
            let round = self.painter.tools.d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    ..Default::default()
                },
                None,
            )?;
            for stroke in icon.strokes() {
                let line = |points: &[(f32, f32)]| -> Result<()> {
                    let path = self.painter.tools.d2d.CreatePathGeometry()?;
                    let sink = path.Open()?;
                    let point = |&(px, py): &(f32, f32)| Vector2 {
                        X: x + px * unit,
                        Y: y + py * unit,
                    };
                    sink.BeginFigure(point(&points[0]), D2D1_FIGURE_BEGIN_HOLLOW);
                    points[1..].iter().for_each(|p| sink.AddLine(point(p)));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    sink.Close()?;
                    self.context.DrawGeometry(&path, &brush, 2.0 * unit, &round);
                    Ok(())
                };
                match *stroke {
                    Stroke::Line(points) => line(points)?,
                    Stroke::Box(left, top, right, bottom, radius) => {
                        let rect = D2D_RECT_F {
                            left: x + left * unit,
                            top: y + top * unit,
                            right: x + right * unit,
                            bottom: y + bottom * unit,
                        };
                        let shape = D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: radius * unit,
                            radiusY: radius * unit,
                        };
                        self.context
                            .DrawRoundedRectangle(&shape, &brush, 2.0 * unit, None);
                    }
                    Stroke::Arc(cx, cy, radius, from, to) => {
                        let point = |i: u8| {
                            let (sin, cos) = (from + (to - from) * f32::from(i) / 40.0)
                                .to_radians()
                                .sin_cos();
                            (cx + radius * cos, cy + radius * sin)
                        };
                        line(&(0..=40).map(point).collect::<Vec<_>>())?;
                    }
                }
            }
            for shape in shapes {
                let path = self.painter.tools.d2d.CreatePathGeometry()?;
                let sink = path.Open()?;
                let point = |&(px, py): &(f32, f32)| Vector2 {
                    X: x + px * unit,
                    Y: y + py * unit,
                };
                sink.BeginFigure(point(&shape[0]), D2D1_FIGURE_BEGIN_FILLED);
                shape[1..].iter().for_each(|p| sink.AddLine(point(p)));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                self.context.FillGeometry(&path, &brush, None);
                self.context.DrawGeometry(&path, &brush, 2.0 * unit, &round);
            }
        }
        Ok(())
    }
}
