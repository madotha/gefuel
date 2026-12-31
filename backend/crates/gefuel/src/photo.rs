//! The photo of a vehicle: what was sent is read, made small and written anew. Nothing of the bytes that were
//! sent is kept, so nothing hidden in them gets out again: no place, time or camera, and no second file behind the
//! picture.
//!
//! - The type is read from the bytes; only JPEG and PNG are read. HEIC is not: that needs a library in C, and
//!   patents are on it. `WebP` is not: its decoder takes the memory for the size that stands inside the file, up to
//!   400 MB, before anybody can look at it. The app sends a JPEG it has made itself.
//! - The size in pixels is checked before anything is decoded: a small file can hold a huge picture.
//! - One at a time and off the request threads: a picture takes up to 55 MB for a moment, and the
//!   container has 256 MB. That is a progressive JPEG with four channels, which the decoder keeps twice (11 bytes a
//!   pixel); it knows no limit for memory itself, so the pixels are the limit.

use std::{io::Cursor, sync::LazyLock, time::Duration};

use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder, metadata::Orientation,
};
use tokio::sync::Semaphore;

use crate::error::ApiError;

/// The most bytes that are taken.
pub const MOST_SENT: usize = 2 * 1024 * 1024;
/// The most bytes that are stored (also the database's `CHECK`).
pub const MOST_STORED: usize = 512 * 1024;
/// The longest side of what is taken, and the most pixels.
const MOST_SIDE: u32 = 2560;
const MOST_PIXELS: u64 = 5_000_000;
/// The longest side of what is stored.
const SIDE: u32 = 1600;
/// The best quality that fits is taken.
const QUALITIES: [u8; 5] = [84, 76, 66, 54, 40];
/// For the decoded picture, also with 16 bits per channel.
const MOST_MEMORY: u64 = 40_000_000;
/// How long a picture waits for the one before it.
const PATIENCE: Duration = Duration::from_secs(10);

static ONE_AT_A_TIME: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(1));

/// Why a picture is refused; the codes of the field `photo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// No JPEG or PNG, or a broken one.
    Unsupported,
    /// Too large in pixels.
    TooManyPixels,
}

impl Refused {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::TooManyPixels => "too_many_pixels",
        }
    }
}

/// The JPEG that is stored for what was sent.
pub async fn prepare(sent: Vec<u8>) -> Result<Vec<u8>, ApiError> {
    let busy = |_| ApiError::Busy {
        retry_after_secs: PATIENCE.as_secs(),
    };
    let permit = tokio::time::timeout(PATIENCE, ONE_AT_A_TIME.acquire())
        .await
        .map_err(busy)?
        .map_err(ApiError::internal)?;
    let written = tokio::task::spawn_blocking(move || {
        // Kept until the work is done, also when nobody waits for the answer any more.
        let _permit = permit;
        rewrite(&sent)
    })
    .await
    .map_err(ApiError::internal)?;
    written.map_err(|refused| ApiError::field("photo", refused.code()))
}

/// Reads, turns, shrinks and writes.
pub fn rewrite(sent: &[u8]) -> Result<Vec<u8>, Refused> {
    let unsupported = |_| Refused::Unsupported;
    let format = image::guess_format(sent).map_err(unsupported)?;
    if !matches!(format, ImageFormat::Jpeg | ImageFormat::Png) {
        return Err(Refused::Unsupported);
    }
    let mut decoder = ImageReader::with_format(Cursor::new(sent), format)
        .into_decoder()
        .map_err(unsupported)?;
    let (width, height) = decoder.dimensions();
    if width.max(height) > MOST_SIDE || u64::from(width) * u64::from(height) > MOST_PIXELS {
        return Err(Refused::TooManyPixels);
    }
    if decoder.total_bytes() > MOST_MEMORY {
        return Err(Refused::Unsupported);
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    decoder.set_limits(limits).map_err(unsupported)?;
    // How the camera was held; without it the picture is taken as it lies.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(unsupported)?;
    if width.max(height) > SIDE {
        // Not `resize`: on the way that needs a multiple of the picture.
        picture = picture.thumbnail(SIDE, SIDE);
    }
    picture.apply_orientation(orientation);
    encode(&on_white(&picture))
}

/// JPEG knows no transparency: what shines through is white.
fn on_white(picture: &DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let with_alpha = picture.to_rgba8();
    RgbImage::from_fn(with_alpha.width(), with_alpha.height(), |x, y| {
        let [red, green, blue, alpha] = with_alpha.get_pixel(x, y).0;
        let mix = |channel: u8| {
            let (channel, alpha) = (u32::from(channel), u32::from(alpha));
            u8::try_from((channel * alpha + 255 * (255 - alpha)) / 255).unwrap_or(u8::MAX)
        };
        Rgb([mix(red), mix(green), mix(blue)])
    })
}

fn encode(picture: &RgbImage) -> Result<Vec<u8>, Refused> {
    for quality in QUALITIES {
        let mut written = Vec::new();
        JpegEncoder::new_with_quality(&mut written, quality)
            .encode_image(picture)
            .map_err(|_| Refused::Unsupported)?;
        if written.len() <= MOST_STORED {
            return Ok(written);
        }
    }
    // Pure noise at 1600 px; no photo is like that.
    Err(Refused::TooManyPixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    /// Left half red, right half blue.
    fn halves(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                Rgb([220, 20, 20])
            } else {
                Rgb([20, 20, 220])
            }
        }))
    }

    /// The JPEG with a segment of EXIF: the orientation, and a text as a place would stand there.
    fn with_exif(jpeg: &[u8], orientation: u8) -> Vec<u8> {
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
        exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
        exif.extend(b"SECRET PLACE");
        let length = u16::try_from(exif.len() + 2).unwrap().to_be_bytes();
        let mut out = jpeg[..2].to_vec();
        out.extend([0xff, 0xe1]);
        out.extend(length);
        out.extend(exif);
        out.extend(&jpeg[2..]);
        out
    }

    fn read(jpeg: &[u8]) -> RgbImage {
        assert_eq!(image::guess_format(jpeg).unwrap(), ImageFormat::Jpeg);
        image::load_from_memory(jpeg).unwrap().to_rgb8()
    }

    #[test]
    fn both_formats_become_a_small_jpeg() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png] {
            let stored = rewrite(&write(&halves(2400, 1200), format)).unwrap();
            assert!(stored.len() <= MOST_STORED);
            let picture = read(&stored);
            assert_eq!(picture.dimensions(), (1600, 800), "{format:?}");
            assert!(picture.get_pixel(100, 400).0[0] > 150);
            assert!(picture.get_pixel(1500, 400).0[2] > 150);
        }
        // A small one is not blown up.
        let small = rewrite(&write(&halves(300, 200), ImageFormat::Png)).unwrap();
        assert_eq!(read(&small).dimensions(), (300, 200));
    }

    #[test]
    fn it_is_turned_as_the_camera_was_held_and_nothing_else_of_the_file_stays() {
        let jpeg = write(&halves(400, 200), ImageFormat::Jpeg);
        let mut sent = with_exif(&jpeg, 6);
        sent.extend(b"SECRET BEHIND");
        let stored = rewrite(&sent).unwrap();
        // 6: turned clockwise, so the left half comes to the top.
        let picture = read(&stored);
        assert_eq!(picture.dimensions(), (200, 400));
        assert!(picture.get_pixel(100, 50).0[0] > 150);
        assert!(picture.get_pixel(100, 350).0[2] > 150);
        for hidden in [&b"SECRET"[..], b"Exif"] {
            assert!(!stored.windows(hidden.len()).any(|part| part == hidden));
        }
    }

    #[test]
    fn what_shines_through_is_white() {
        let clear = DynamicImage::new_rgba8(50, 50);
        let stored = rewrite(&write(&clear, ImageFormat::Png)).unwrap();
        assert!(read(&stored).pixels().all(|pixel| pixel.0[0] > 250));
    }

    #[test]
    fn everything_else_is_refused() {
        let png = write(&halves(40, 40), ImageFormat::Png);
        for (what, sent) in [
            ("nothing", Vec::new()),
            ("text", b"{}".to_vec()),
            ("SVG", b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec()),
            ("GIF", b"GIF89a\x01\0\x01\0\0\0\0;".to_vec()),
            ("HEIC", b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".to_vec()),
            (
                "WebP",
                b"RIFF\x1a\0\0\0WEBPVP8L\x0d\0\0\0\x2f\0\0\0\x10\x07\x10\x11\x11\x88\x88\xfe\x07\0"
                    .to_vec(),
            ),
            ("a cut PNG", png[..png.len() / 2].to_vec()),
        ] {
            assert_eq!(rewrite(&sent), Err(Refused::Unsupported), "{what}");
        }
    }

    /// The head says 60000 x 60000 px, more than 10 GB: refused by the head alone.
    #[test]
    fn a_huge_picture_in_a_small_file_is_refused_before_it_is_decoded() {
        let mut png = write(&halves(40, 40), ImageFormat::Png);
        png[16..24].copy_from_slice(&[0, 0, 0xea, 0x60, 0, 0, 0xea, 0x60]);
        // Its checksum has to fit, or the head is refused as broken.
        let crc = crc32(&png[12..29]).to_be_bytes();
        png[29..33].copy_from_slice(&crc);
        assert_eq!(rewrite(&png), Err(Refused::TooManyPixels));
        let long = write(&halves(2561, 10), ImageFormat::Png);
        assert_eq!(rewrite(&long), Err(Refused::TooManyPixels));
        let many = write(&halves(2500, 2001), ImageFormat::Jpeg);
        assert_eq!(rewrite(&many), Err(Refused::TooManyPixels));
    }

    fn crc32(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(u32::MAX, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg())
            })
        })
    }
}
