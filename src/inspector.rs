use crate::{
    canvas::{Canvas, Pin, Pins},
    inspect::{
        Axis, EdgeOptions, Pixel, Probe, Ruler, Scan, checks, contrast, dip, hex, rgb, span,
    },
    source::Shot,
};
use pulse_ui::{Latest, Palette, bold, egui::*, section, small};
use std::{fmt::Write, sync::Arc, thread};

pub const COLORS: usize = 0;
pub const MEASURE: usize = 1;
pub const EDGES: usize = 2;

#[derive(Default)]
pub struct Inspector {
    tolerance: u8,
    options: EdgeOptions,
    pending: Option<Arc<Latest<(Probe, Scan)>>>,
    result: Option<(Probe, Scan)>,
    error: Option<String>,
}

impl Inspector {
    fn probe(&self, pins: Pins) -> Option<Probe> {
        if pins.dragging {
            return None;
        }
        Some(Probe {
            a: pins.a?,
            b: pins.b?,
            options: self.options,
        })
    }

    pub fn scan(&self, pins: Pins) -> Option<&Scan> {
        let probe = self.probe(pins)?;
        self.result
            .as_ref()
            .filter(|(key, _)| *key == probe)
            .map(|(_, scan)| scan)
    }

    fn request_scan(&mut self, ctx: &Context, image: &Arc<ColorImage>, pins: Pins) {
        if let Some(result) = self.pending.as_ref().and_then(|job| job.take()) {
            self.pending = None;
            self.result = Some(result);
            ctx.request_repaint();
        }
        let Some(probe) = self.probe(pins) else {
            return;
        };
        if self.pending.is_some() || self.error.is_some() || self.scan(pins).is_some() {
            return;
        }
        let target = Latest::new(ctx);
        let sender = target.clone();
        let image = image.clone();
        match thread::Builder::new()
            .name("Edge scan".into())
            .spawn(move || {
                sender.post((probe, probe.scan(&image)));
            }) {
            Ok(_) => self.pending = Some(target),
            Err(e) => self.error = Some(format!("Could not start edge scan: {e}")),
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: Palette,
        page: usize,
        shot: &Shot,
        canvas: &mut Canvas,
    ) -> Option<String> {
        let mut copy = None;
        ui.spacing_mut().item_spacing.y = 6.;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x = 8.;
            ui.label(small(t, "Next pin"));
            ui.selectable_value(&mut canvas.pins.next, Pin::A, "A");
            ui.selectable_value(&mut canvas.pins.next, Pin::B, "B");
            if ui
                .button("Reset")
                .on_hover_text("Clear both pins  (Esc)")
                .clicked()
            {
                canvas.pins = Pins::default();
            }
        });
        let pins = canvas.pins;
        if let Some(p) = canvas.hover.or_else(|| pins.last()) {
            loupe(ui, t, shot, p);
        } else {
            ui.label(small(
                t,
                "Hover for a pixel preview. Click twice or drag from A to B.",
            ));
        }
        ui.separator();
        match page {
            COLORS => colors(ui, t, shot, pins, &mut copy),
            MEASURE => ruler(ui, t, shot, pins, &mut self.tolerance, &mut copy),
            EDGES => self.edges(ui, t, shot, canvas, &mut copy),
            _ => unreachable!(),
        }
        copy
    }

    fn edges(
        &mut self,
        ui: &mut Ui,
        t: Palette,
        shot: &Shot,
        canvas: &mut Canvas,
        copy: &mut Option<String>,
    ) {
        ui.label(section("Trace an edge"));
        ui.label(small(
            t,
            "Start A on an edge. Drag along it to B, across any gaps. Auto uses the longer axis.",
        ));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x = 7.;
            ui.selectable_value(&mut self.options.axis, None, "Auto");
            ui.selectable_value(&mut self.options.axis, Some(Axis::Vertical), "Vertical");
            ui.selectable_value(&mut self.options.axis, Some(Axis::Horizontal), "Horizontal");
        });
        ui.add(Slider::new(&mut self.options.radius, 1..=48).text("Radius (px)"))
            .on_hover_text("Search this far on either side of A");
        ui.add(Slider::new(&mut self.options.threshold, 1..=255).text("Min jump"))
            .on_hover_text("Minimum change in any red, green or blue channel");
        self.request_scan(ui.ctx(), &shot.pixels, canvas.pins);
        if let Some(message) = &self.error {
            ui.colored_label(t.danger, message);
            if ui.button("Retry").clicked() {
                self.error = None;
            }
            return;
        }
        let Some(scan) = self.scan(canvas.pins) else {
            if self.pending.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Tracing…");
                });
            }
            return;
        };
        if scan.end - scan.start < 2 {
            ui.colored_label(
                t.warning,
                "Extend the line along the selected edge direction.",
            );
            return;
        }
        let Some(reference) = scan.reference else {
            ui.colored_label(
                t.warning,
                "No edge here. Move A closer, lower Min jump or widen the radius.",
            );
            return;
        };
        let (cross, along) = scan.axis.labels();
        let summary = format!(
            "Most common {cross} = {reference} px ({:.2} DIP)\n{} detected · {} shifted · {} missing\nLargest shift: {} px ({:.2} DIP)",
            dip(reference as f64, shot.dpi),
            scan.hits,
            scan.shifted,
            scan.missing(),
            scan.largest,
            dip(scan.largest as f64, shot.dpi)
        );
        ui.separator();
        ui.label(&summary);
        if ui.button("Copy edge report").clicked() {
            let mut report = summary;
            for run in &scan.runs {
                let _ = write!(
                    report,
                    "\n{along} {}–{}: {cross} {} px ({:+} px)",
                    run.start,
                    run.end - 1,
                    run.position,
                    run.position as i32 - reference as i32
                );
            }
            *copy = Some(report);
        }
        if scan.hits < 2 {
            ui.colored_label(t.warning, "Only one line detected. Try a longer edge.");
        } else if scan.shifted == 0 {
            ui.colored_label(t.accent, "All detected boundaries line up.");
        } else {
            ui.colored_label(t.warning, "Shifted runs · select to zoom");
            for (i, run) in scan
                .runs
                .iter()
                .filter(|run| run.position != reference)
                .enumerate()
            {
                if i == 40 {
                    ui.label(small(t, "First 40 runs shown. Copy the report for all."));
                    break;
                }
                let delta = run.position as i32 - reference as i32;
                if ui
                    .button(format!(
                        "{along} {}–{}    {cross} {}   {delta:+} px",
                        run.start,
                        run.end - 1,
                        run.position
                    ))
                    .clicked()
                {
                    canvas.focus(scan.axis.point(run.position, run.start));
                }
            }
        }
        ui.label(small(
            t,
            "Blue: reference. Green: aligned. Amber: offset. Empty lines do not count as shifts.",
        ));
    }
}

fn loupe(ui: &mut Ui, t: Palette, shot: &Shot, p: Pixel) {
    let color = p.color(&shot.pixels);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(70., 70.), Sense::hover());
        let draw = ui.painter_at(rect);
        draw.rect_filled(rect, 0, t.surface);
        for y in 0..7 {
            for x in 0..7 {
                let ix = (p.x + x).checked_sub(3);
                let iy = (p.y + y).checked_sub(3);
                if let (Some(ix), Some(iy)) = (ix, iy)
                    && ix < shot.pixels.width()
                    && iy < shot.pixels.height()
                {
                    let min = rect.min + vec2(x as f32, y as f32) * 10.;
                    draw.rect_filled(
                        Rect::from_min_size(min, vec2(10., 10.)),
                        0,
                        shot.pixels[(ix, iy)],
                    );
                }
            }
        }
        let cell = Rect::from_center_size(rect.center(), vec2(10., 10.));
        draw.rect_stroke(cell, 0, (3., Color32::BLACK), StrokeKind::Middle);
        draw.rect_stroke(cell, 0, (1., Color32::WHITE), StrokeKind::Middle);
        ui.vertical(|ui| {
            ui.label(RichText::new(hex(color)).monospace().strong());
            ui.label(small(t, format!("X {}  Y {} px", p.x, p.y)));
            ui.label(small(
                t,
                format!(
                    "{:.2}, {:.2} DIP",
                    dip(p.x as f64, shot.dpi),
                    dip(p.y as f64, shot.dpi)
                ),
            ));
        });
    });
}

fn colors(ui: &mut Ui, t: Palette, shot: &Shot, pins: Pins, copy: &mut Option<String>) {
    for (pin, name) in [(pins.a, "A · Text"), (pins.b, "B · Background")] {
        let Some(pixel) = pin else {
            ui.label(small(t, format!("{name} — not picked")));
            continue;
        };
        let color = pixel.color(&shot.pixels);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x = 6.;
            let (r, _) = ui.allocate_exact_size(vec2(30., 30.), Sense::hover());
            ui.painter().rect_filled(r, 5, color);
            ui.painter()
                .rect_stroke(r, 5, (1., t.line), StrokeKind::Inside);
            ui.label(&name[..1]).on_hover_text(name);
            if ui
                .button(RichText::new(hex(color)).monospace())
                .on_hover_text("Copy hex")
                .clicked()
            {
                *copy = Some(hex(color));
            }
            if ui
                .button("RGB")
                .on_hover_text(format!("Copy {}", rgb(color)))
                .clicked()
            {
                *copy = Some(rgb(color));
            }
        });
        ui.label(small(t, pixel.coordinates(shot.dpi)));
    }
    let (Some(a), Some(b)) = (pins.a, pins.b) else {
        ui.label(small(
            t,
            "Pick the text and background to check WCAG contrast. Avoid antialiased edges.",
        ));
        return;
    };
    let (fg, bg) = (a.color(&shot.pixels), b.color(&shot.pixels));
    let ratio = contrast(fg, bg);
    let (sample, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::hover());
    ui.painter().rect_filled(sample, 6, bg);
    ui.painter().text(
        sample.center(),
        Align2::CENTER_CENTER,
        "Aa  Sample",
        bold(24.),
        fg,
    );
    ui.label(section(format!("{ratio:.3} : 1  ·  WCAG 2.2")));
    let mut summary = format!("{} on {}  ·  {ratio:.3}:1", hex(fg), hex(bg));
    for check in checks(ratio) {
        let verdict = if check.passed { "Pass" } else { "Fail" };
        let label = format!("{}  ·  {}:1", check.label, check.threshold);
        ui.horizontal(|ui| {
            ui.label(small(t, &label));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.colored_label(if check.passed { t.accent } else { t.danger }, verdict);
            });
        });
        let _ = write!(summary, "\n{label}  {verdict}");
    }
    if ui.button("Copy contrast report").clicked() {
        *copy = Some(summary);
    }
    ui.label(small(
        t,
        "Large text: at least 18 pt regular or 14 pt bold. Tests use the unrounded ratio.",
    ));
}

fn ruler(
    ui: &mut Ui,
    t: Palette,
    shot: &Shot,
    pins: Pins,
    tolerance: &mut u8,
    copy: &mut Option<String>,
) {
    ui.label(section("Distance & gaps"));
    let Some(a) = pins.a else {
        ui.label(small(
            t,
            "Drag across a gap or place A within a solid gutter to measure its width and height.",
        ));
        return;
    };
    let mut summary = format!("A  {}", a.coordinates(shot.dpi));
    ui.label(small(t, &summary));
    if let Some(b) = pins.b {
        let row = format!("B  {}", b.coordinates(shot.dpi));
        ui.label(small(t, &row));
        let _ = write!(summary, "\n{row}");
        let m = Ruler::between(a, b);
        let [gx, gy] = m.gaps();
        Grid::new("ruler").spacing([10., 6.]).show(ui, |ui| {
            for heading in ["A → B", "Pixels", "DIP"] {
                ui.label(small(t, heading));
            }
            ui.end_row();
            for (label, value) in [
                ("Δ X", m.dx as f64),
                ("Δ Y", m.dy as f64),
                ("Length", m.length()),
                ("Gap X", gx as f64),
                ("Gap Y", gy as f64),
            ] {
                let adjusted = dip(value, shot.dpi);
                ui.label(label);
                ui.monospace(format!("{value:.2}"));
                ui.monospace(format!("{adjusted:.2}"));
                ui.end_row();
                let _ = write!(summary, "\n{label}: {value:.2} px ({adjusted:.2} DIP)");
            }
        });
        ui.label(small(
            t,
            "Length joins pixel centers. Gaps exclude both endpoint pixels on each axis.",
        ));
    }
    ui.separator();
    ui.label(section("Solid span at A"));
    ui.add(Slider::new(tolerance, 0..=64).text("Tolerance"))
        .on_hover_text("Allowed difference per color channel from A");
    for (label, axis) in [("Width", Axis::Vertical), ("Height", Axis::Horizontal)] {
        let (start, end) = span(&shot.pixels, a, axis, *tolerance);
        let size = end - start;
        let row = format!("{label}: {size} px · {:.2} DIP", dip(size as f64, shot.dpi));
        ui.label(&row)
            .on_hover_text(format!("Pixels {start} to {} inclusive", end - 1));
        let _ = write!(summary, "\n{row}");
    }
    if ui.button("Copy measurements").clicked() {
        *copy = Some(summary);
    }
}
