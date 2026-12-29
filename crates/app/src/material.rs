//! What the islands and flyouts are made of, as the settings say.

use quartz_core::{
    color::through_glass,
    presets::Theme,
    settings::{Backdrop, Settings, Skin},
};
use quartz_gfx::{glass::Material, paint::Painter};
use quartz_platform::wallpaper;
use windows::{UI::Composition::CompositionStretch, Win32::Foundation::RECT};
use windows_core::Result;
use windows_numerics::{Matrix3x2, Vector2};

/// For something in this window on this monitor, with at least so much of a tint over glass.
pub fn of(
    settings: &Settings,
    theme: &Theme,
    alpha: f32,
    painter: &Painter,
    (monitor, window): (RECT, RECT),
) -> Result<Material> {
    if settings.skin == Skin::Solid {
        return Ok(Material::Solid(theme.bg));
    }
    let level = through_glass(theme, alpha);
    Ok(match settings.glass.backdrop {
        Backdrop::Live => Material::Live {
            level,
            tint: theme.bg,
            alpha,
        },
        Backdrop::Wallpaper => match wallpaper::behind(monitor, window)? {
            None => Material::Solid(theme.surface()),
            Some(picture) => {
                let surface = painter.picture(picture.width, picture.height, &picture.pixels)?;
                let brush = painter.brush(&surface)?;
                brush.SetStretch(CompositionStretch::None)?;
                let (width, height) = (
                    (monitor.right - monitor.left) as f32,
                    (window.bottom - window.top) as f32,
                );
                brush.SetScale(Vector2 {
                    X: width / picture.width as f32,
                    Y: height / picture.height as f32,
                })?;
                // It's as wide as the monitor, which the window may not start with.
                brush.SetTransformMatrix(Matrix3x2::translation(
                    (monitor.left - window.left) as f32,
                    0.0,
                ))?;
                Material::Wallpaper {
                    brush,
                    level,
                    tint: theme.bg,
                    alpha,
                }
            }
        },
    })
}
