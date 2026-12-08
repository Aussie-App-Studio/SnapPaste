use crate::config::{
    last_thumb_path, load_config, load_state, save_config, Config, DaemonState, ResizeMode,
};
use crate::watcher::decode_and_prepare_image;
use crate::win_util::{
    copy_image_to_clipboard, set_mute_windows_photo_toast, set_start_with_windows,
};
use eframe::egui::{self, Color32, Margin, RichText, Rounding, Stroke, Vec2};
use std::time::{Duration, Instant};

const BG_CANVAS: Color32 = Color32::from_rgb(20, 22, 27);
const BG_CARD: Color32 = Color32::from_rgb(28, 31, 38);
const BG_INPUT: Color32 = Color32::from_rgb(22, 25, 31);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(44, 49, 60);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(240, 243, 248);
const TEXT_MUTED: Color32 = Color32::from_rgb(142, 150, 166);
const ACCENT_BLUE: Color32 = Color32::from_rgb(79, 140, 255);
const ACCENT_GREEN: Color32 = Color32::from_rgb(52, 211, 153);
const ACCENT_AMBER: Color32 = Color32::from_rgb(245, 158, 11);

struct SnapPasteApp {
    cfg: Config,
    state: DaemonState,
    last_refresh: Instant,
    thumb_tex: Option<egui::TextureHandle>,
    loaded_thumb_name: Option<String>,
    saved_until: Option<Instant>,
    copied_until: Option<Instant>,
}

impl SnapPasteApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_modern_theme(&cc.egui_ctx);
        Self {
            cfg: load_config(),
            state: load_state(),
            last_refresh: Instant::now() - Duration::from_secs(10),
            thumb_tex: None,
            loaded_thumb_name: None,
            saved_until: None,
            copied_until: None,
        }
    }

    fn persist(&mut self) {
        if save_config(&self.cfg).is_ok() {
            self.saved_until = Some(Instant::now() + Duration::from_secs(2));
        }
    }

    fn refresh_thumb(&mut self, ctx: &egui::Context) {
        if self.loaded_thumb_name == self.state.last_photo_name {
            return;
        }
        self.loaded_thumb_name = self.state.last_photo_name.clone();
        self.thumb_tex = None;

        if let Ok(bytes) = std::fs::read(last_thumb_path()) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.thumb_tex = Some(ctx.load_texture(
                    "last_photo",
                    color,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }
}

fn apply_modern_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CANVAS;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(36, 40, 50);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 52, 65);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_BLUE);
    visuals.widgets.active.bg_fill = ACCENT_BLUE;
    visuals.selection.bg_fill = ACCENT_BLUE;
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    ctx.set_style(style);
}

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(14.0))
}

fn segment_button(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let fill = if selected {
        ACCENT_BLUE
    } else {
        Color32::from_rgb(34, 38, 48)
    };
    let text_col = if selected { Color32::WHITE } else { TEXT_MUTED };
    let btn = egui::Button::new(RichText::new(label).size(12.5).color(text_col))
        .fill(fill)
        .stroke(Stroke::new(
            1.0_f32,
            if selected { ACCENT_BLUE } else { BORDER_SUBTLE },
        ))
        .rounding(Rounding::same(6.0))
        .min_size(Vec2::new(0.0, 28.0));
    ui.add(btn).clicked()
}

fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> bool {
    let desired = Vec2::new(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let painter = ui.painter();
    let radius = rect.height() * 0.5;
    let bg = if *on {
        ACCENT_BLUE
    } else {
        Color32::from_rgb(55, 61, 74)
    };
    painter.rect_filled(rect, Rounding::same(radius), bg);
    let knob_x = if *on {
        rect.right() - radius
    } else {
        rect.left() + radius
    };
    painter.circle_filled(
        egui::pos2(knob_x, rect.center().y),
        radius - 3.0,
        Color32::WHITE,
    );
    resp.changed()
}

impl eframe::App for SnapPasteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last_refresh.elapsed() >= Duration::from_secs(1) {
            self.state = load_state();
            self.last_refresh = Instant::now();
            self.refresh_thumb(ctx);
        }
        ctx.request_repaint_after(Duration::from_secs(1));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_CANVAS).inner_margin(Margin::same(18.0)))
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("SnapPaste").size(20.0).strong().color(TEXT_PRIMARY));
                        ui.label(
                            RichText::new("Phone photos → PC clipboard, automatically")
                                .size(12.0)
                                .color(TEXT_MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (btn_txt, btn_fill) = if self.cfg.paused {
                            ("▶  Resume", ACCENT_BLUE)
                        } else {
                            ("⏸  Pause", Color32::from_rgb(38, 43, 54))
                        };
                        let btn = egui::Button::new(
                            RichText::new(btn_txt).size(12.5).strong().color(Color32::WHITE),
                        )
                        .fill(btn_fill)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(88.0, 32.0));
                        if ui.add(btn).clicked() {
                            self.cfg.paused = !self.cfg.paused;
                            self.persist();
                        }
                    });
                });

                ui.add_space(10.0);

                // Status pill
                let (dot_col, bg_tint) = if self.cfg.paused {
                    (ACCENT_AMBER, Color32::from_rgba_unmultiplied(245, 158, 11, 22))
                } else if self.state.status.starts_with("Active") {
                    (ACCENT_GREEN, Color32::from_rgba_unmultiplied(52, 211, 153, 22))
                } else {
                    (TEXT_MUTED, Color32::from_rgba_unmultiplied(142, 150, 166, 22))
                };
                egui::Frame::none()
                    .fill(bg_tint)
                    .stroke(Stroke::new(1.0_f32, dot_col.gamma_multiply(0.35)))
                    .rounding(Rounding::same(20.0))
                    .inner_margin(Margin::symmetric(10.0, 5.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("●").size(10.0).color(dot_col));
                            ui.label(RichText::new(&self.state.status).size(12.0).color(dot_col));
                        });
                    });

                ui.add_space(14.0);

                // Last Synced Photo Card
                card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("LAST SYNCED PHOTO")
                            .size(10.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(6.0);
                    if let Some(name) = &self.state.last_photo_name {
                        ui.horizontal(|ui| {
                            if let Some(tex) = &self.thumb_tex {
                                let max_h = 72.0;
                                let sz = tex.size_vec2();
                                let scale = (max_h / sz.y).min(96.0 / sz.x).min(1.0);
                                ui.image((tex.id(), sz * scale));
                                ui.add_space(6.0);
                            }
                            ui.vertical(|ui| {
                                ui.label(RichText::new(name).size(13.5).strong());
                                if let (Some(dims), Some(t)) =
                                    (&self.state.last_photo_dims, &self.state.last_photo_time)
                                {
                                    ui.label(
                                        RichText::new(format!("{dims}  ·  {t}"))
                                            .size(12.0)
                                            .color(TEXT_MUTED),
                                    );
                                }
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if self.state.clipboard_active {
                                        ui.label(
                                            RichText::new("✓ Ready on clipboard")
                                                .size(12.0)
                                                .color(ACCENT_GREEN),
                                        );
                                    }
                                    if let Some(p) = self.state.last_photo_path.clone() {
                                        let copied = self
                                            .copied_until
                                            .map(|u| Instant::now() < u)
                                            .unwrap_or(false);
                                        let lbl = if copied { "Copied ✓" } else { "Copy Again" };
                                        let btn = egui::Button::new(RichText::new(lbl).size(11.5))
                                            .rounding(Rounding::same(6.0))
                                            .min_size(Vec2::new(78.0, 24.0));
                                        if ui.add(btn).clicked() {
                                            if let Ok(bytes) = std::fs::read(&p) {
                                                if let Some(img) =
                                                    decode_and_prepare_image(&bytes, self.cfg.resize_mode)
                                                {
                                                    if copy_image_to_clipboard(&img).is_ok() {
                                                        self.copied_until =
                                                            Some(Instant::now() + Duration::from_secs(2));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                });
                            });
                        });
                    } else {
                        ui.label(
                            RichText::new("Waiting for your next photo...")
                                .size(13.0)
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(
                                "Snap a photo or screenshot on your phone and it will appear here ready to Ctrl+V.",
                            )
                            .size(12.0)
                            .color(TEXT_MUTED),
                        );
                    }
                });

                ui.add_space(12.0);

                // Settings Card
                card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("SETTINGS")
                            .size(10.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(8.0);

                    // Watched Folder
                    ui.label(RichText::new("Camera Folder").size(12.5).color(TEXT_PRIMARY));
                    ui.horizontal(|ui| {
                        let edit = egui::TextEdit::singleline(&mut self.cfg.watch_folder)
                            .desired_width(ui.available_width() - 82.0)
                            .margin(Margin::symmetric(8.0, 6.0));
                        if ui.add(edit).lost_focus() {
                            self.persist();
                        }
                        let browse = egui::Button::new(RichText::new("Browse").size(12.0))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(72.0, 28.0));
                        if ui.add(browse).clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.cfg.watch_folder = dir.to_string_lossy().to_string();
                                self.persist();
                            }
                        }
                    });

                    ui.add_space(10.0);

                    // Active When (Any App vs Specific App)
                    ui.label(RichText::new("Active When").size(12.5).color(TEXT_PRIMARY));
                    ui.horizontal(|ui| {
                        if segment_button(ui, "Any App", !self.cfg.only_when_app_open) {
                            self.cfg.only_when_app_open = false;
                            self.persist();
                        }
                        if segment_button(ui, "Specific Apps", self.cfg.only_when_app_open) {
                            self.cfg.only_when_app_open = true;
                            self.persist();
                        }
                        if self.cfg.only_when_app_open {
                            let edit = egui::TextEdit::singleline(&mut self.cfg.target_process)
                                .hint_text("e.g. Antigravity.exe, Code.exe")
                                .desired_width(ui.available_width())
                                .margin(Margin::symmetric(8.0, 5.0));
                            if ui.add(edit).lost_focus() {
                                self.persist();
                            }
                        }
                    });

                    ui.add_space(10.0);

                    // Image Size (segmented buttons)
                    ui.label(RichText::new("Image Size (OCR & Speed)").size(12.5).color(TEXT_PRIMARY));
                    ui.horizontal(|ui| {
                        for (mode, lbl) in [
                            (ResizeMode::Max2048, "2048px (Best OCR)"),
                            (ResizeMode::Max1920, "1920px"),
                            (ResizeMode::Original, "Original"),
                        ] {
                            if segment_button(ui, lbl, self.cfg.resize_mode == mode) {
                                self.cfg.resize_mode = mode;
                                self.persist();
                            }
                        }
                    });

                    ui.add_space(10.0);

                    // Auto-clear (segmented buttons)
                    ui.label(RichText::new("Auto-Clear Clipboard").size(12.5).color(TEXT_PRIMARY));
                    ui.horizontal(|ui| {
                        for &(secs, lbl) in &[
                            (30u64, "30s"),
                            (60u64, "60s"),
                            (120u64, "2 min"),
                            (0u64, "Off"),
                        ] {
                            if segment_button(ui, lbl, self.cfg.auto_clear_secs == secs) {
                                self.cfg.auto_clear_secs = secs;
                                self.persist();
                            }
                        }
                    });

                    ui.add_space(10.0);

                    // Start with Windows toggle row
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Start with Windows")
                                .size(12.5)
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if toggle_switch(ui, &mut self.cfg.start_with_windows) {
                                let _ = set_start_with_windows(self.cfg.start_with_windows);
                                self.persist();
                            }
                        });
                    });

                    ui.add_space(6.0);

                    // Clear after first paste toggle row
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Clear clipboard after first paste")
                                .size(12.5)
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if toggle_switch(ui, &mut self.cfg.clear_after_paste) {
                                self.persist();
                            }
                        });
                    });

                    ui.add_space(6.0);

                    // Mute Windows duplicate "New photo" popup toggle row
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Mute Windows 'New photo' popup")
                                .size(12.5)
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if toggle_switch(ui, &mut self.cfg.mute_windows_photo_toast) {
                                set_mute_windows_photo_toast(self.cfg.mute_windows_photo_toast);
                                self.persist();
                            }
                        });
                    });
                });

                ui.add_space(10.0);

                // Footer
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Close window anytime — SnapPaste stays in your tray at ~0% CPU.")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                    if let Some(until) = self.saved_until {
                        if Instant::now() < until {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new("Saved ✓").size(11.0).color(ACCENT_GREEN));
                            });
                        }
                    }
                });
            });
    }
}

fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon_64.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

pub fn run_ui() {
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([460.0, 625.0])
        .with_resizable(false)
        .with_title("SnapPaste");
    if let Some(icon) = load_window_icon() {
        vp = vp.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "SnapPaste",
        options,
        Box::new(|cc| Ok(Box::new(SnapPasteApp::new(cc)))),
    );
}
