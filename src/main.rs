#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod capture;
mod inspect;
mod inspector;
mod source;

use canvas::{Canvas, Scene};
use capture::Monitor;
use inspector::{COLORS, EDGES, Inspector, MEASURE};
use pulse_ui::{self as pulse, Latest, Shell, eframe, egui::*};
use source::Shot;
use std::{path::PathBuf, sync::Arc, thread};

const PAGES: [(&str, &str); 3] = [
    ("\u{e790}", "Color & contrast"),
    ("\u{ecc6}", "Measure"),
    ("\u{e9d9}", "Edge check"),
];

fn main() {
    pulse::run("Spec", |cc, shell| Spec {
        shell,
        window: pulse::native::window(cc),
        page: COLORS,
        scene: None,
        canvas: Canvas::default(),
        inspector: Inspector::default(),
        loading: None,
        confirm: None,
        error: None,
    });
}

enum Request {
    File(PathBuf),
    Clipboard,
    Capture(Monitor),
}

impl Request {
    fn load(self) -> anyhow::Result<Shot> {
        match self {
            Self::File(path) => Shot::open(&path),
            Self::Clipboard => Shot::paste(),
            Self::Capture(monitor) => monitor.capture(),
        }
    }
}

struct Spec {
    shell: Shell,
    window: isize,
    page: usize,
    scene: Option<Scene>,
    canvas: Canvas,
    inspector: Inspector,
    loading: Option<Arc<Latest<Result<Scene, String>>>>,
    confirm: Option<Monitor>,
    error: Option<String>,
}

impl Spec {
    fn replace(&mut self, scene: Option<Scene>) {
        self.scene = scene;
        self.canvas = Canvas::default();
        self.inspector = Inspector::default();
        self.error = None;
    }

    fn load(&mut self, ctx: &Context, source: Request) {
        let target = Latest::new(ctx);
        let sender = target.clone();
        let ctx = ctx.clone();
        self.error = None;
        match thread::Builder::new()
            .name("Image import".into())
            .spawn(move || {
                let shot = source
                    .load()
                    .map(|shot| Scene::new(&ctx, shot))
                    .map_err(|e| format!("{e:#}"));
                sender.post(shot);
            }) {
            Ok(_) => self.loading = Some(target),
            Err(e) => self.error = Some(format!("Cannot start image import: {e}")),
        }
    }

    fn actions(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let ctx = ui.ctx().clone();
        let can_load = self.loading.is_none() && self.confirm.is_none();
        let open_key = can_load && ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::O));
        let capture_key = can_load
            && ctx.input_mut(|i| i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::S));
        let t = self.shell.t;
        let mut open = open_key;
        let mut capture = capture_key;
        let mut paste = false;
        pulse::header(ui, PAGES[self.page].1, |ui| {
            if !can_load {
                ui.disable();
            }
            open |= pulse::primary(ui, t, "Open image…")
                .on_hover_text("Open an image file  (Ctrl+O)")
                .clicked();
            paste = ui
                .button("Paste image")
                .on_hover_text("Read one image from the clipboard")
                .clicked();
            capture |= ui
                .button("Capture…")
                .on_hover_text("Confirm a single monitor capture  (Ctrl+Shift+S)")
                .clicked();
        });
        if !can_load {
            return;
        }
        if open {
            if let Some(path) = rfd::FileDialog::new()
                .set_parent(frame)
                .add_filter("Screenshots", &["png", "jpg", "jpeg", "bmp", "webp"])
                .pick_file()
            {
                self.load(&ctx, Request::File(path));
            }
        } else if paste {
            self.load(&ctx, Request::Clipboard);
        } else if capture {
            match Monitor::of(self.window) {
                Ok(target) => self.confirm = Some(target),
                Err(e) => self.error = Some(e.to_string()),
            }
        } else {
            let dropped = pulse::dropped(&ctx);
            if dropped.len() > 1 {
                self.error = Some("Drop just one screenshot at a time.".into());
            } else if let Some(path) = dropped.into_iter().next() {
                self.load(&ctx, Request::File(path));
            }
        }
    }

    fn confirmation(&mut self, ctx: &Context) {
        let Some(target) = self.confirm else { return };
        let t = self.shell.t;
        let mut capture = false;
        if pulse::dialog(ctx, t, "Capture this monitor once?", |ui| {
            ui.label(format!(
                "Spec will hide briefly and capture the entire monitor containing this window ({} × {} px, {} DPI).",
                target.width, target.height, target.dpi
            ));
            ui.label("Close sensitive content first. The image replaces the current workspace and stays in memory only.");
            ui.horizontal(|ui| {
                capture = pulse::primary(ui, t, "Capture now").clicked();
                ui.button("Cancel").clicked() || capture
            })
            .inner
        }) {
            self.confirm = None;
            if capture {
                self.load(ctx, Request::Capture(target));
            }
        }
    }

    fn workspace(&mut self, ui: &mut Ui) {
        let t = self.shell.t;
        if self.confirm.is_some() {
            ui.disable();
        }
        if self.loading.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Preparing the image…");
            });
            return;
        }
        if let Some(error) = self.error.as_ref() {
            let dismiss = ui
                .horizontal(|ui| {
                    let dismiss = ui.small_button("Dismiss").clicked();
                    ui.add(Label::new(RichText::new(error).color(t.danger)).wrap());
                    dismiss
                })
                .inner;
            if dismiss {
                self.error = None;
            }
        }
        let Some(scene) = self.scene.as_mut() else {
            ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(16.);
                pulse::empty(ui, t, "\u{e91b}", "Drop a screenshot here",
                    "PNG, JPEG, BMP or WebP. You can also paste an image or confirm a one-time monitor capture.");
                ui.add_space(8.);
                pulse::panel(ui, t, |ui| {
                    ui.label(pulse::section(PAGES[self.page].1));
                    ui.label(match self.page {
                        MEASURE => "Drag between pixels for distances and gaps. Set the source DPI to convert physical pixels to DIPs.",
                        EDGES => "Drag along an expected straight edge to highlight shifts across buttons, columns or rows.",
                        _ => "Pick a text pixel and its background. Copy exact colors and inspect the WCAG contrast checks.",
                    });
                    ui.label(pulse::small(t, "Local only. No automatic capture, clipboard monitoring or screenshot history."));
                });
            });
            return;
        };
        let shot = &mut scene.shot;
        let clear = ui
            .allocate_ui_with_layout(
                vec2(ui.available_width(), pulse::CONTROL),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let clear = ui
                        .button("Clear")
                        .on_hover_text("Release this image and both pins")
                        .clicked();
                    ui.add(DragValue::new(&mut shot.dpi).range(48..=960).suffix(" DPI"))
                        .on_hover_text(
                            "Source DPI: 96 at 100%, 120 at 125%, 144 at 150%, 192 at 200%",
                        );
                    ui.label(pulse::small(
                        t,
                        format!("{} × {} px", shot.pixels.width(), shot.pixels.height()),
                    ));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(&shot.name).truncate())
                            .on_hover_text(&shot.name);
                    });
                    clear
                },
            )
            .inner;
        if clear {
            self.replace(None);
            return;
        }
        if shot.flattened {
            ui.label(pulse::small(
                t,
                "Transparency composited on white for display, sampling and contrast.",
            ));
        }
        let mut copy = None;
        let width = ui.available_width();
        let side = (width * 0.37).clamp(286., 344.);
        let height = ui.available_height().max(1.);
        let gap = ui.spacing().item_spacing.x;
        let layout = Layout::top_down(Align::Min);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2((width - side - gap).max(1.), height), layout, |ui| {
                self.canvas.toolbar(ui, t);
                ui.label(pulse::small(
                    t,
                    "Wheel to zoom · Right-drag to pan · Click or drag to pin",
                ));
                let scan = if self.page == EDGES {
                    self.inspector.scan(self.canvas.pins)
                } else {
                    None
                };
                self.canvas.show(ui, t, scene, scan);
            });
            ui.allocate_ui_with_layout(vec2(side, height), layout, |ui| {
                pulse::card(t)
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ScrollArea::vertical()
                            .id_salt(("inspector", self.page))
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                copy = self.inspector.show(
                                    ui,
                                    t,
                                    self.page,
                                    &scene.shot,
                                    &mut self.canvas,
                                );
                            });
                    });
            });
        });
        if self.confirm.is_none()
            && !ui.ctx().wants_keyboard_input()
            && ui.input_mut(|i| {
                i.consume_key(Modifiers::CTRL, Key::C) || i.events.contains(&Event::Copy)
            })
            && let Some(pixel) = self.canvas.hover.or_else(|| self.canvas.pins.last())
        {
            copy = Some(inspect::hex(pixel.color(&scene.shot.pixels)));
        }
        if let Some(text) = copy {
            ui.ctx().copy_text(text);
            self.shell.notice("Copied to the clipboard.");
        }
    }
}

impl eframe::App for Spec {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        if let Some(result) = self.loading.as_ref().and_then(|job| job.take()) {
            self.loading = None;
            match result {
                Ok(scene) => self.replace(Some(scene)),
                Err(e) => self.error = Some(e),
            }
        }
        self.shell.nav(
            ctx,
            &mut self.page,
            &PAGES,
            "Ctrl+O  Open image\nCtrl+C  Copy pixel\nCtrl+B  Sidebar",
        );
        pulse::body(self.shell.t).show(ctx, |ui| {
            self.actions(ui, frame);
            self.workspace(ui);
        });
        self.confirmation(ctx);
        self.shell.finish(ctx);
    }
}
