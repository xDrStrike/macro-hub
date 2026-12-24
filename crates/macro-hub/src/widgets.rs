//! Kleine wiederverwendete Bausteine der Oberfläche.
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use macro_hub_core::config::Mode;
use macro_hub_core::i18n::{t, tf};

pub(crate) fn label_caps(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).monospace().size(12.0).color(MUTED));
}

pub(crate) fn hairline(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, color);
}

/// Heller Rand beim Überfahren für Elemente, deren Füllfarbe fest ist.
pub(crate) fn hover_ring(ui: &egui::Ui, resp: &egui::Response) {
    if resp.hovered() && ui.is_enabled() && resp.enabled() {
        ui.painter()
            .rect_stroke(resp.rect, 3.0, Stroke::new(2.0, TEXT), egui::StrokeKind::Outside);
    }
}

pub(crate) fn primary_button(ui: &mut egui::Ui, text: &str, accent: Color32) -> egui::Response {
    let resp = ui.add(
        egui::Button::new(RichText::new(text).font(semibold(14.5)).color(on_accent(accent)))
            .fill(accent)
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(0.0, 28.0)),
    );
    hover_ring(ui, &resp);
    resp
}

/// Zeile in der G-Tasten-Liste.
pub(crate) fn key_row(
    ui: &mut egui::Ui,
    key: &str,
    title: &str,
    sub: &str,
    selected: bool,
    accent: Color32,
    height: f32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0.0, RAISED);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, HOVER);
    }
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, LINE_SOFT));
    let kb = egui::Rect::from_center_size(rect.left_center() + Vec2::new(20.0 + 15.0, 0.0), Vec2::splat(34.0));
    let empty = sub.is_empty();
    if selected {
        p.rect_filled(kb, 3.0, accent);
    } else {
        p.rect_stroke(kb, 3.0, Stroke::new(1.0, FIELD_LINE), egui::StrokeKind::Inside);
    }
    let kc = if selected {
        on_accent(accent)
    } else if empty {
        MUTED
    } else {
        TEXT
    };
    p.text(kb.center(), Align2::CENTER_CENTER, key, FontId::monospace(13.0), kc);
    let x = kb.right() + 12.0;
    if empty {
        p.text(
            egui::pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            t("side.unassigned"),
            FontId::proportional(15.5),
            MUTED,
        );
    } else {
        p.text(
            egui::pos2(x, rect.center().y - 10.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(15.5),
            TEXT,
        );
        let subc = if selected { accent } else { MUTED };
        p.text(
            egui::pos2(x, rect.center().y + 11.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::monospace(13.0),
            subc,
        );
    }
    resp.clicked()
}

/// "KEY_F13" -> "F13", "BTN_SIDE" -> "SIDE", "G1" bleibt "G1".
pub(crate) fn short_name(b: &str) -> &str {
    b.strip_prefix("KEY_").or_else(|| b.strip_prefix("BTN_")).unwrap_or(b)
}

pub(crate) fn steps_label(n: usize) -> String {
    if n == 1 {
        t("steps.one").into()
    } else {
        tf("steps.other", &[("n", &n.to_string())])
    }
}

pub(crate) fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Once => t("mode.once"),
        Mode::WhileHeld => t("mode.held"),
        Mode::Toggle => t("mode.toggle"),
    }
}

/// Zeile in der Makro-Bibliothek; rechts stehen die zugewiesenen G-Tasten.
pub(crate) fn library_row(
    ui: &mut egui::Ui,
    title: &str,
    sub: &str,
    keys: &str,
    selected: bool,
    accent: Color32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0.0, RAISED);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, HOVER);
    }
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, LINE_SOFT));
    let right = if keys.is_empty() {
        rect.right() - 20.0
    } else {
        rect.right() - 36.0 - keys.chars().count() as f32 * 8.0
    };
    let clip = egui::Rect::from_min_max(rect.min, egui::pos2(right, rect.max.y));
    let p = ui.painter().with_clip_rect(clip);
    p.text(
        egui::pos2(rect.left() + 20.0, rect.center().y - 10.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.5),
        TEXT,
    );
    p.text(
        egui::pos2(rect.left() + 20.0, rect.center().y + 11.0),
        Align2::LEFT_CENTER,
        sub,
        FontId::monospace(13.0),
        if selected { accent } else { MUTED },
    );
    if !keys.is_empty() {
        ui.painter().text(
            egui::pos2(rect.right() - 20.0, rect.center().y),
            Align2::RIGHT_CENTER,
            keys,
            FontId::monospace(13.0),
            accent,
        );
    }
    resp.clicked()
}

pub(crate) fn small_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).monospace().color(MUTED)).min_size(Vec2::splat(26.0)))
}

pub(crate) fn kv(ui: &mut egui::Ui, key: &str, add: impl FnOnce(&mut egui::Ui)) {
    hairline(ui, LINE_SOFT);
    ui.horizontal(|ui| {
        ui.add_space(0.0);
        ui.allocate_ui_with_layout(
            Vec2::new(150.0, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(150.0, 24.0));
                ui.label(RichText::new(key).color(MUTED));
            },
        );
        add(ui);
    });
}

/// Eckiger Ein/Aus-Schalter.
pub(crate) fn toggle(ui: &mut egui::Ui, on: bool, accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 3.0, accent);
        p.rect_stroke(rect, 3.0, Stroke::new(1.0, accent), egui::StrokeKind::Inside);
    } else {
        p.rect_stroke(rect, 3.0, Stroke::new(1.0, FIELD_LINE), egui::StrokeKind::Inside);
    }
    let x = if on {
        rect.right() - 11.0 - 3.0
    } else {
        rect.left() + 3.0 + 8.0
    };
    let knob = egui::Rect::from_center_size(egui::pos2(x - 0.0, rect.center().y), Vec2::splat(16.0));
    p.rect_filled(knob, 2.0, if on { on_accent(accent) } else { MUTED });
    hover_ring(ui, &resp);
    resp
}
