//! Descriptions of Direct2D effects for the compositor to run.

use quartz_core::color::{MIDDLE, Rgb};
use windows::{
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::Effects::{
        IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
    },
    UI::Composition::{
        CompositionBrush, CompositionEffectBrush, CompositionEffectSourceParameter, Compositor,
    },
    Win32::{
        Foundation::{E_BOUNDS, E_INVALIDARG},
        Graphics::Direct2D::{
            CLSID_D2D1Blend, CLSID_D2D1ColorMatrix, CLSID_D2D1Composite, CLSID_D2D1Flood,
            CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation,
            Common::{
                D2D1_BLEND_MODE_MULTIPLY, D2D1_COMPOSITE_MODE, D2D1_COMPOSITE_MODE_DESTINATION_IN,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            },
        },
        System::WinRT::Graphics::Direct2D::{
            GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop,
            IGraphicsEffectD2D1Interop_Impl,
        },
    },
};
use windows_core::{GUID, HSTRING, Interface, PCWSTR, Result, implement};

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Node {
    id: GUID,
    /// In the order Direct2D numbers them.
    properties: Vec<IPropertyValue>,
    sources: Vec<Source>,
}

pub type Source = IGraphicsEffectSource;

impl IGraphicsEffectSource_Impl for Node_Impl {}

impl IGraphicsEffect_Impl for Node_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }

    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Node_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }

    fn GetNamedPropertyMapping(
        &self,
        _: &PCWSTR,
        _: *mut u32,
        _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        // Nothing here is animated by name.
        Err(E_INVALIDARG.into())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.properties.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        self.properties
            .get(index as usize)
            .cloned()
            .ok_or_else(|| E_BOUNDS.into())
    }

    fn GetSource(&self, index: u32) -> Result<Source> {
        self.sources
            .get(index as usize)
            .cloned()
            .ok_or_else(|| E_BOUNDS.into())
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}

fn node(
    id: GUID,
    properties: Vec<windows_core::IInspectable>,
    sources: Vec<Source>,
) -> Result<Source> {
    let properties = properties
        .iter()
        .map(Interface::cast)
        .collect::<Result<_>>()?;
    Ok(Node {
        id,
        properties,
        sources,
    }
    .into())
}

fn single(value: f32) -> Result<windows_core::IInspectable> {
    PropertyValue::CreateSingle(value)
}

fn number(value: u32) -> Result<windows_core::IInspectable> {
    PropertyValue::CreateUInt32(value)
}

/// A brush put in by `brush`.
pub fn input(name: &str) -> Result<Source> {
    CompositionEffectSourceParameter::Create(&name.into())?.cast()
}

/// 0 is grey, 1 leaves it. Up to 2.
pub fn saturate(source: Source, amount: f32) -> Result<Source> {
    node(CLSID_D2D1Saturation, vec![single(amount)?], vec![source])
}

pub fn blur(source: Source, amount: f32) -> Result<Source> {
    // Balanced, and hard at the edges so they don't darken.
    node(
        CLSID_D2D1GaussianBlur,
        vec![single(amount)?, number(1)?, number(1)?],
        vec![source],
    )
}

pub fn fill(rgb: Rgb) -> Result<Source> {
    let [r, g, b] = rgb.channels();
    node(
        CLSID_D2D1Flood,
        vec![PropertyValue::CreateSingleArray(&[r, g, b, 1.0])?],
        vec![],
    )
}

fn composite(below: Source, above: Source, mode: D2D1_COMPOSITE_MODE) -> Result<Source> {
    node(
        CLSID_D2D1Composite,
        vec![number(mode.0 as u32)?],
        vec![below, above],
    )
}

/// The one times the other, channel by channel.
pub fn times(one: Source, other: Source) -> Result<Source> {
    let mode = number(D2D1_BLEND_MODE_MULTIPLY.0 as u32)?;
    node(CLSID_D2D1Blend, vec![mode], vec![one, other])
}

pub fn over(below: Source, above: Source) -> Result<Source> {
    composite(below, above, D2D1_COMPOSITE_MODE_SOURCE_OVER)
}

/// `source` as opaque as `mask` is.
pub fn mask(source: Source, mask: Source) -> Result<Source> {
    composite(source, mask, D2D1_COMPOSITE_MODE_DESTINATION_IN)
}

/// Rows for red, green, blue and alpha in, and a last one that's added.
fn matrix(source: Source, rows: Matrix) -> Result<Source> {
    // Premultiplied, and clamped to what a colour can be.
    let properties = vec![
        PropertyValue::CreateSingleArray(rows.as_flattened())?,
        number(1)?,
        PropertyValue::CreateBoolean(true)?,
    ];
    node(CLSID_D2D1ColorMatrix, properties, vec![source])
}

/// Every channel times `part`, plus `more`.
pub fn level(source: Source, (part, more): (f32, f32)) -> Result<Source> {
    matrix(
        source,
        [
            [part, 0.0, 0.0, 0.0],
            [0.0, part, 0.0, 0.0],
            [0.0, 0.0, part, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [more, more, more, 0.0],
        ],
    )
}

/// Live glass, from the host's backdrop, without its tint.
pub fn live(behind: Source) -> Result<Source> {
    saturate(behind, 1.5)
}

/// With so much of a colour over it.
pub fn tinted(source: Source, rgb: Rgb, alpha: f32) -> Result<Source> {
    let part = 1.0 - alpha;
    let [r, g, b] = rgb.channels().map(|channel| channel * alpha);
    matrix(
        source,
        [
            [part, 0.0, 0.0, 0.0],
            [0.0, part, 0.0, 0.0],
            [0.0, 0.0, part, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [r, g, b, 1.0],
        ],
    )
}

/// How sharply one goes over into the other. In between lies a grey that reads over nothing, so it has to be narrow.
const STEEPNESS: f32 = 40.0;

type Matrix = [[f32; 4]; 5];

/// Two steps: whether something is light, from 0 to 1, and the colour for that.
fn readable_steps(dark: Rgb, light: Rgb) -> [Matrix; 2] {
    let rows = [0.299, 0.587, 0.114].map(|w| [w * STEEPNESS, w * STEEPNESS, w * STEEPNESS, 0.0]);
    let offset = -STEEPNESS * MIDDLE + 0.5;
    let (dark, light) = (dark.channels(), light.channels());
    let [r, g, b] = std::array::from_fn(|i| dark[i] - light[i]);
    [
        [
            rows[0],
            rows[1],
            rows[2],
            [0.0; 4],
            [offset, offset, offset, 1.0],
        ],
        [
            [r, 0.0, 0.0, 0.0],
            [0.0, g, 0.0, 0.0],
            [0.0, 0.0, b, 0.0],
            [0.0; 4],
            [light[0], light[1], light[2], 1.0],
        ],
    ]
}

/// `dark` where the opaque `source` is light, and `light` where it's dark.
pub fn readable(source: Source, dark: Rgb, light: Rgb) -> Result<Source> {
    let [first, second] = readable_steps(dark, light);
    matrix(matrix(source, first)?, second)
}

pub fn brush(
    compositor: &Compositor,
    effect: &Source,
    inputs: &[(&str, &CompositionBrush)],
) -> Result<CompositionEffectBrush> {
    let brush = compositor
        .CreateEffectFactory(&effect.cast::<IGraphicsEffect>()?)?
        .CreateBrush()?;
    for (name, input) in inputs {
        brush.SetSourceParameter(&(*name).into(), *input)?;
    }
    Ok(brush)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(matrix: &Matrix, colour: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|to| {
            let sum: f32 = (0..3).map(|from| colour[from] * matrix[from][to]).sum();
            (sum + matrix[3][to] + matrix[4][to]).clamp(0.0, 1.0)
        })
    }

    fn text_over(behind: Rgb) -> Rgb {
        let steps = readable_steps(Rgb(0x0f0f0f), Rgb(0xf0f0f0));
        let [r, g, b] = steps
            .iter()
            .fold(behind.channels(), |colour, step| apply(step, colour))
            .map(|c| (c * 255.0).round() as u32);
        Rgb(r << 16 | g << 8 | b)
    }

    #[test]
    fn text_reads_over_nearly_every_grey() {
        let unreadable = (0..=255u32)
            .filter(|v| text_over(Rgb(v * 0x010101)).contrast(Rgb(v * 0x010101)) < 4.0)
            .count();
        assert!(unreadable <= 7, "{unreadable} of 256 greys");
    }

    #[test]
    fn text_reads_over_strong_colours() {
        for colour in [
            0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff8f2e, 0x8839ef, 0x9a4617, 0xe0c9a0,
        ] {
            let contrast = text_over(Rgb(colour)).contrast(Rgb(colour));
            assert!(contrast > 3.5, "{colour:06x} has {contrast}");
        }
    }
}
