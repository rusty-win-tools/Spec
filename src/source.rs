use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use pulse_ui::egui::{Color32, ColorImage};
use std::{
    fs::File,
    io::{BufRead, BufReader, Seek},
    path::Path,
    sync::Arc,
};

const MAX_SIDE: usize = 16_384;
const MAX_PIXELS: usize = 32 * 1024 * 1024;

pub struct Shot {
    pub name: String,
    pub pixels: Arc<ColorImage>,
    pub dpi: u32,
    pub flattened: bool,
}

pub fn validate_size(width: usize, height: usize) -> Result<()> {
    ensure!(
        (1..=MAX_SIDE).contains(&width)
            && (1..=MAX_SIDE).contains(&height)
            && width * height <= MAX_PIXELS,
        "Image is {width} × {height}. Use at most 16,384 px per side and 33,554,432 pixels total."
    );
    Ok(())
}

impl Shot {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).context("Cannot open this image")?;
        let metadata = file.metadata()?;
        ensure!(metadata.is_file(), "Choose an image file, not a folder.");
        ensure!(
            metadata.len() <= 128 << 20,
            "Choose an image up to 128 MiB."
        );
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self::read(BufReader::new(file), name)
            .context("Cannot decode image. Try a PNG, JPEG, BMP or WebP screenshot")
    }

    fn read(reader: impl BufRead + Seek, name: String) -> Result<Self> {
        let mut reader = ImageReader::new(reader).with_guessed_format()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE as u32);
        limits.max_image_height = Some(MAX_SIDE as u32);
        limits.max_alloc = Some(256 << 20);
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        let (width, height) = decoder.dimensions();
        validate_size(width as usize, height as usize)?;
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        let image = image.into_rgba8();
        Self::rgba(
            name,
            image.width() as usize,
            image.height() as usize,
            &image,
        )
    }

    pub fn paste() -> Result<Self> {
        let mut clipboard = arboard::Clipboard::new().context("Cannot open the clipboard")?;
        let image = clipboard
            .get_image()
            .context("Copy a bitmap or screenshot to the clipboard first")?;
        Self::rgba(
            "Clipboard image".into(),
            image.width,
            image.height,
            &image.bytes,
        )
    }

    fn rgba(name: String, width: usize, height: usize, data: &[u8]) -> Result<Self> {
        validate_size(width, height)?;
        ensure!(data.len() == width * height * 4, "Incomplete image data.");
        let mut flattened = false;
        let pixels = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, a]| {
                if a == 255 {
                    return Color32::from_rgb(r, g, b);
                }
                flattened = true;
                let white = |v: u8| 255 - (((255 - v as u16) * a as u16 + 127) / 255) as u8;
                Color32::from_rgb(white(r), white(g), white(b))
            })
            .collect();
        Ok(Self {
            name,
            pixels: Arc::new(ColorImage::new([width, height], pixels)),
            dpi: 96,
            flattened,
        })
    }

    pub fn screen(width: usize, height: usize, dpi: u32, bgra: &[u8]) -> Result<Self> {
        validate_size(width, height)?;
        ensure!(
            bgra.len() == width * height * 4,
            "Incomplete monitor capture."
        );
        // The high byte in a 32-bit GDI bitmap is reserved, not opacity.
        let pixels = bgra
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[b, g, r, _]| Color32::from_rgb(r, g, b))
            .collect();
        Ok(Self {
            name: "Monitor capture".into(),
            pixels: Arc::new(ColorImage::new([width, height], pixels)),
            dpi,
            flattened: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn decodes_a_real_png_and_composites_translucent_pixels_on_white() {
        let rgba =
            image::RgbaImage::from_raw(3, 1, vec![21, 44, 78, 255, 0, 0, 0, 128, 5, 50, 127, 0])
                .unwrap();
        let mut encoded = Cursor::new(Vec::new());
        rgba.write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        encoded.set_position(0);
        let shot = Shot::read(encoded, "synthetic".into()).unwrap();
        assert!(shot.flattened);
        assert_eq!(shot.pixels[(0, 0)], Color32::from_rgb(21, 44, 78));
        assert_eq!(shot.pixels[(1, 0)], Color32::from_gray(127));
        assert_eq!(shot.pixels[(2, 0)], Color32::WHITE);
    }

    #[test]
    fn interprets_top_down_bgra_and_rejects_short_or_oversized_images() {
        let shot = Shot::screen(1, 2, 144, &[5, 45, 75, 0, 255, 0, 0, 0]).unwrap();
        assert_eq!(shot.pixels[(0, 0)], Color32::from_rgb(75, 45, 5));
        assert_eq!(shot.pixels[(0, 1)], Color32::BLUE);
        assert!(Shot::screen(2, 1, 96, &[1, 2, 3, 4]).is_err());
        assert!(validate_size(usize::MAX, 2).is_err());
        assert!(validate_size(8192, 8192).is_err());
        assert!(Shot::read(Cursor::new(b"bad image"), String::new()).is_err());
    }
}
