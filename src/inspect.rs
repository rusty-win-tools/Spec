use pulse_ui::egui::{Color32, ColorImage};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pixel {
    pub x: usize,
    pub y: usize,
}

impl Pixel {
    pub fn color(self, image: &ColorImage) -> Color32 {
        image[(self.x, self.y)]
    }

    pub fn coordinates(self, dpi: u32) -> String {
        format!(
            "({}, {}) px  ·  ({:.2}, {:.2}) DIP",
            self.x,
            self.y,
            dip(self.x as f64, dpi),
            dip(self.y as f64, dpi)
        )
    }
}

pub fn dip(pixels: f64, dpi: u32) -> f64 {
    pixels * 96.0 / dpi as f64
}

pub fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

pub fn rgb(c: Color32) -> String {
    format!("rgb({}, {}, {})", c.r(), c.g(), c.b())
}

pub fn contrast(a: Color32, b: Color32) -> f64 {
    fn linear(byte: u8) -> f64 {
        let s = f64::from(byte) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    let luminance =
        |c: Color32| 0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b());
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub struct Check {
    pub label: &'static str,
    pub threshold: f64,
    pub passed: bool,
}

pub fn checks(ratio: f64) -> [Check; 5] {
    [
        ("AA · Normal text", 4.5),
        ("AA · Large text", 3.0),
        ("AAA · Normal text", 7.0),
        ("AAA · Large text", 4.5),
        ("AA · UI / graphics", 3.0),
    ]
    .map(|(label, threshold)| Check {
        label,
        threshold,
        passed: ratio >= threshold,
    })
}

pub struct Ruler {
    pub dx: i32,
    pub dy: i32,
}

impl Ruler {
    pub fn between(a: Pixel, b: Pixel) -> Self {
        Self {
            dx: b.x as i32 - a.x as i32,
            dy: b.y as i32 - a.y as i32,
        }
    }

    pub fn length(&self) -> f64 {
        f64::from(self.dx).hypot(f64::from(self.dy))
    }

    pub fn gaps(&self) -> [u32; 2] {
        [self.dx, self.dy].map(|v| v.unsigned_abs().saturating_sub(1))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Vertical,
    Horizontal,
}

impl Axis {
    // The first coordinate crosses the edge; the second runs along it.
    pub fn project(self, p: Pixel) -> (usize, usize) {
        match self {
            Self::Vertical => (p.x, p.y),
            Self::Horizontal => (p.y, p.x),
        }
    }

    pub fn point(self, cross: usize, along: usize) -> Pixel {
        match self {
            Self::Vertical => Pixel { x: cross, y: along },
            Self::Horizontal => Pixel { x: along, y: cross },
        }
    }

    pub fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Vertical => ("X", "Y"),
            Self::Horizontal => ("Y", "X"),
        }
    }
}

fn difference(a: Color32, b: Color32) -> u8 {
    a.r()
        .abs_diff(b.r())
        .max(a.g().abs_diff(b.g()))
        .max(a.b().abs_diff(b.b()))
}

pub fn span(image: &ColorImage, p: Pixel, axis: Axis, tolerance: u8) -> (usize, usize) {
    let (cross, along) = axis.project(p);
    let limit = axis
        .project(Pixel {
            x: image.width(),
            y: image.height(),
        })
        .0;
    let sample = p.color(image);
    let same = |i| difference(sample, axis.point(i, along).color(image)) <= tolerance;
    let (mut start, mut end) = (cross, cross + 1);
    while start > 0 && same(start - 1) {
        start -= 1;
    }
    while end < limit && same(end) {
        end += 1;
    }
    (start, end)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct EdgeOptions {
    pub axis: Option<Axis>,
    pub radius: usize,
    pub threshold: u8,
}

impl Default for EdgeOptions {
    fn default() -> Self {
        Self {
            axis: None,
            radius: 8,
            threshold: 24,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub a: Pixel,
    pub b: Pixel,
    pub options: EdgeOptions,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub position: usize,
}

pub struct Scan {
    pub axis: Axis,
    pub start: usize,
    pub end: usize,
    pub reference: Option<usize>,
    pub hits: usize,
    pub shifted: usize,
    pub largest: usize,
    pub runs: Vec<Run>,
}

impl Scan {
    pub fn missing(&self) -> usize {
        self.end - self.start - self.hits
    }
}

impl Probe {
    pub fn scan(self, image: &ColorImage) -> Scan {
        let Self { a, b, options } = self;
        let axis = options.axis.unwrap_or_else(|| {
            if a.y.abs_diff(b.y) >= a.x.abs_diff(b.x) {
                Axis::Vertical
            } else {
                Axis::Horizontal
            }
        });
        let (aim, from) = axis.project(a);
        let to = axis.project(b).1;
        let (start, end) = (from.min(to), from.max(to) + 1);
        let limit = axis
            .project(Pixel {
                x: image.width(),
                y: image.height(),
            })
            .0;
        let lo = aim.saturating_sub(options.radius).max(1);
        let hi = (aim + options.radius + 1).min(limit);
        let mut histogram = vec![0_usize; hi.saturating_sub(lo)];
        let mut runs = Vec::<Run>::new();
        let mut hits = 0;
        for line in start..end {
            // Choose the nearest qualifying boundary, preferring the sharper one on a tie.
            let boundary = (lo..hi)
                .filter_map(|i| {
                    let left = axis.point(i - 1, line).color(image);
                    let right = axis.point(i, line).color(image);
                    let jump = difference(left, right);
                    (jump >= options.threshold).then_some((i.abs_diff(aim), 255 - jump, i))
                })
                .min();
            if let Some((_, _, position)) = boundary {
                histogram[position - lo] += 1;
                hits += 1;
                if let Some(last) = runs.last_mut()
                    && last.position == position
                    && last.end == line
                {
                    last.end += 1;
                } else {
                    runs.push(Run {
                        start: line,
                        end: line + 1,
                        position,
                    });
                }
            }
        }
        let reference = (lo..hi)
            .filter(|&i| histogram[i - lo] != 0)
            .min_by_key(|&i| (hits - histogram[i - lo], i.abs_diff(aim)));
        let mut shifted = 0;
        let mut largest = 0;
        if let Some(reference) = reference {
            shifted = hits - histogram[reference - lo];
            largest = runs
                .iter()
                .map(|r| r.position.abs_diff(reference))
                .max()
                .unwrap_or(0);
        }
        Scan {
            axis,
            start,
            end,
            reference,
            hits,
            shifted,
            largest,
            runs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Color32 as C;

    #[test]
    fn wcag_linearizes_srgb_and_assesses_without_rounding_up() {
        assert_eq!(contrast(C::BLACK, C::WHITE), 21.0);
        assert_eq!(contrast(C::RED, C::RED), 1.0);
        let ratio = contrast(C::from_gray(119), C::WHITE);
        assert!((ratio - 4.47809).abs() < 0.0001);
        assert_eq!(
            checks(ratio).map(|c| c.passed),
            [false, true, false, false, true]
        );
        assert!(!checks(4.49999)[0].passed);
        assert!(checks(4.5)[0].passed);
        assert_eq!(checks(7.).map(|c| c.passed), [true; 5]);
    }

    #[test]
    fn measures_signed_centers_exclusive_gaps_and_dips() {
        let a = Pixel { x: 5, y: 0 };
        let b = Pixel { x: 2, y: 4 };
        let measure = Ruler::between(a, b);
        assert_eq!((measure.dx, measure.dy, measure.length()), (-3, 4, 5.));
        assert_eq!(measure.gaps(), [2, 3]);
        assert_eq!(Ruler::between(a, a).gaps(), [0, 0]);
        assert_eq!(dip(15., 144), 10.);
        assert_eq!(b.coordinates(192), "(2, 4) px  ·  (1.00, 2.00) DIP");
    }

    #[test]
    fn measures_a_gutter_against_the_seed_not_a_drifting_gradient() {
        let image = ColorImage::new([6, 1], [2, 9, 10, 11, 12, 80].map(C::from_gray).to_vec());
        let a = Pixel { x: 2, y: 0 };
        assert_eq!(span(&image, a, Axis::Vertical, 1), (1, 4));
        assert_eq!(span(&image, a, Axis::Horizontal, 1), (0, 1));
    }

    #[test]
    fn locates_two_pixel_step_and_distinguishes_missing_rows_from_offset_edges() {
        let mut image = ColorImage::filled([12, 9], C::WHITE);
        for y in 0..9 {
            if y == 5 {
                continue;
            }
            let boundary = if y < 5 { 4 } else { 6 };
            for x in boundary..12 {
                image[(x, y)] = C::BLACK;
            }
        }
        let probe = Probe {
            a: Pixel { x: 4, y: 0 },
            b: Pixel { x: 5, y: 8 },
            options: EdgeOptions::default(),
        };
        let scan = probe.scan(&image);
        assert_eq!(scan.axis, Axis::Vertical);
        assert_eq!(scan.reference, Some(4));
        assert_eq!(
            (scan.hits, scan.shifted, scan.largest, scan.missing()),
            (8, 3, 2, 1)
        );
        assert_eq!(
            scan.runs[1],
            Run {
                start: 6,
                end: 9,
                position: 6
            }
        );
        let narrow = Probe {
            options: EdgeOptions {
                radius: 1,
                ..Default::default()
            },
            ..probe
        };
        assert_eq!(narrow.scan(&image).missing(), 4);
    }

    #[test]
    fn horizontal_reverse_scan_honors_minimum_jump_and_border() {
        let mut image = ColorImage::filled([5, 3], C::WHITE);
        for x in 0..5 {
            image[(x, 0)] = C::from_gray(238);
        }
        let mut probe = Probe {
            a: Pixel { x: 4, y: 0 },
            b: Pixel { x: 0, y: 1 },
            options: EdgeOptions::default(),
        };
        assert_eq!(probe.scan(&image).reference, None);
        probe.options.threshold = 17;
        let scan = probe.scan(&image);
        assert_eq!(scan.axis, Axis::Horizontal);
        assert_eq!(scan.reference, Some(1));
        assert_eq!(scan.hits, 5);
        let one = ColorImage::filled([1, 1], C::WHITE);
        let point = Probe {
            a: Pixel::default(),
            b: Pixel::default(),
            ..probe
        };
        assert_eq!(point.scan(&one).missing(), 1);
    }
}
