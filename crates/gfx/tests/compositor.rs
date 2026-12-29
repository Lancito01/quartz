//! Everything on a real compositor, which checks effects and animations as it takes them. Nothing is shown.

use quartz_core::{color::Rgb, presets::PRESETS, settings::Edge, turntable::Turntable};
use quartz_gfx::{
    effects,
    glass::{Island, Material},
    moves::{self, Mover, Sprung, X},
    outline::Shape,
    paint::{Icon, Painter},
    shapes::{Ring, Round},
};
use windows::{
    System::DispatcherQueueController,
    UI::Composition::{CompositionBrush, Compositor},
    Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    },
};
use windows_core::{Interface, h};

fn compositor() -> (DispatcherQueueController, Compositor) {
    let options = DispatcherQueueOptions {
        dwSize: size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_NONE,
    };
    (
        unsafe { CreateDispatcherQueueController(options) }.unwrap(),
        Compositor::new().unwrap(),
    )
}

#[test]
fn effects_are_accepted() {
    let (_queue, compositor) = compositor();
    let behind: CompositionBrush = compositor.CreateBackdropBrush().unwrap().cast().unwrap();
    let other: CompositionBrush = compositor.CreateColorBrush().unwrap().cast().unwrap();
    let input = || effects::input("a").unwrap();
    let theme = PRESETS[0];
    let over = effects::over(effects::fill(theme.bg).unwrap(), input()).unwrap();
    let text = effects::readable(effects::blur(over, 1.5).unwrap(), Rgb(0), Rgb(0xffffff)).unwrap();
    let masked = effects::mask(text, effects::input("b").unwrap()).unwrap();
    effects::brush(&compositor, &masked, &[("a", &behind), ("b", &other)]).unwrap();
    effects::brush(
        &compositor,
        &effects::saturate(input(), 1.5).unwrap(),
        &[("a", &behind)],
    )
    .unwrap();
}

#[test]
fn islands_of_every_material_move() {
    let (_queue, compositor) = compositor();
    let painter = Painter::new(&compositor, 1.5).unwrap();
    let mover = Mover::new(compositor);
    let picture = painter
        .brush(&painter.picture(4, 2, &[128; 32]).unwrap())
        .unwrap();
    let tint = Rgb(0x262626);
    let rounded = Shape::rounded(20.0);
    let hanging = Shape {
        edge: Some(Edge::Top),
        flare: 20.0,
        ..rounded
    };
    let cut = Shape {
        curves: [false, true],
        ..rounded
    };
    for shape in [rounded, hanging, cut] {
        for material in [
            Material::Solid(tint),
            Material::Live {
                level: (0.5, 0.0),
                tint,
                alpha: 0.5,
            },
            Material::Wallpaper {
                brush: picture.clone(),
                level: (0.6, 0.4),
                tint,
                alpha: 0.5,
            },
        ] {
            let mut island = Island::new(
                &mover,
                &painter,
                material,
                (10.0, 100.0),
                (5.0, 40.0),
                shape,
            )
            .unwrap();
            island.go(50.0, 300.0, &mover).unwrap();
            island.go(20.0, 30.0, &mover).unwrap();
            assert_eq!((island.x.target(), island.width.target()), (20.0, 30.0));
        }
    }
}

#[test]
fn animations_are_accepted() {
    let (_queue, compositor) = compositor();
    let mut mover = Mover::new(compositor.clone());
    let visual = compositor.CreateSpriteVisual().unwrap();
    let object = visual.cast().unwrap();
    let brush = compositor.CreateSurfaceBrush().unwrap().cast().unwrap();
    let mut table = Turntable::default();
    // At rest, starting, stopping halfway through that, and at full speed.
    for (on, at) in [
        (false, 0.0),
        (true, 0.0),
        (false, 0.2),
        (true, 0.3),
        (true, 9.0),
    ] {
        table.turn(on, at);
        moves::spin(&brush, h!("RotationAngle"), &table, &mover).unwrap();
    }
    table.restart(true, 20.0);
    moves::spin(&brush, h!("RotationAngle"), &table, &mover).unwrap();
    for overflow in [1.0, 300.0] {
        moves::scroll(&brush, X, overflow, &mover).unwrap();
    }
    let mut x = Sprung::new(object, X, 0.0, &mover).unwrap();
    x.go(100.0, &mover).unwrap();
    mover.animate = false;
    x.go(50.0, &mover).unwrap();
    assert_eq!(x.target(), 50.0);
}

#[test]
fn text_is_measured_in_figtree() {
    let (_queue, compositor) = compositor();
    let painter = Painter::new(&compositor, 1.0).unwrap();
    let width = |text: &str| painter.text(text, 14.0, false).unwrap().width;
    // A clock must not change width with its digits, which only the font's own tabular digits give.
    assert_eq!(width("11:11"), width("08:38"));
    assert!(width("wide text") > width("text"));
    let double = Painter::new(&compositor, 2.0)
        .unwrap()
        .text("Text", 14.0, false)
        .unwrap();
    assert!((double.width - 2.0 * width("Text")).abs() <= 2.0);
    // Other scripts, line breaks and nothing at all are all titles.
    for title in [
        "",
        "日本語のタイトル",
        "مرحبا",
        "a\nb\0c",
        "🎵 song",
        &"long ".repeat(1000),
    ] {
        let text = painter.text(title, 14.0, true).unwrap();
        painter.text_brush(&text, Rgb(0xffffff)).unwrap();
        assert!(text.height < 40.0, "{title:?} has more than one line");
    }
}

#[test]
fn icons_and_bars_are_painted() {
    let (_queue, compositor) = compositor();
    let painter = Painter::new(&compositor, 1.0).unwrap();
    for icon in [
        Icon::Play,
        Icon::Pause,
        Icon::Previous,
        Icon::Next,
        Icon::Close,
        Icon::Processor,
        Icon::Memory,
        Icon::Disk,
        Icon::Battery,
        Icon::Charging,
        Icon::Wireless,
        Icon::Offline,
        Icon::Down,
        Icon::Up,
        Icon::Muted,
        Icon::Volume(0),
        Icon::Volume(1),
        Icon::Volume(2),
        Icon::Speakers,
        Icon::Headphones,
        Icon::Screen,
        Icon::Plug,
        Icon::Workspaces,
        Icon::Clock,
        Icon::Music,
        Icon::Drop,
        Icon::Parts,
        Icon::Panel,
        Icon::Keyboard,
        Icon::NoPointer,
        Icon::File,
    ] {
        painter
            .surface(16.0, 16.0, |canvas| {
                canvas.icon(icon, 0.0, 0.0, 16.0, Rgb(0xffffff))
            })
            .unwrap();
    }
    painter.bar(&compositor, 4.0, Rgb(0xff0000)).unwrap();
    assert!(painter.surface(0.0, 0.0, |_| Ok(())).is_ok());
}

#[test]
fn shapes_slide_and_change_colour() {
    let (_queue, compositor) = compositor();
    let root = compositor.CreateContainerVisual().unwrap();
    let mover = Mover::new(compositor);
    let mut round = Round::new(
        &mover,
        &root,
        (0.0, 0.0),
        (40.0, 20.0),
        99.0,
        quartz_gfx::color(Rgb(0), 1.0),
    )
    .unwrap();
    round.go(10.0, 60.0, &mover).unwrap();
    round
        .paint(quartz_gfx::color(Rgb(0xffffff), 0.5), &mover)
        .unwrap();
    let mut ring = Ring::new(
        &mover,
        &root,
        (0.0, 0.0),
        28.0,
        2.5,
        quartz_gfx::color(Rgb(0), 0.2),
        quartz_gfx::color(Rgb(0), 1.0),
    )
    .unwrap();
    ring.fill(0.5, true, &mover).unwrap();
    ring.fill(1.0, false, &mover).unwrap();
    ring.paint(quartz_gfx::color(Rgb(0xff), 1.0)).unwrap();
}

/// Every font of this PC in itself, as in the settings, which happens at once when the list unfolds.
#[test]
fn names_are_written_in_their_fonts() {
    let (_queue, compositor) = compositor();
    let painter = Painter::new(&compositor, 1.0).unwrap();
    let all = painter.families().unwrap();
    let start = std::time::Instant::now();
    let shown: Vec<_> = all
        .iter()
        .filter(|name| painter.has_letters(name))
        .collect();
    for name in &shown {
        let text = painter.text_in(Some(name), name, 14.0, false).unwrap();
        painter.text_brush(&text, Rgb(0xffffff)).unwrap();
    }
    println!("{} of {} in {:?}", shown.len(), all.len(), start.elapsed());
    let [arial, courier] = ["Arial", "Courier New"].map(|name| {
        painter
            .text_in(Some(name), "iiiiii", 14.0, false)
            .unwrap()
            .width
    });
    assert!(courier > arial * 1.5);
    assert!(painter.has_letters("Arial"));
    assert!(!painter.has_letters("Webdings") && !painter.has_letters("No Such Font"));
}
