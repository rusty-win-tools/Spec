use crate::{
    inspect::{Axis, Pixel, Ruler, Scan},
    source::Shot,
};
use pulse_ui::{Palette, egui::*, small};

pub struct Scene {
    pub shot: Shot,
    tiles: Vec<(Vec2, TextureHandle)>,
}

impl Scene {
    pub fn new(ctx: &Context, shot: Shot) -> Self {
        let pixels = &shot.pixels;
        let side = ctx.input(|i| i.max_texture_side).max(1);
        let mut tiles = Vec::new();
        if pixels.width().max(pixels.height()) <= side {
            let texture = ctx.load_texture("image", pixels.clone(), TextureOptions::NEAREST);
            tiles.push((Vec2::ZERO, texture));
        } else {
            // Keep full-resolution samples even on GPUs with a small maximum texture.
            for y in (0..pixels.height()).step_by(side) {
                for x in (0..pixels.width()).step_by(side) {
                    let size = [side.min(pixels.width() - x), side.min(pixels.height() - y)];
                    let tile = pixels.region_by_pixels([x, y], size);
                    let texture = ctx.load_texture("tile", tile, TextureOptions::NEAREST);
                    tiles.push((vec2(x as f32, y as f32), texture));
                }
            }
        }
        Self { shot, tiles }
    }
}

#[derive(Default, Copy, Clone, PartialEq)]
pub enum Pin {
    #[default]
    A,
    B,
}

#[derive(Default, Clone, Copy, PartialEq)]
pub struct Pins {
    pub a: Option<Pixel>,
    pub b: Option<Pixel>,
    pub next: Pin,
    pub dragging: bool,
}

impl Pins {
    pub fn last(self) -> Option<Pixel> {
        match self.next {
            Pin::B => self.a.or(self.b),
            Pin::A => self.b.or(self.a),
        }
    }

    pub fn put(&mut self, at: Pixel) {
        match self.next {
            Pin::A => {
                self.a = Some(at);
                self.next = Pin::B;
            }
            Pin::B => {
                self.b = Some(at);
                self.next = Pin::A;
            }
        }
    }

    fn nudge(&mut self, dx: isize, dy: isize, image: &ColorImage) {
        let Some(mut pixel) = self.last() else { return };
        pixel.x = pixel.x.saturating_add_signed(dx).min(image.width() - 1);
        pixel.y = pixel.y.saturating_add_signed(dy).min(image.height() - 1);
        if (self.next == Pin::B && self.a.is_some()) || self.b.is_none() {
            self.a = Some(pixel);
        } else {
            self.b = Some(pixel);
        }
    }
}

#[derive(Clone, Copy)]
struct Transform {
    origin: Pos2,
    scale: f32,
    size: Vec2,
}

impl Transform {
    fn pixel(self, position: Pos2) -> Option<Pixel> {
        let p = (position - self.origin) / self.scale;
        (p.x >= 0. && p.y >= 0. && p.x < self.size.x && p.y < self.size.y).then_some(Pixel {
            x: p.x as usize,
            y: p.y as usize,
        })
    }

    fn position(self, p: Pixel) -> Pos2 {
        self.origin + vec2(p.x as f32 + 0.5, p.y as f32 + 0.5) * self.scale
    }

    fn boundary(self, axis: Axis, cross: usize, along: usize) -> Pos2 {
        let p = axis.point(cross, along);
        self.origin + vec2(p.x as f32, p.y as f32) * self.scale
    }

    fn rect(self) -> Rect {
        Rect::from_min_size(self.origin, self.size * self.scale)
    }
}

pub struct Canvas {
    center: Vec2,
    zoom: f32,
    fit: bool,
    hand: bool,
    grid: bool,
    pub pins: Pins,
    pub hover: Option<Pixel>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            center: Vec2::ZERO,
            zoom: 1.,
            fit: true,
            hand: false,
            grid: true,
            pins: Pins::default(),
            hover: None,
        }
    }
}

impl Canvas {
    pub fn focus(&mut self, p: Pixel) {
        self.center = vec2(p.x as f32 + 0.5, p.y as f32 + 0.5);
        self.fit = false;
        self.zoom = self.zoom.max(12.);
    }

    fn transform(&mut self, viewport: Rect, size: Vec2, ppp: f32) -> Transform {
        if self.fit {
            let fit = (viewport.size() - Vec2::splat(20.)).max(Vec2::splat(1.)) / size;
            self.zoom = (fit.min_elem() * ppp).min(32.);
            self.center = size / 2.;
        }
        self.center = self.center.clamp(Vec2::ZERO, size);
        let scale = self.zoom / ppp;
        let mut origin = viewport.center() - self.center * scale;
        if self.zoom >= 1. {
            origin = pos2(
                (origin.x * ppp).round() / ppp,
                (origin.y * ppp).round() / ppp,
            );
        }
        Transform {
            origin,
            scale,
            size,
        }
    }

    fn zoom_by(&mut self, factor: f32, offset: Vec2) {
        let old = self.zoom;
        self.fit = false;
        self.zoom = (self.zoom * factor).clamp(0.002, 128.);
        self.center += offset * (1. / old - 1. / self.zoom);
    }

    pub fn toolbar(&mut self, ui: &mut Ui, t: Palette) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = vec2(7., 4.);
            ui.spacing_mut().item_spacing.x = 4.;
            if ui.button("−").on_hover_text("Zoom out  (−)").clicked() {
                self.zoom_by(0.5, Vec2::ZERO);
            }
            if ui.button("+").on_hover_text("Zoom in  (+)").clicked() {
                self.zoom_by(2., Vec2::ZERO);
            }
            if ui
                .selectable_label(self.fit, "Fit")
                .on_hover_text("Fit image  (F)")
                .clicked()
            {
                self.fit = true;
            }
            if ui
                .selectable_label(!self.fit && self.zoom == 1., "1:1")
                .on_hover_text("One screen pixel per image pixel  (1)")
                .clicked()
            {
                self.fit = false;
                self.zoom = 1.;
            }
            ui.toggle_value(&mut self.hand, "Pan")
                .on_hover_text("Pan with a left drag instead of placing pins");
            ui.toggle_value(&mut self.grid, "Grid")
                .on_hover_text("Show pixel grid at high zoom");
            ui.label(small(t, format!("{:.0}%", self.zoom * 100.)));
        });
    }

    pub fn show(&mut self, ui: &mut Ui, t: Palette, scene: &Scene, scan: Option<&Scan>) {
        let (rect, response) = ui.allocate_exact_size(
            ui.available_size().max(vec2(1., 1.)),
            Sense::click_and_drag(),
        );
        let image = &scene.shot.pixels;
        let size = vec2(image.width() as f32, image.height() as f32);
        let ppp = ui.ctx().pixels_per_point();
        if ui.is_enabled() && (!ui.ctx().wants_keyboard_input() || response.has_focus()) {
            self.shortcuts(ui, image);
        }
        let point = response.hover_pos();
        if let Some(p) = point {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0. {
                self.zoom_by((wheel / 180.).exp(), (p - rect.center()) * ppp);
            }
        }
        let panning = response.dragged_by(PointerButton::Middle)
            || response.dragged_by(PointerButton::Secondary)
            || (self.hand && response.dragged_by(PointerButton::Primary));
        if panning {
            self.fit = false;
            self.center -= response.drag_delta() * ppp / self.zoom;
        }
        let tr = self.transform(rect, size, ppp);
        self.hover = point.and_then(|p| tr.pixel(p));
        let before = self.pins;
        if !self.hand && !panning {
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = response.interact_pointer_pos().and_then(|p| tr.pixel(p))
            {
                self.pins.put(at);
            }
            if response.drag_started_by(PointerButton::Primary)
                && let Some(at) = ui
                    .input(|i| i.pointer.press_origin())
                    .and_then(|p| tr.pixel(p))
            {
                self.pins = Pins {
                    a: Some(at),
                    b: Some(at),
                    dragging: true,
                    next: Pin::A,
                };
            }
            if self.pins.dragging
                && let Some(at) = response.interact_pointer_pos().and_then(|p| tr.pixel(p))
            {
                self.pins.b = Some(at);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.pins.dragging = false;
        }
        response.on_hover_cursor(if panning {
            CursorIcon::Grabbing
        } else if self.hand {
            CursorIcon::Grab
        } else {
            CursorIcon::Crosshair
        });

        let draw = ui.painter_at(rect);
        draw.rect_filled(rect, 8, t.surface);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        for (offset, tile) in &scene.tiles {
            let bounds =
                Rect::from_min_size(tr.origin + *offset * tr.scale, tile.size_vec2() * tr.scale);
            if rect.intersects(bounds) {
                draw.image(tile.id(), bounds, uv, Color32::WHITE);
            }
        }
        if self.grid && tr.scale >= 9. {
            draw_grid(&draw, tr);
        }
        if let Some(scan) = scan
            && self.pins == before
        {
            draw_scan(&draw, tr, scan, t);
        }
        if let (Some(a), Some(b)) = (self.pins.a, self.pins.b) {
            let points = [tr.position(a), tr.position(b)];
            if scan.is_none() {
                outlined_line(&draw, points, t.series[2]);
            }
            if self.pins.dragging {
                let d = Ruler::between(a, b);
                tag(
                    &draw,
                    points[0].lerp(points[1], 0.5),
                    &format!("{:.2} px", d.length()),
                    t.ink,
                    t.panel,
                );
            }
        }
        for (pin, label, color) in [
            (self.pins.a, "A", t.accent),
            (self.pins.b, "B", t.series[3]),
        ] {
            if let Some(pixel) = pin {
                let p = tr.position(pixel);
                let r = (tr.scale * 0.7).clamp(5., 16.);
                draw.circle_stroke(p, r, (4., Color32::BLACK));
                draw.circle_stroke(p, r, (2., color));
                tag(&draw, p + vec2(0., -r - 13.), label, t.contrast, color);
            }
        }
        if let Some(pixel) = self.hover
            && !panning
            && !self.hand
        {
            let cell = Rect::from_center_size(tr.position(pixel), Vec2::splat(tr.scale.max(5.)));
            draw.rect_stroke(cell, 0, (3., Color32::BLACK), StrokeKind::Middle);
            draw.rect_stroke(cell, 0, (1., Color32::WHITE), StrokeKind::Middle);
        }
        draw.rect_stroke(rect, 8, (1., t.line), StrokeKind::Inside);
    }

    fn shortcuts(&mut self, ui: &Ui, image: &ColorImage) {
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::F) {
                self.fit = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Num1) {
                self.fit = false;
                self.zoom = 1.;
            }
            if i.consume_key(Modifiers::NONE, Key::Plus)
                || i.consume_key(Modifiers::NONE, Key::Equals)
            {
                self.zoom_by(2., Vec2::ZERO);
            }
            if i.consume_key(Modifiers::NONE, Key::Minus) {
                self.zoom_by(0.5, Vec2::ZERO);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                self.pins = Pins::default();
                self.hand = false;
            }
            for (key, dx, dy) in [
                (Key::ArrowUp, 0, -1),
                (Key::ArrowDown, 0, 1),
                (Key::ArrowLeft, -1, 0),
                (Key::ArrowRight, 1, 0),
            ] {
                if i.consume_key(Modifiers::NONE, key) {
                    self.pins.nudge(dx, dy, image);
                }
            }
        });
    }
}

fn draw_grid(draw: &Painter, tr: Transform) {
    let visible = draw.clip_rect().intersect(tr.rect());
    if !visible.is_positive() {
        return;
    }
    let stroke = (1., Color32::from_black_alpha(54));
    let start = (visible.min - tr.origin) / tr.scale;
    let end = (visible.max - tr.origin) / tr.scale;
    for x in start.x.ceil() as usize..=end.x as usize {
        draw.vline(tr.origin.x + x as f32 * tr.scale, visible.y_range(), stroke);
    }
    for y in start.y.ceil() as usize..=end.y as usize {
        draw.hline(visible.x_range(), tr.origin.y + y as f32 * tr.scale, stroke);
    }
}

fn outlined_line(draw: &Painter, points: [Pos2; 2], color: Color32) {
    draw.line_segment(points, (3., Color32::from_black_alpha(192)));
    draw.line_segment(points, (1.5, color));
}

fn draw_scan(draw: &Painter, tr: Transform, scan: &Scan, t: Palette) {
    let Some(reference) = scan.reference else {
        return;
    };
    let segment = |position, start, end| {
        [
            tr.boundary(scan.axis, position, start),
            tr.boundary(scan.axis, position, end),
        ]
    };
    outlined_line(draw, segment(reference, scan.start, scan.end), t.series[2]);
    for run in &scan.runs {
        let points = segment(run.position, run.start, run.end);
        if draw
            .clip_rect()
            .intersects(Rect::from_two_pos(points[0], points[1]))
        {
            let color = if run.position == reference {
                t.accent
            } else {
                t.warning
            };
            outlined_line(draw, points, color);
        }
    }
}

fn tag(draw: &Painter, p: Pos2, label: &str, ink: Color32, fill: Color32) {
    if !draw.clip_rect().expand(32.).contains(p) {
        return;
    }
    let text = draw.layout_no_wrap(label.to_owned(), pulse_ui::bold(13.), ink);
    let bounds = Rect::from_center_size(p, text.size());
    draw.rect_filled(bounds.expand2(vec2(5., 2.)), 4, fill);
    draw.galley(bounds.min, text, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_to_one_is_in_device_pixels_and_zoom_preserves_cursor_sample() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 300.));
        let size = vec2(1000., 800.);
        let mut canvas = Canvas {
            fit: false,
            center: size / 2.,
            ..Default::default()
        };
        let tr = canvas.transform(rect, size, 2.);
        assert_eq!(tr.scale, 0.5);
        let cursor = pos2(130.25, 100.25);
        let pixel = Pixel { x: 360, y: 300 };
        assert_eq!(tr.pixel(cursor), Some(pixel));
        assert_eq!(tr.pixel(tr.rect().right_bottom()), None);
        canvas.zoom_by(8., (cursor - rect.center()) * 2.);
        let zoomed = canvas.transform(rect, size, 2.);
        assert_eq!(zoomed.pixel(cursor), Some(pixel));
    }

    #[test]
    fn nudge_clamps_to_the_image_and_does_not_move_the_other_endpoint() {
        let image = ColorImage::filled([8, 8], Color32::WHITE);
        let mut pins = Pins::default();
        pins.put(Pixel::default());
        pins.put(Pixel { x: 2, y: 7 });
        pins.nudge(-1, 1, &image);
        assert_eq!(pins.a, Some(Pixel::default()));
        assert_eq!(pins.b, Some(Pixel { x: 1, y: 7 }));
    }

    #[test]
    fn large_synthetic_images_are_tiled_without_resampling() {
        let ctx = Context::default();
        let raw = RawInput {
            max_texture_side: Some(1024),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            let image = Shot::screen(1025, 1, 96, &[4, 8, 32, 0].repeat(1025)).unwrap();
            let scene = Scene::new(ctx, image);
            assert_eq!(scene.tiles.len(), 2);
            assert_eq!(scene.tiles[1].1.size(), [1, 1]);
            assert_eq!(scene.shot.pixels[(1024, 0)], Color32::from_rgb(32, 8, 4));
        });
    }

    #[test]
    fn canvas_paints_the_whole_texture_at_device_pixel_scale() {
        let ctx = Context::default();
        let shot = Shot::screen(100, 60, 144, &[22, 44, 66, 0].repeat(6000)).unwrap();
        let scene = Scene::new(&ctx, shot);
        let mut canvas = Canvas {
            fit: false,
            center: vec2(50., 30.),
            ..Default::default()
        };
        let output = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                canvas.show(ui, Palette::new(false, "Spec"), &scene, None);
            });
        });
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        let image = primitives
            .iter()
            .find_map(|p| match &p.primitive {
                epaint::Primitive::Mesh(mesh) if mesh.texture_id == scene.tiles[0].1.id() => {
                    Some(mesh)
                }
                _ => None,
            })
            .expect("expected an image mesh");
        let positions: Vec<_> = image.vertices.iter().map(|v| v.pos).collect();
        let uv: Vec<_> = image.vertices.iter().map(|v| v.uv).collect();
        assert_eq!(Rect::from_points(&positions).size(), vec2(100., 60.));
        assert_eq!(
            Rect::from_points(&uv),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
        );
    }
}
