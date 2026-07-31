//! Futuristic dark-glass theme for AURORA.

use eframe::egui::{self, Color32, Stroke, Vec2};

pub const ACCENT: Color32 = Color32::from_rgb(0, 229, 255); // cyan
pub const ACCENT_2: Color32 = Color32::from_rgb(168, 85, 247); // purple
pub const ACCENT_3: Color32 = Color32::from_rgb(0, 255, 170); // green
pub const BG_DEEP: Color32 = Color32::from_rgb(8, 10, 20);
pub const BG_PANEL: Color32 = Color32::from_rgb(16, 20, 36);
pub const GLASS: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 10);
pub const TEXT_DIM: Color32 = Color32::from_rgb(120, 140, 170);

pub fn install(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BG_PANEL;
    style.visuals.window_fill = BG_PANEL;
    style.visuals.extreme_bg_color = BG_DEEP;
    style.visuals.override_text_color = Some(Color32::from_rgb(210, 220, 235));
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 8);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 16);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, ACCENT);
    style.visuals.widgets.active.bg_fill =
        Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 30);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.5, ACCENT);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(168, 85, 247, 80);
    style.visuals.selection.stroke = Stroke::new(1.0, ACCENT_2);
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Draw a rounded glass panel.
pub fn glass_panel(
    ui: &mut egui::Ui,
    _id: egui::Id,
    title: &str,
    accent: Color32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(GLASS)
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        ))
        .corner_radius(12)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                // accent bar
                let (r, pos) = ui.allocate_exact_size(Vec2::new(3.0, 16.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 2.0, accent);
                let _ = pos;
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(title)
                        .strong()
                        .size(15.0)
                        .color(Color32::from_rgb(235, 240, 250)),
                );
                ui.add_space(4.0);
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            add_contents(ui);
        });
}

/// Converts a level in dB to 0..1 for meters.
pub fn db_to_frac(db: f32) -> f32 {
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}
