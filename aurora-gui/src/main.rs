//! AURORA AUDIO ENGINE X — futuristic glass interface.

mod theme;

use aurora_core::engine::{AudioEngine, DspSettings, EngineConfig};
use aurora_core::profile::{self, Profile};
use aurora_core::wasapi::AudioDevice;
use eframe::egui;
use eframe::egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2};
use std::sync::atomic::Ordering;
use std::sync::Arc;
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([980.0, 640.0])
            .with_title("AURORA AUDIO ENGINE X"),
        ..Default::default()
    };
    eframe::run_native(
        "AURORA AUDIO ENGINE X",
        options,
        Box::new(|cc| Ok(Box::new(AuroraApp::new(cc)))),
    )
}

struct AuroraApp {
    engine: Arc<AudioEngine>,
    devices: Vec<AudioDevice>,
    config: EngineConfig,
    settings: DspSettings,
    selected_profile: Profile,
    profile_applied: bool,
    calibration: Option<aurora_core::calibrate::HardwareReport>,
    status_message: String,
    show_about: bool,
}

impl AuroraApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let engine = Arc::new(AudioEngine::new());
        let devices = aurora_core::list_render_devices().unwrap_or_default();
        let calibration = Some(aurora_core::calibrate::detect());
        let config = EngineConfig {
            sample_rate: 48000,
            buffer_frames: calibration
                .as_ref()
                .map(|c| c.recommended_buffer)
                .unwrap_or(128),
            ..Default::default()
        };
        {
            let cfg_arc = engine.config();
            let mut e = cfg_arc.lock().unwrap();
            *e = config.clone();
        }
        Self {
            engine,
            devices,
            config,
            settings: DspSettings::default(),
            selected_profile: Profile::Default,
            profile_applied: false,
            calibration,
            status_message: "Ready. Select devices and press START ENGINE.".into(),
            show_about: false,
        }
    }

    fn apply_profile(&mut self, p: Profile) {
        p.apply(&mut self.settings);
        self.selected_profile = p;
        self.profile_applied = true;
        self.status_message = format!("Profile applied: {}", p.name());
        let mut ec = self.config.clone();
        let rec = profile::recommend_engine(p, 48000);
        ec.buffer_frames = rec.buffer_frames;
        ec.exclusive = rec.exclusive;
        self.config = ec;
        {
            let cfg_arc = self.engine.config();
            let mut e = cfg_arc.lock().unwrap();
            *e = self.config.clone();
        }
        {
            let s_arc = self.engine.settings();
            let mut s = s_arc.lock().unwrap();
            *s = self.settings.clone();
        }
    }

    fn sync_config_to_engine(&mut self) {
        {
            let cfg_arc = self.engine.config();
            let mut e = cfg_arc.lock().unwrap();
            *e = self.config.clone();
        }
        {
            let s_arc = self.engine.settings();
            let mut s = s_arc.lock().unwrap();
            *s = self.settings.clone();
        }
    }

    fn start_stop(&mut self) {
        if self.engine.is_running() {
            self.engine.stop();
            self.status_message = "Engine stopped.".into();
        } else {
            self.sync_config_to_engine();
            match self.engine.start() {
                Ok(()) => {
                    self.status_message = format!(
                        "Engine running — {} @ {}Hz, buffer {} ({:.2}ms)",
                        if self.config.exclusive {
                            "EXCLUSIVE"
                        } else {
                            "SHARED"
                        },
                        self.config.sample_rate,
                        self.config.buffer_frames,
                        self.config.buffer_frames as f32 * 1000.0 / self.config.sample_rate as f32
                    );
                }
                Err(e) => self.status_message = format!("Failed to start: {}", e),
            }
        }
    }
}

impl eframe::App for AuroraApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let running = self.engine.is_running();

        egui::Panel::top("topbar")
            .frame(egui::Frame::new().fill(theme::BG_DEEP).inner_margin(10.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("◤ AURORA")
                            .size(22.0)
                            .strong()
                            .color(theme::ACCENT),
                    );
                    ui.label(
                        egui::RichText::new("AUDIO ENGINE")
                            .size(22.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("X")
                            .size(18.0)
                            .strong()
                            .color(theme::ACCENT_2),
                    );
                    ui.add_space(20.0);

                    // Status LED
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(12.0, 12.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        rect.center(),
                        5.0,
                        if running {
                            theme::ACCENT_3
                        } else {
                            Color32::from_rgb(60, 70, 90)
                        },
                    );
                    ui.label(if running {
                        egui::RichText::new(" LIVE ")
                            .color(theme::ACCENT_3)
                            .strong()
                    } else {
                        egui::RichText::new(" STANDBY ").color(theme::TEXT_DIM)
                    });
                    ui.add_space(12.0);

                    let bpm = self.engine.snapshot.bpm.load(Ordering::Relaxed);
                    if bpm > 0.0 {
                        ui.label(
                            egui::RichText::new(format!("BPM {:.1}", bpm)).color(theme::ACCENT_2),
                        );
                        ui.add_space(12.0);
                    }
                    let lat = self.engine.latency_us.load(Ordering::Relaxed) as f32 / 1000.0;
                    ui.label(egui::RichText::new(format!("LATENCY {:.2}ms", lat)).color(
                        if lat < 4.0 {
                            theme::ACCENT_3
                        } else {
                            theme::ACCENT
                        },
                    ));
                    ui.add_space(12.0);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(
                                egui::RichText::new(if running {
                                    "■ STOP ENGINE"
                                } else {
                                    "▶ START ENGINE"
                                })
                                .strong()
                                .color(Color32::BLACK),
                            )
                            .clicked()
                        {
                            self.start_stop();
                        }
                    });
                });
            });

        egui::Panel::bottom("statusbar")
            .frame(egui::Frame::new().fill(theme::BG_DEEP).inner_margin(6.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("●").color(if running {
                        theme::ACCENT_3
                    } else {
                        theme::TEXT_DIM
                    }));
                    ui.label(self.status_message.clone());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.link("About").clicked() {
                            self.show_about = !self.show_about;
                        }
                    });
                });
            });

        if self.show_about {
            egui::Window::new("About AURORA")
                .resizable(false)
                .collapsible(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    ui.label(
                        egui::RichText::new("AURORA AUDIO ENGINE X")
                            .size(18.0)
                            .strong()
                            .color(theme::ACCENT),
                    );
                    ui.label(
                        "Ultra-low-latency virtual audio routing, mixing and performance platform.",
                    );
                    ui.label("Core: Rust + WASAPI (loopback capture, shared/exclusive render)");
                    ui.label(
                        "DSP: 64-bit float EQ, compressor, limiter, gate, FX, FFT spectrum, BPM",
                    );
                    ui.label("AI: ONNX-ready layer with built-in DSP fallback");
                    ui.add_space(8.0);
                    if ui.button("Close").clicked() {
                        self.show_about = false;
                    }
                });
        }

        egui::Panel::left("routing").resizable(true).default_size(330.0).frame(
            egui::Frame::new().fill(theme::BG_PANEL).inner_margin(12.0),
        ).show(ui, |ui| {
            theme::glass_panel(ui, egui::Id::new("input_panel"), "INPUT SOURCES", theme::ACCENT, |ui| {
                let mut changed = false;
                changed |= device_combo(ui, &self.devices, "Track A (Music / Browser / Game)", &mut self.config.music_device);
                changed |= device_combo(ui, &self.devices, "Track B (DJ Deck B — optional)", &mut self.config.music_device_b);
                changed |= device_combo(ui, &self.devices, "Microphone (Voice / Ducking)", &mut self.config.mic_device);
                if changed {
                    self.sync_config_to_engine();
                }
            });
            ui.add_space(8.0);
            theme::glass_panel(ui, egui::Id::new("output_panel"), "OUTPUTS", theme::ACCENT_2, |ui| {
                let mut changed = false;
                changed |= device_combo(ui, &self.devices, "Monitor (Headphones)", &mut self.config.monitor_device);
                changed |= device_combo(ui, &self.devices, "Virtual Mic Target", &mut self.config.vmic_device);
                if changed {
                    self.sync_config_to_engine();
                }
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Aurora Virtual Mic routes the processed stream to the chosen device. Set that device's input as your mic in Discord / Rust / OBS.").size(11.0).color(theme::TEXT_DIM));
            });
            ui.add_space(8.0);
            theme::glass_panel(ui, egui::Id::new("engine_panel"), "ENGINE / LATENCY", theme::ACCENT_3, |ui| {
                let mut changed = false;
                changed |= ui.checkbox(&mut self.config.exclusive, "Exclusive mode (lowest latency)").changed();
                ui.horizontal(|ui| {
                    ui.label("Sample rate");
                    for sr in [44100u32, 48000, 88200, 96000] {
                        if ui.selectable_label(self.config.sample_rate == sr, sr.to_string()).clicked() {
                            self.config.sample_rate = sr;
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(format!("Buffer: {}", self.config.buffer_frames));
                    ui.add(
                        egui::Slider::new(&mut self.config.buffer_frames, 64..=1024)
                            .integer().step_by(32.0),
                    );
                });
                let ms = self.config.buffer_frames as f32 * 1000.0 / self.config.sample_rate as f32;
                ui.label(egui::RichText::new(format!("≈ {:.2} ms round-trip", ms * 2.0)).color(if ms <= 3.0 { theme::ACCENT_3 } else { theme::ACCENT }));
                if let Some(cal) = &self.calibration {
                    ui.label(egui::RichText::new(format!(
                        "Calibrated: {} cores · {} GB RAM · {}",
                        cal.cpu_cores, cal.ram_gb as u32, cal.os
                    )).size(11.0).color(theme::TEXT_DIM));
                    ui.label(egui::RichText::new(format!(
                        "Recommended buffer: {} (~{:.1} ms)",
                        cal.recommended_buffer, cal.recommended_latency_ms
                    )).size(11.0).color(theme::TEXT_DIM));
                }
                if changed {
                    self.sync_config_to_engine();
                }
            });
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG_DEEP).inner_margin(12.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("PROFILE")
                            .size(12.0)
                            .color(theme::TEXT_DIM),
                    );
                    for p in profile::ALL_PROFILES {
                        if ui
                            .selectable_label(self.selected_profile == p, p.name())
                            .clicked()
                        {
                            self.apply_profile(p);
                        }
                    }
                    if self.profile_applied {
                        if let Some(p) = profile::ALL_PROFILES
                            .iter()
                            .find(|p| **p == self.selected_profile)
                        {
                            ui.label(
                                egui::RichText::new(p.description())
                                    .size(11.0)
                                    .color(theme::TEXT_DIM),
                            );
                        }
                    }
                });
                ui.add_space(8.0);

                // Meters + spectrum row
                ui.columns(3, |cols| {
                    cols[0].set_min_width(180.0);
                    self.meter_panel(
                        &mut cols[0],
                        "MIC",
                        self.engine.snapshot.mic_level_db.load(Ordering::Relaxed),
                        theme::ACCENT_2,
                    );
                    self.meter_panel(
                        &mut cols[1],
                        "MUSIC",
                        self.engine.snapshot.music_level_db.load(Ordering::Relaxed),
                        theme::ACCENT,
                    );
                    self.meter_panel(
                        &mut cols[2],
                        "VIRTUAL MIC OUT",
                        self.engine.snapshot.vmic_level_db.load(Ordering::Relaxed),
                        theme::ACCENT_3,
                    );
                });
                ui.add_space(10.0);
                self.spectrum_panel(ui);
                ui.add_space(10.0);
                self.waveform_panel(ui);
            });

        egui::Panel::right("dsp")
            .resizable(true)
            .default_size(360.0)
            .frame(egui::Frame::new().fill(theme::BG_PANEL).inner_margin(12.0))
            .show(ui, |ui| {
                theme::glass_panel(
                    ui,
                    egui::Id::new("dsp_panel"),
                    "DSP MIXER",
                    theme::ACCENT_2,
                    |ui| {
                        ui.label(
                            egui::RichText::new("Track A EQ")
                                .size(12.0)
                                .color(theme::TEXT_DIM),
                        );
                        eq_row(ui, &mut self.settings.track_a_eq);
                        gain_slider(ui, "Track A gain", &mut self.settings.track_a_gain_db);
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Track B EQ")
                                .size(12.0)
                                .color(theme::TEXT_DIM),
                        );
                        eq_row(ui, &mut self.settings.track_b_eq);
                        gain_slider(ui, "Track B gain", &mut self.settings.track_b_gain_db);
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Master EQ")
                                .size(12.0)
                                .color(theme::TEXT_DIM),
                        );
                        eq_row(ui, &mut self.settings.master_eq);
                        gain_slider(ui, "Master gain", &mut self.settings.master_gain_db);
                    },
                );
                ui.add_space(8.0);
                theme::glass_panel(
                    ui,
                    egui::Id::new("dj_panel"),
                    "DJ MODE",
                    theme::ACCENT,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.label("A");
                            ui.add(
                                egui::Slider::new(&mut self.settings.crossfade, 0.0..=1.0)
                                    .text("CROSSFADE"),
                            );
                            ui.label("B");
                        });
                        gain_slider(ui, "Mic gain", &mut self.settings.mic_gain_db);
                    },
                );
                ui.add_space(8.0);
                theme::glass_panel(
                    ui,
                    egui::Id::new("fx_panel"),
                    "FX & DYNAMICS",
                    theme::ACCENT_3,
                    |ui| {
                        ui.checkbox(&mut self.settings.delay_enabled, "Delay");
                        if self.settings.delay_enabled {
                            ui.add(
                                egui::Slider::new(&mut self.settings.delay_ms, 10.0..=1500.0)
                                    .text("ms"),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.settings.delay_feedback, 0.0..=0.95)
                                    .text("feedback"),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.settings.delay_mix, 0.0..=1.0)
                                    .text("mix"),
                            );
                        }
                        ui.checkbox(&mut self.settings.reverb_enabled, "Reverb");
                        if self.settings.reverb_enabled {
                            ui.add(
                                egui::Slider::new(&mut self.settings.reverb_mix, 0.0..=1.0)
                                    .text("mix"),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.settings.reverb_size, 0.0..=1.0)
                                    .text("size"),
                            );
                        }
                        ui.separator();
                        ui.checkbox(&mut self.settings.compressor_enabled, "Compressor");
                        if self.settings.compressor_enabled {
                            ui.add(
                                egui::Slider::new(
                                    &mut self.settings.compressor_threshold_db,
                                    -60.0..=0.0,
                                )
                                .text("threshold dB"),
                            );
                        }
                        ui.checkbox(&mut self.settings.limiter_enabled, "Limiter");
                        if self.settings.limiter_enabled {
                            ui.add(
                                egui::Slider::new(
                                    &mut self.settings.limiter_ceiling_db,
                                    -12.0..=0.0,
                                )
                                .text("ceiling dB"),
                            );
                        }
                        ui.checkbox(&mut self.settings.gate_enabled, "Noise gate");
                        if self.settings.gate_enabled {
                            ui.add(
                                egui::Slider::new(
                                    &mut self.settings.gate_threshold_db,
                                    -80.0..=0.0,
                                )
                                .text("threshold dB"),
                            );
                        }
                        ui.checkbox(
                            &mut self.settings.ducking_enabled,
                            "Auto-ducking (AI voice detection)",
                        );
                        if self.settings.ducking_enabled {
                            ui.add(
                                egui::Slider::new(&mut self.settings.ducking_db, -30.0..=0.0)
                                    .text("duck dB"),
                            );
                        }
                        ui.checkbox(&mut self.settings.auto_gain_enabled, "Auto gain");
                    },
                );
                ui.add_space(8.0);
                if self.settings_modified() {
                    let s = self.settings.clone();
                    *self.engine.settings().lock().unwrap() = s;
                }
            });

        self.settings_modified_reset();
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

impl AuroraApp {
    fn settings_modified(&mut self) -> bool {
        let s_arc = self.engine.settings();
        let s = s_arc.lock().unwrap();
        let d = &self.settings;
        s.track_a_eq != d.track_a_eq
            || s.track_a_gain_db != d.track_a_gain_db
            || s.track_b_eq != d.track_b_eq
            || s.track_b_gain_db != d.track_b_gain_db
            || s.master_eq != d.master_eq
            || s.master_gain_db != d.master_gain_db
            || s.crossfade != d.crossfade
            || s.mic_gain_db != d.mic_gain_db
            || s.delay_enabled != d.delay_enabled
            || s.delay_ms != d.delay_ms
            || s.delay_feedback != d.delay_feedback
            || s.delay_mix != d.delay_mix
            || s.reverb_enabled != d.reverb_enabled
            || s.reverb_mix != d.reverb_mix
            || s.reverb_size != d.reverb_size
            || s.compressor_enabled != d.compressor_enabled
            || s.compressor_threshold_db != d.compressor_threshold_db
            || s.limiter_enabled != d.limiter_enabled
            || s.limiter_ceiling_db != d.limiter_ceiling_db
            || s.gate_enabled != d.gate_enabled
            || s.gate_threshold_db != d.gate_threshold_db
            || s.ducking_enabled != d.ducking_enabled
            || s.ducking_db != d.ducking_db
            || s.auto_gain_enabled != d.auto_gain_enabled
    }

    fn settings_modified_reset(&mut self) {
        let s_arc = self.engine.settings();
        let s = s_arc.lock().unwrap();
        let d = &mut self.settings;
        d.track_a_eq = s.track_a_eq;
        d.track_a_gain_db = s.track_a_gain_db;
        d.track_b_eq = s.track_b_eq;
        d.track_b_gain_db = s.track_b_gain_db;
        d.master_eq = s.master_eq;
        d.master_gain_db = s.master_gain_db;
        d.crossfade = s.crossfade;
        d.mic_gain_db = s.mic_gain_db;
        d.delay_enabled = s.delay_enabled;
        d.delay_ms = s.delay_ms;
        d.delay_feedback = s.delay_feedback;
        d.delay_mix = s.delay_mix;
        d.reverb_enabled = s.reverb_enabled;
        d.reverb_mix = s.reverb_mix;
        d.reverb_size = s.reverb_size;
        d.compressor_enabled = s.compressor_enabled;
        d.compressor_threshold_db = s.compressor_threshold_db;
        d.limiter_enabled = s.limiter_enabled;
        d.limiter_ceiling_db = s.limiter_ceiling_db;
        d.gate_enabled = s.gate_enabled;
        d.gate_threshold_db = s.gate_threshold_db;
        d.ducking_enabled = s.ducking_enabled;
        d.ducking_db = s.ducking_db;
        d.auto_gain_enabled = s.auto_gain_enabled;
    }

    fn meter_panel(&mut self, ui: &mut egui::Ui, label: &str, db: f32, color: Color32) {
        theme::glass_panel(ui, egui::Id::new(("meter", label)), label, color, |ui| {
            let frac = theme::db_to_frac(db);
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 8));
            let fill = Rect::from_min_max(
                rect.min,
                Pos2::new(rect.min.x + rect.width() * frac, rect.max.y),
            );
            ui.painter()
                .rect_filled(fill, 4.0, color.gamma_multiply(0.9));
            ui.painter().text(
                Pos2::new(rect.min.x + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                format!("{:.1} dB", db),
                FontId::monospace(12.0),
                Color32::WHITE,
            );
        });
    }

    fn spectrum_panel(&mut self, ui: &mut egui::Ui) {
        theme::glass_panel(
            ui,
            egui::Id::new("spectrum"),
            "SPECTRUM ANALYZER",
            theme::ACCENT,
            |ui| {
                let bands = self.engine.snapshot.spectrum.lock().unwrap().clone();
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 120.0),
                    egui::Sense::hover(),
                );
                let bg = ui.painter().clone();
                bg.rect_filled(rect, 6.0, Color32::from_rgba_unmultiplied(255, 255, 255, 6));
                if bands.is_empty() {
                    bg.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "Waiting for audio...",
                        FontId::proportional(12.0),
                        theme::TEXT_DIM,
                    );
                    return;
                }
                let n = bands.len();
                let bw = rect.width() / n as f32;
                for (i, &v) in bands.iter().enumerate() {
                    let h = (v * rect.height() * 0.95).max(1.0);
                    let x0 = rect.min.x + i as f32 * bw;
                    let bar = Rect::from_min_max(
                        Pos2::new(x0 + 1.0, rect.max.y - h),
                        Pos2::new(x0 + bw - 1.0, rect.max.y),
                    );
                    let t = i as f32 / n as f32;
                    let color = Color32::from_rgb(
                        (20.0 + 180.0 * (1.0 - t)) as u8,
                        (100.0 + 120.0 * t) as u8,
                        (220.0 - 60.0 * t) as u8,
                    );
                    bg.rect_filled(bar, CornerRadius::same(2), color.gamma_multiply(0.85));
                }
                bg.text(
                    Pos2::new(rect.min.x + 10.0, rect.max.y - 4.0),
                    Align2::LEFT_BOTTOM,
                    "20 Hz",
                    FontId::monospace(9.0),
                    theme::TEXT_DIM,
                );
                bg.text(
                    Pos2::new(rect.max.x - 10.0, rect.max.y - 4.0),
                    Align2::RIGHT_BOTTOM,
                    "20 kHz",
                    FontId::monospace(9.0),
                    theme::TEXT_DIM,
                );
            },
        );
    }

    fn waveform_panel(&mut self, ui: &mut egui::Ui) {
        theme::glass_panel(
            ui,
            egui::Id::new("waveform"),
            "MASTER WAVEFORM",
            theme::ACCENT_3,
            |ui| {
                let wf = self.engine.snapshot.waveform.lock().unwrap().clone();
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 70.0),
                    egui::Sense::hover(),
                );
                let painter = ui.painter().clone();
                painter.rect_filled(rect, 6.0, Color32::from_rgba_unmultiplied(255, 255, 255, 6));
                if wf.is_empty() {
                    return;
                }
                let mid = rect.center().y;
                let pts: Vec<Pos2> = wf
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        Pos2::new(
                            rect.min.x + i as f32 / wf.len() as f32 * rect.width(),
                            mid - v.clamp(-1.0, 1.0) * rect.height() * 0.45,
                        )
                    })
                    .collect();
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new(1.5, theme::ACCENT_3.gamma_multiply(0.8)),
                ));
            },
        );
    }
}

fn device_combo(
    ui: &mut egui::Ui,
    devices: &[AudioDevice],
    label: &str,
    field: &mut String,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
    });
    let mut options: Vec<(&str, String)> = vec![("", "System Default".into())];
    for d in devices {
        options.push((d.id.as_str(), d.name.clone()));
    }
    let mut sel = field.clone();
    egui::ComboBox::from_id_salt(format!("dev_{}", label))
        .width(280.0)
        .selected_text(if sel.is_empty() {
            "System Default".to_string()
        } else {
            sel.clone()
        })
        .show_ui(ui, |ui| {
            for (id, name) in &options {
                ui.selectable_value(&mut sel, id.to_string(), name.clone());
            }
        });
    if sel != *field {
        *field = sel;
        true
    } else {
        false
    }
}

fn eq_row(ui: &mut egui::Ui, eq: &mut [f64; 3]) {
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(&mut eq[0], -12.0..=12.0).text("Low"));
        ui.add(egui::Slider::new(&mut eq[1], -12.0..=12.0).text("Mid"));
        ui.add(egui::Slider::new(&mut eq[2], -12.0..=12.0).text("High"));
    });
}

fn gain_slider(ui: &mut egui::Ui, label: &str, v: &mut f64) {
    ui.add(egui::Slider::new(v, -24.0..=24.0).text(label));
}
