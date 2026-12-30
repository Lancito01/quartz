//! Pictures to pixels, with the decoders Windows has.

use std::path::Path;
use windows::{
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::{
        Foundation::{E_INVALIDARG, GENERIC_READ},
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource,
            IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
            WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::WindowsAndMessaging::HICON,
    },
};
use windows_core::{HSTRING, Interface, Result};

/// Premultiplied BGRA, without padding.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// The size it had in the file.
    pub original: (u32, u32),
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "Picture({}x{} from {:?})",
            self.width, self.height, self.original
        )
    }
}

impl Picture {
    /// In a square with this side.
    pub fn sized(&self, side: u32) -> Result<Picture> {
        if (self.width, self.height) == (side, side) {
            return Ok(self.clone());
        }
        let factory = factory()?;
        let format = &GUID_WICPixelFormat32bppPBGRA;
        let (width, height) = (self.width, self.height);
        let source = unsafe {
            factory.CreateBitmapFromMemory(width, height, format, width * 4, &self.pixels)?
        };
        Ok(Picture {
            original: self.original,
            ..cover(&factory, &source.cast()?, side, side)?
        })
    }

    /// Grey, dark where it was light and the other way round: a map that's behind other things.
    pub fn dimmed(&self) -> Picture {
        let mut to = self.clone();
        for pixel in to.pixels.chunks_exact_mut(4) {
            let [blue, green, red] = [pixel[0], pixel[1], pixel[2]].map(u32::from);
            let light = (blue * 7 + green * 72 + red * 21) / 100;
            // Between 40 and 200, so that the ground stays grey and names stand out.
            let grey = (200u32.saturating_sub(light * 160 / 255)).min(u32::from(pixel[3])) as u8;
            pixel[..3].fill(grey);
        }
        to
    }

    /// With light and dark turned around, and what can be seen through as it was.
    pub fn inverted(&self) -> Picture {
        let mut to = self.clone();
        for pixel in to.pixels.chunks_exact_mut(4) {
            let seen = pixel[3];
            pixel[..3]
                .iter_mut()
                .for_each(|part| *part = seen.saturating_sub(*part));
        }
        to
    }

    /// What can be seen of it, in the middle of a square with this side.
    pub fn trimmed(&self, side: u32) -> Result<Picture> {
        let width = self.width as usize;
        let seen = |x: usize, y: usize| self.pixels[(y * width + x) * 4 + 3] > 8;
        let (mut left, mut top, mut right, mut bottom) = (usize::MAX, usize::MAX, 0, 0);
        for y in 0..self.height as usize {
            for x in (0..width).filter(|x| seen(*x, y)) {
                (left, right) = (left.min(x), right.max(x + 1));
                (top, bottom) = (top.min(y), bottom.max(y + 1));
            }
        }
        if right == 0 {
            return Err(E_INVALIDARG.into());
        }
        let (wide, tall) = (right - left, bottom - top);
        let long = wide.max(tall);
        let mut square = vec![0; long * long * 4];
        for y in 0..tall {
            let from = ((top + y) * width + left) * 4;
            let to = ((y + (long - tall) / 2) * long + (long - wide) / 2) * 4;
            square[to..to + wide * 4].copy_from_slice(&self.pixels[from..from + wide * 4]);
        }
        let factory = factory()?;
        let long = long as u32;
        let format = &GUID_WICPixelFormat32bppPBGRA;
        let source =
            unsafe { factory.CreateBitmapFromMemory(long, long, format, long * 4, &square)? };
        Ok(Picture {
            original: self.original,
            ..cover(&factory, &source.cast()?, side, side)?
        })
    }
}

/// The biggest side a picture can have in its file.
const MAX_SIDE: u32 = 32_768;

pub fn from_file(path: &Path, width: u32, height: u32) -> Result<Picture> {
    let factory = factory()?;
    let name = HSTRING::from(path);
    let decoder = unsafe {
        factory.CreateDecoderFromFilename(
            &name,
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?
    };
    unsafe { cover(&factory, &decoder.GetFrame(0)?.cast()?, width, height) }
}

pub fn from_bytes(bytes: &[u8], width: u32, height: u32) -> Result<Picture> {
    let factory = factory()?;
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        cover(&factory, &decoder.GetFrame(0)?.cast()?, width, height)
    }
}

/// What a WinRT object gives as its picture, which can't be bigger than `most` bytes.
pub fn from_stream(
    from: &IRandomAccessStreamReference,
    most: u64,
    width: u32,
    height: u32,
) -> Result<Picture> {
    let stream = from.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size == 0 || size > most {
        return Err(E_INVALIDARG.into());
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let count = reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0; count as usize];
    reader.ReadBytes(&mut bytes)?;
    from_bytes(&bytes, width, height)
}

pub fn from_icon(icon: HICON, size: u32) -> Result<Picture> {
    let factory = factory()?;
    let source = unsafe { factory.CreateBitmapFromHICON(icon)? };
    cover(&factory, &source.cast()?, size, size)
}

/// An icon as big as it is, but for a very big one.
pub fn whole_icon(icon: HICON) -> Result<Picture> {
    let factory = factory()?;
    let source: IWICBitmapSource = unsafe { factory.CreateBitmapFromHICON(icon)?.cast()? };
    let mut size = (0, 0);
    unsafe { source.GetSize(&mut size.0, &mut size.1)? };
    let side = size.0.max(size.1).min(64);
    cover(&factory, &source, side, side)
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Fills `width` by `height` with the middle of the picture, like CSS `object-fit: cover`.
fn cover(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    width: u32,
    height: u32,
) -> Result<Picture> {
    unsafe {
        let mut original = (0, 0);
        source.GetSize(&mut original.0, &mut original.1)?;
        if original.0 == 0
            || original.1 == 0
            || original.0.max(original.1) > MAX_SIDE
            || width == 0
            || height == 0
        {
            return Err(E_INVALIDARG.into());
        }
        let crop = crop(original, (width, height));

        let clipper = factory.CreateBitmapClipper()?;
        clipper.Initialize(source, &crop)?;
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&clipper, width, height, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let source: IWICBitmapSource = converter.cast()?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        source.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok(Picture {
            width,
            height,
            pixels,
            original,
        })
    }
}

fn crop((from_w, from_h): (u32, u32), (to_w, to_h): (u32, u32)) -> WICRect {
    let (fw, fh, tw, th) = (
        u64::from(from_w),
        u64::from(from_h),
        u64::from(to_w),
        u64::from(to_h),
    );
    let (w, h) = if fw * th > fh * tw {
        ((fh * tw / th).max(1), fh)
    } else {
        (fw, (fw * th / tw).max(1))
    };
    WICRect {
        X: ((fw - w) / 2) as i32,
        Y: ((fh - h) / 2) as i32,
        Width: w as i32,
        Height: h as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    /// A 24-bit BMP with one colour (BGR) for each column.
    fn bmp(columns: &[[u8; 3]], height: u32) -> Vec<u8> {
        let width = columns.len() as u32;
        let mut row: Vec<u8> = columns.concat();
        row.resize(row.len().next_multiple_of(4), 0);
        let mut file = b"BM".to_vec();
        for value in [
            54 + row.len() as u32 * height,
            0,
            54,
            40,
            width,
            height,
            1 | 24 << 16,
            0,
            0,
            0,
            0,
            0,
            0,
        ] {
            file.extend(value.to_le_bytes());
        }
        file.extend(row.repeat(height as usize));
        file
    }

    #[test]
    fn takes_the_middle_of_a_wide_picture() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (red, blue) = ([0, 0, 255], [255, 0, 0]);
        let picture =
            from_bytes(&bmp(&[red, red, blue, blue, blue, blue, red, red], 4), 4, 4).unwrap();
        assert_eq!(picture.original, (8, 4));
        assert_eq!(picture.pixels, [255, 0, 0, 255].repeat(16));
    }

    #[test]
    fn room_around_a_picture_goes() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        // Two pixels beside each other, somewhere in ten by ten.
        let mut pixels = vec![0; 400];
        pixels[(4 * 10 + 6) * 4..][..8].fill(255);
        let picture = Picture {
            width: 10,
            height: 10,
            pixels,
            original: (10, 10),
        };
        let trimmed = picture.trimmed(2).unwrap();
        assert_eq!(trimmed.pixels, [[255; 8], [0; 8]].concat());
        let nothing = Picture {
            pixels: vec![0; 400],
            ..picture
        };
        assert!(nothing.trimmed(2).is_err());
    }

    #[test]
    fn refuses_what_is_not_a_picture() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        assert!(from_bytes(b"not a picture", 4, 4).is_err());
        assert!(from_bytes(&[], 4, 4).is_err());
    }

    #[test]
    fn crops_to_the_shape_it_fills() {
        let rect = |r: WICRect| (r.X, r.Y, r.Width, r.Height);
        assert_eq!(rect(crop((1280, 720), (100, 100))), (280, 0, 720, 720));
        assert_eq!(rect(crop((1000, 2000), (200, 100))), (0, 750, 1000, 500));
        assert_eq!(rect(crop((300, 300), (10, 10))), (0, 0, 300, 300));
    }
}
