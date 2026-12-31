// Pixel storage for the original image loader and inspection algorithms.
extern crate self as pulse_ui;
pub mod egui {
    pub use ecolor::Color32;
    use std::ops::{Index, IndexMut};

    pub struct ColorImage {
        size: [usize; 2],
        pixels: Vec<Color32>,
    }

    impl ColorImage {
        pub fn new(size: [usize; 2], pixels: Vec<Color32>) -> Self {
            assert_eq!(size[0] * size[1], pixels.len());
            Self { size, pixels }
        }
        pub fn filled(size: [usize; 2], color: Color32) -> Self {
            Self::new(size, vec![color; size[0] * size[1]])
        }
        pub fn width(&self) -> usize {
            self.size[0]
        }
        pub fn height(&self) -> usize {
            self.size[1]
        }
    }

    impl Index<(usize, usize)> for ColorImage {
        type Output = Color32;
        fn index(&self, (x, y): (usize, usize)) -> &Self::Output {
            &self.pixels[y * self.size[0] + x]
        }
    }
    impl IndexMut<(usize, usize)> for ColorImage {
        fn index_mut(&mut self, (x, y): (usize, usize)) -> &mut Self::Output {
            &mut self.pixels[y * self.size[0] + x]
        }
    }
}

#[path = r"..\..\..\src\capture.rs"]
pub mod capture;
#[path = r"..\..\..\src\inspect.rs"]
pub mod inspect;
pub mod source {
    include!(r"..\..\..\src\source.rs");

    pub fn reviewed(path: &Path) -> Result<Shot> {
        ensure!(
            path.symlink_metadata()?.is_file(),
            "Choose a regular image file, not a link or folder."
        );
        let file = File::open(path)?;
        ensure!(
            file.metadata()?.len() <= 128 << 20,
            "Choose an image up to 128 MiB."
        );
        decode(BufReader::new(file), path)
    }

    fn decode(mut stream: impl BufRead + Seek, path: &Path) -> Result<Shot> {
        let expected = image::ImageFormat::from_path(path)?;
        ensure!(
            image::guess_format(stream.fill_buf()?)? == expected,
            "The picture does not match its filename extension."
        );
        let name = path
            .file_name()
            .context("Choose an image file.")?
            .to_string_lossy()
            .into_owned();
        Shot::read(stream, name)
    }

    #[test]
    fn a_renamed_image_is_rejected_before_replacing_a_measurement() -> Result<()> {
        use std::io::Cursor;
        let mut buffer = Cursor::new(Vec::new());
        image::RgbaImage::new(2, 2).write_to(&mut buffer, image::ImageFormat::Png)?;
        let pixels = buffer.into_inner();
        assert!(decode(Cursor::new(&pixels), Path::new("image.jpg")).is_err());
        assert_eq!(
            decode(Cursor::new(&pixels), Path::new("image.PNG"))?
                .pixels
                .height(),
            2
        );
        Ok(())
    }
}
