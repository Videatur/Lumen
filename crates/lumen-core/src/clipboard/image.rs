//! Pictures of the clipboard: the device-independent bitmaps (`CF_DIB`,
//! `CF_DIBV5`) Windows programs copy, turned into PNG for the history,
//! and back into a bitmap to paste them again.

use std::io::Cursor;

use image::{ImageFormat, ImageReader, RgbaImage};

/// `BI_RGB`: no compression.
const BI_RGB: u32 = 0;
/// `BI_BITFIELDS`: the channels are given by masks.
const BI_BITFIELDS: u32 = 3;
/// Larger pictures (about 8K × 5K) are not kept.
pub const MAX_PIXELS: u64 = 40_000_000;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn i32_at(data: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// One channel read through its mask, scaled to 8 bits.
fn channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let value = (pixel & mask) >> mask.trailing_zeros();
    let max = mask >> mask.trailing_zeros();
    u8::try_from(u64::from(value) * 255 / u64::from(max)).unwrap_or(u8::MAX)
}

/// Decodes a packed DIB (a `BITMAPINFOHEADER`, `BITMAPV4HEADER` or
/// `BITMAPV5HEADER`, then the pixels) of 24 or 32 bits per pixel.
/// Other depths (palettes) and compressed bitmaps give `None`.
pub fn dib_to_rgba(dib: &[u8]) -> Option<RgbaImage> {
    let header = u32_at(dib, 0)? as usize;
    if header < 40 {
        return None;
    }
    let width = i32_at(dib, 4)?;
    let height = i32_at(dib, 8)?;
    let bits = u16_at(dib, 14)?;
    let compression = u32_at(dib, 16)?;
    let (w, h) = (width.unsigned_abs(), height.unsigned_abs());
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    let (masks, start) = match (bits, compression) {
        (24, BI_RGB) => (None, header),
        (32, BI_RGB) => (Some([0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0]), header),
        (32, BI_BITFIELDS) if header == 40 => (
            Some([u32_at(dib, 40)?, u32_at(dib, 44)?, u32_at(dib, 48)?, 0]),
            header + 12,
        ),
        (32, BI_BITFIELDS) => (
            Some([
                u32_at(dib, 40)?,
                u32_at(dib, 44)?,
                u32_at(dib, 48)?,
                u32_at(dib, 52)?,
            ]),
            header,
        ),
        _ => return None,
    };
    let bytes_per_pixel = usize::from(bits / 8);
    let stride = (w as usize * usize::from(bits)).div_ceil(32) * 4;
    let pixels = dib.get(start..start.checked_add(stride.checked_mul(h as usize)?)?)?;
    // BI_RGB at 32 bits has an unused fourth byte, often 0: opaque then.
    let mut image = RgbaImage::new(w, h);
    let mut any_alpha = false;
    for y in 0..h {
        // Positive heights are stored bottom-up.
        let row = if height > 0 { h - 1 - y } else { y } as usize;
        let line = &pixels[row * stride..row * stride + w as usize * bytes_per_pixel];
        for (x, px) in line.chunks_exact(bytes_per_pixel).enumerate() {
            let rgba = match masks {
                None => [px[2], px[1], px[0], 255],
                Some([red, green, blue, alpha_mask]) => {
                    let value = u32::from_le_bytes([px[0], px[1], px[2], px[3]]);
                    let alpha = if alpha_mask == 0 {
                        px[3]
                    } else {
                        channel(value, alpha_mask)
                    };
                    [
                        channel(value, red),
                        channel(value, green),
                        channel(value, blue),
                        alpha,
                    ]
                }
            };
            any_alpha |= rgba[3] != 0;
            #[allow(clippy::cast_possible_truncation, reason = "x < w, a u32")]
            image.put_pixel(x as u32, y, image::Rgba(rgba));
        }
    }
    if !any_alpha {
        for pixel in image.pixels_mut() {
            pixel.0[3] = 255;
        }
    }
    Some(image)
}

/// The picture as PNG.
pub fn encode_png(image: &RgbaImage) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .ok()?;
    Some(png)
}

/// Width and height of a PNG, read from its header only.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    ImageReader::with_format(Cursor::new(png), ImageFormat::Png)
        .into_dimensions()
        .ok()
}

/// Decodes a PNG.
pub fn decode_png(png: &[u8]) -> Option<RgbaImage> {
    let image = ImageReader::with_format(Cursor::new(png), ImageFormat::Png)
        .decode()
        .ok()?;
    Some(image.into_rgba8())
}

/// A packed DIB for `CF_DIB`: a `BITMAPINFOHEADER`, then 32-bit BGRA
/// rows bottom-up, as every program reads it.
pub fn png_to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let image = decode_png(png)?;
    let (w, h) = image.dimensions();
    let mut dib = Vec::with_capacity(40 + image.as_raw().len());
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&i32::try_from(w).ok()?.to_le_bytes());
    dib.extend_from_slice(&i32::try_from(h).ok()?.to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes()); // planes
    dib.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    dib.extend_from_slice(&BI_RGB.to_le_bytes());
    dib.extend_from_slice(&u32::try_from(image.as_raw().len()).ok()?.to_le_bytes());
    dib.extend_from_slice(&[0; 16]); // resolution, colours
    for y in (0..h).rev() {
        for x in 0..w {
            let [red, green, blue, alpha] = image.get_pixel(x, y).0;
            dib.extend_from_slice(&[blue, green, red, alpha]);
        }
    }
    Some(dib)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(width: i32, height: i32, bits: u16, compression: u32) -> Vec<u8> {
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&width.to_le_bytes());
        dib.extend_from_slice(&height.to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&bits.to_le_bytes());
        dib.extend_from_slice(&compression.to_le_bytes());
        dib.extend_from_slice(&[0; 20]);
        dib
    }

    #[test]
    fn bottom_up_24_bits_with_padding() {
        // 1 × 2: each row is 3 bytes + 1 of padding; the last row first.
        let mut dib = header(1, 2, 24, BI_RGB);
        dib.extend_from_slice(&[0, 0, 255, 0]); // bottom: red
        dib.extend_from_slice(&[255, 0, 0, 0]); // top: blue
        let image = dib_to_rgba(&dib).unwrap();
        assert_eq!(image.get_pixel(0, 0).0, [0, 0, 255, 255]);
        assert_eq!(image.get_pixel(0, 1).0, [255, 0, 0, 255]);
    }

    #[test]
    fn thirty_two_bits_without_alpha_are_opaque() {
        let mut dib = header(2, -1, 32, BI_RGB);
        dib.extend_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
        let image = dib_to_rgba(&dib).unwrap();
        assert_eq!(image.get_pixel(0, 0).0, [3, 2, 1, 255]);
        assert_eq!(image.get_pixel(1, 0).0, [6, 5, 4, 255]);
    }

    #[test]
    fn bitfields_after_the_header() {
        let mut dib = header(1, 1, 32, BI_BITFIELDS);
        for mask in [0x0000_00FFu32, 0x0000_FF00, 0x00FF_0000] {
            dib.extend_from_slice(&mask.to_le_bytes());
        }
        dib.extend_from_slice(&[10, 20, 30, 128]);
        assert_eq!(
            dib_to_rgba(&dib).unwrap().get_pixel(0, 0).0,
            [10, 20, 30, 128]
        );
    }

    #[test]
    fn palettes_and_truncated_data_are_refused() {
        assert!(dib_to_rgba(&header(1, 1, 8, BI_RGB)).is_none());
        assert!(dib_to_rgba(&header(4, 4, 32, BI_RGB)).is_none());
        assert!(dib_to_rgba(&[1, 2, 3]).is_none());
    }

    #[test]
    fn round_trip_through_png() {
        let mut image = RgbaImage::new(3, 2);
        image.put_pixel(2, 1, image::Rgba([9, 8, 7, 200]));
        let png = encode_png(&image).unwrap();
        assert_eq!(png_size(&png), Some((3, 2)));
        let back = dib_to_rgba(&png_to_dib(&png).unwrap()).unwrap();
        assert_eq!(back, image);
    }
}
