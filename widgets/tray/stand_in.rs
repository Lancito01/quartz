//! For tests: the icons there are, from the file `QUARTZ_TRAY` names, which can be changed.

use quartz_widget::{
    color::Rgb,
    json::{self, Value},
    private::{
        image::Picture,
        tray::{Icon, Owner, Told, Trouble},
    },
};
use std::sync::Arc;

pub fn file() -> Option<String> {
    std::env::var("QUARTZ_TRAY").ok()
}

pub fn read(file: &str) -> Told {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let given: Value = json::from_str(&text).unwrap_or_default();
    let icon = |(at, given): (usize, &Value)| {
        let text = |name: &str| given[name].as_str().unwrap_or_default().to_owned();
        let id = given["id"].as_u64().unwrap_or(at as u64) as u32;
        Icon {
            of: Owner::Of(0, id),
            window: 0,
            id,
            tip: text("tip"),
            program: text("program"),
            picture: given["color"].as_str().map(|color| disc(color, id)),
            callback: None,
            version: 0,
            hidden: false,
        }
    };
    let icons = given["icons"].as_array().into_iter().flatten();
    Told {
        icons: icons.enumerate().map(icon).collect(),
        trouble: match given["trouble"].as_str() {
            Some("taken") => Some(Trouble::Taken),
            Some("elevated") => Some(Trouble::Elevated),
            Some("failed") => Some(Trouble::Failed),
            _ => None,
        },
    }
}

/// A drawn icon: a disc or a rounded square with something cut out of it.
fn disc(color: &str, id: u32) -> Arc<Picture> {
    const SIDE: i32 = 32;
    let rgb = u32::from_str_radix(color.trim_start_matches('#'), 16);
    let rgb = Rgb(rgb.unwrap_or_default()).bytes();
    let mut pixels = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let far = if id % 2 == 0 {
                dx.hypot(dy)
            } else {
                (dx.abs().powi(4) + dy.abs().powi(4)).powf(0.25)
            };
            let hole = match id % 3 {
                0 => dx.hypot(dy) - 5.0,
                1 => dx.abs().max(dy.abs()) - 4.0,
                _ => dx.abs() - 2.0,
            };
            let alpha = (15.0 - far).clamp(0.0, 1.0) * hole.clamp(0.0, 1.0);
            let part = |of: u8| (f32::from(of) * alpha).round() as u8;
            pixels.extend([part(rgb[2]), part(rgb[1]), part(rgb[0]), (255.0 * alpha).round() as u8]);
        }
    }
    let side = SIDE as u32;
    Arc::new(Picture { width: side, height: side, pixels, original: (side, side) })
}
