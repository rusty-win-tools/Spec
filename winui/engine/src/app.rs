use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rusty_spec_engine::{
    capture::Monitor,
    inspect::{Axis, EdgeOptions, Pixel, Probe, Ruler, checks, contrast, dip, hex, rgb, span},
    source::{Shot, reviewed},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use windows_sys::Win32::UI::{
    HiDpi::{
        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        SetThreadDpiAwarenessContext,
    },
    WindowsAndMessaging::GetForegroundWindow,
};

#[derive(Default)]
pub struct Engine {
    shot: Option<Shot>,
    pending: Option<(isize, Monitor)>,
}

// The engine is a separate process from the per-monitor-aware WinUI host.
// Scope physical coordinates to the two explicit monitor operations.
struct DisplayContext(DPI_AWARENESS_CONTEXT);

impl DisplayContext {
    fn enter(window: isize) -> Result<Self> {
        ensure!(
            window != 0 && unsafe { GetForegroundWindow() } as isize == window,
            "Bring Spec to the foreground and confirm the monitor again."
        );
        let previous =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        ensure!(
            !previous.is_null(),
            "Cannot determine physical monitor coordinates."
        );
        Ok(Self(previous))
    }
}

impl Drop for DisplayContext {
    fn drop(&mut self) {
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Open {
        paths: [PathBuf; 1],
    },
    Paste,
    PrepareCapture {
        window: isize,
    },
    Capture {
        confirmed: bool,
    },
    Clear,
    Frame {
        left: f64,
        top: f64,
        scale: f64,
        width: usize,
        height: usize,
    },
    Loupe {
        pin: [usize; 2],
    },
    Inspect {
        a: [usize; 2],
        b: Option<[usize; 2]>,
        dpi: u32,
        tolerance: u8,
        axis: String,
        radius: usize,
        threshold: u8,
    },
}

fn pixel(shot: &Shot, [x, y]: [usize; 2]) -> Result<Pixel> {
    ensure!(
        x < shot.pixels.width() && y < shot.pixels.height(),
        "Choose a pixel inside the image."
    );
    Ok(Pixel { x, y })
}

fn color(shot: &Shot, p: Pixel, dpi: u32) -> Value {
    let c = p.color(&shot.pixels);
    json!({"hex":hex(c),"rgb":rgb(c),"color":[c.r(),c.g(),c.b()],"coordinates":p.coordinates(dpi)})
}

// Resample only the visible rectangle. Measurements always use the unscaled source.
fn frame(shot: &Shot, left: f64, top: f64, scale: f64, w: usize, h: usize) -> Result<Value> {
    ensure!(
        (1..=4096).contains(&w) && (1..=4096).contains(&h) && w * h <= 4_194_304,
        "The requested viewport is too large."
    );
    ensure!(
        left.is_finite() && top.is_finite() && (0.0001..=512.).contains(&scale),
        "Invalid zoom."
    );
    let mut data = vec![0; w * h * 4];
    let image = &shot.pixels;
    for y in 0..h {
        let row = (top + (y as f64 + 0.5) / scale).floor();
        if !(0.0..image.height() as f64).contains(&row) {
            continue;
        }
        for x in 0..w {
            let col = (left + (x as f64 + 0.5) / scale).floor();
            if !(0.0..image.width() as f64).contains(&col) {
                continue;
            }
            let c = image[(col as usize, row as usize)];
            let i = 4 * (y * w + x);
            data[i..i + 4].copy_from_slice(&[c.b(), c.g(), c.r(), 255]);
        }
    }
    Ok(json!({"pixels":STANDARD.encode(data)}))
}

fn inspect(
    shot: &Shot,
    a: Pixel,
    b: Option<Pixel>,
    dpi: u32,
    tolerance: u8,
    options: EdgeOptions,
) -> Value {
    let image = &shot.pixels;
    let (x1, x2) = span(image, a, Axis::Vertical, tolerance);
    let (y1, y2) = span(image, a, Axis::Horizontal, tolerance);
    let mut result = json!({"a":color(shot,a,dpi),"span":[x1,y1,x2,y2],
        "solid":format!("Width {} px ({:.2} DIP)\nHeight {} px ({:.2} DIP)",x2-x1,dip((x2-x1) as f64,dpi),y2-y1,dip((y2-y1) as f64,dpi))});
    if let Some(b) = b {
        result["b"] = color(shot, b, dpi);
        let ratio = contrast(a.color(image), b.color(image));
        result["ratio"] = json!(ratio);
        result["checks"] = json!(
            checks(ratio)
                .map(|c| json!({"label":c.label,"threshold":c.threshold,"passed":c.passed}))
        );
        let measure = Ruler::between(a, b);
        let [gx, gy] = measure.gaps();
        result["measure"] = json!(
            [
                ("Δ X", measure.dx as f64),
                ("Δ Y", measure.dy as f64),
                ("Length", measure.length()),
                ("Gap X", gx as f64),
                ("Gap Y", gy as f64),
            ]
            .map(|(label, value)| json!({"label":label,"pixels":value,"dips":dip(value,dpi)}))
        );
        let trace = Probe { a, b, options }.scan(image);
        let (across, along) = trace.axis.labels();
        let summary = match trace.reference {
            _ if trace.end - trace.start < 2 => {
                "Extend the line along the selected edge direction.".into()
            }
            Some(pos) => format!(
                "Most common {across} = {pos} px ({:.2} DIP)\n{} detected · {} shifted · {} missing\nLargest shift: {} px ({:.2} DIP)",
                dip(pos as f64, dpi),
                trace.hits,
                trace.shifted,
                trace.missing(),
                trace.largest,
                dip(trace.largest as f64, dpi)
            ),
            None => "No edge found. Move A closer, lower Min jump or increase Radius.".to_owned(),
        };
        result["edge"] = json!({"vertical":trace.axis==Axis::Vertical,"reference":trace.reference.filter(|_|trace.end - trace.start >= 2),
            "hits":trace.hits,"shifted":trace.shifted,
            "start":trace.start,"end":trace.end,"summary":summary,"across":across,"along":along,
            "runs":trace.runs.into_iter().map(|r|[r.start,r.end,r.position]).collect::<Vec<_>>()});
    }
    result
}

impl Engine {
    fn shot(&self) -> Result<&Shot> {
        self.shot.as_ref().context("Open or paste an image first.")
    }
    pub fn handle(&mut self, request: &Value) -> Result<Value> {
        match serde_json::from_value(request.clone())? {
            Request::Open { paths: [path] } => {
                ensure!(
                    crate::store::local(&path)
                        && !path
                            .components()
                            .any(|p| p == std::path::Component::ParentDir),
                    "Choose a local image file."
                );
                ensure!(
                    path.extension()
                        .is_some_and(|ext| ["png", "jpg", "jpeg", "bmp", "webp"]
                            .iter()
                            .any(|s| ext.eq_ignore_ascii_case(s))),
                    "Open a PNG, JPEG, BMP or WebP image."
                );
                self.shot = Some(reviewed(&path)?);
                self.pending = None;
            }
            Request::Paste => {
                self.shot = Some(Shot::paste()?);
                self.pending = None;
            }
            Request::PrepareCapture { window } => {
                self.pending = None;
                let _context = DisplayContext::enter(window)?;
                let monitor = Monitor::of(window)?;
                self.pending = Some((window, monitor));
                return Ok(
                    json!({"width":monitor.width, "height":monitor.height, "dpi":monitor.dpi}),
                );
            }
            Request::Capture { confirmed } => {
                let pending = self.pending.take();
                if !confirmed {
                    return Ok(json!(false));
                }
                let (window, monitor) = pending.context("Review the monitor before capturing.")?;
                let _context = DisplayContext::enter(window)?;
                self.shot = Some(monitor.capture()?);
            }
            Request::Clear => {
                self.pending = None;
                self.shot = None;
                return Ok(json!(true));
            }
            Request::Frame {
                left,
                top,
                scale,
                width,
                height,
            } => return frame(self.shot()?, left, top, scale, width, height),
            Request::Loupe { pin } => {
                let shot = self.shot()?;
                let p = pixel(shot, pin)?;
                let mut cells = vec![];
                for dy in -3..=3 {
                    for dx in -3..=3 {
                        let sample = pixel(
                            shot,
                            [p.x.wrapping_add_signed(dx), p.y.wrapping_add_signed(dy)],
                        );
                        cells.push(sample.ok().map(|s| {
                            let c = s.color(&shot.pixels);
                            [c.r(), c.g(), c.b()]
                        }));
                    }
                }
                return Ok(json!({"hex":hex(p.color(&shot.pixels)),"cells":cells}));
            }
            Request::Inspect {
                a,
                b,
                dpi,
                tolerance,
                axis,
                radius,
                threshold,
            } => {
                ensure!((48..=960).contains(&dpi), "Use 48–960 DPI.");
                ensure!(
                    (1..=48).contains(&radius) && threshold > 0,
                    "Use a radius of 1–48 px and a minimum jump of 1–255."
                );
                let axis = match axis.as_str() {
                    "Auto" => None,
                    "Vertical" => Some(Axis::Vertical),
                    "Horizontal" => Some(Axis::Horizontal),
                    _ => anyhow::bail!("Choose an edge direction."),
                };
                let shot = self.shot()?;
                return Ok(inspect(
                    shot,
                    pixel(shot, a)?,
                    b.map(|p| pixel(shot, p)).transpose()?,
                    dpi,
                    tolerance,
                    EdgeOptions {
                        axis,
                        radius,
                        threshold,
                    },
                ));
            }
        }
        let shot = self.shot()?;
        Ok(
            json!({"name":shot.name,"width":shot.pixels.width(),"height":shot.pixels.height(),
            "dpi":shot.dpi,"flattened":shot.flattened}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_spec_engine::egui::{Color32, ColorImage};
    use std::sync::Arc;

    fn sample() -> Engine {
        let mut pixels = ColorImage::filled([6, 4], Color32::WHITE);
        for y in 0..4 {
            for x in 0..(if y == 3 { 3 } else { 2 }) {
                pixels[(x, y)] = Color32::BLACK;
            }
        }
        Engine {
            pending: None,
            shot: Some(Shot {
                name: "Synthetic".into(),
                pixels: Arc::new(pixels),
                dpi: 96,
                flattened: false,
            }),
        }
    }

    #[test]
    fn a_single_cross_section_does_not_supply_an_alignment_reference() -> Result<()> {
        let data = sample().handle(&json!({"op":"inspect","a":[2,1],"b":[4,1],"dpi":96,
            "tolerance":0,"radius":3,"threshold":24,"axis":"Vertical"}))?;
        assert!(data["edge"]["reference"].is_null());
        assert_eq!(data["edge"]["hits"], 1);
        Ok(())
    }

    #[test]
    fn invalid_image_selections_do_not_discard_the_active_pixels() -> Result<()> {
        let mut engine = sample();
        for paths in [
            json!([]),
            json!(["C:\\one.png", "C:\\two.png"]),
            json!(["C:\\drawing.svg"]),
            json!(["relative.jpg"]),
            json!(["\\\\server\\remote.png"]),
        ] {
            assert!(engine.handle(&json!({"op":"open","paths":paths})).is_err());
            assert_eq!(engine.shot()?.pixels[(1, 1)], Color32::BLACK);
        }
        Ok(())
    }

    #[test]
    fn capture_requires_an_explicit_review_and_cancellation_preserves_the_image() -> Result<()> {
        let mut engine = sample();
        assert_eq!(
            engine.handle(&json!({"op":"capture","confirmed":false}))?,
            false
        );
        assert!(
            engine
                .handle(&json!({"op":"capture","confirmed":true}))
                .is_err()
        );
        assert_eq!(engine.shot()?.name, "Synthetic");
        Ok(())
    }

    #[test]
    fn pins_share_source_across_measurement_contrast_and_edge_reports() -> Result<()> {
        let data = sample().handle(
            &json!({"op":"inspect","a":[2,0],"b":[2,3],"dpi":144,"tolerance":0,
            "radius":3,"threshold":24,"axis":"Auto"}),
        )?;
        assert_eq!(data["ratio"], 21.0);
        assert_eq!(data["span"], json!([2, 0, 6, 3]));
        assert_eq!(data["measure"][1]["dips"], 2.0);
        assert_eq!(data["edge"]["runs"][1], json!([3, 4, 3]));
        Ok(())
    }

    #[test]
    fn viewport_and_loupe_respect_border_and_clear_releases_image() -> Result<()> {
        let mut engine = sample();
        let data = engine
            .handle(&json!({"op":"frame","left":-1,"top":0,"width":4,"height":1,"scale":2}))?;
        let pixels = STANDARD.decode(data["pixels"].as_str().unwrap())?;
        assert_eq!(pixels, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 255]);
        let loupe = json!({"op":"loupe","pin":[0,0]});
        let colors = engine.handle(&loupe)?;
        assert!(colors["cells"][0].is_null());
        assert_eq!(colors["cells"][24], json!([0, 0, 0]));
        assert!(engine.handle(&json!({"op":"loupe","pin":[6,0]})).is_err());
        engine.handle(&json!({"op":"clear"}))?;
        assert!(engine.handle(&loupe).is_err());
        Ok(())
    }
}
