use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use macro_hub_core::i18n::Language;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::{fs, path::PathBuf};

pub const BG: Color32 = Color32::from_rgb(0x0b, 0x0b, 0x0c);
pub const SURFACE: Color32 = Color32::from_rgb(0x0e, 0x0e, 0x10);
pub const RAISED: Color32 = Color32::from_rgb(0x15, 0x15, 0x17);
/// Unter dem Mauszeiger, deutlich heller als Fläche und Auswahl
pub const HOVER: Color32 = Color32::from_rgb(0x22, 0x22, 0x27);
pub const LINE: Color32 = Color32::from_rgb(0x23, 0x23, 0x27);
pub const LINE_SOFT: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1d);
pub const FIELD_LINE: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x31);
pub const TEXT: Color32 = Color32::from_rgb(0xe4, 0xe4, 0xe7);
pub const MUTED: Color32 = Color32::from_rgb(0x8b, 0x8b, 0x94);
pub const WARN: Color32 = Color32::from_rgb(0xf5, 0xc4, 0x51);

pub const DEFAULT_ACCENT: &str = "#3ccfff";
pub const PRESETS: [(&str, &str); 6] = [
    ("color.cyan", "#3ccfff"),
    ("color.green", "#5bd98a"),
    ("color.violet", "#a78bfa"),
    ("color.orange", "#ff9f43"),
    ("color.red", "#ff5c6c"),
    ("color.white", "#e4e4e7"),
];

#[derive(Serialize, Deserialize, Clone)]
pub struct UiConfig {
    #[serde(default)]
    pub language: Language,
    pub accent: String,
    /// Skalierung der gesamten Oberfläche (1.0 = egui-Standard)
    #[serde(default = "default_scale")]
    pub scale: f32,
    /// Ansicht beim Bearbeiten der Schritte
    #[serde(default)]
    pub editor: EditorKind,
    /// Grafische Ansicht: Drücken und Loslassen als eigene Kacheln
    #[serde(default = "default_true")]
    pub show_press_release: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum EditorKind {
    #[default]
    List,
    Graphic,
}

fn default_true() -> bool {
    true
}

fn default_scale() -> f32 {
    1.2
}

pub const SCALES: [f32; 3] = [1.0, 1.2, 1.4];

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            accent: DEFAULT_ACCENT.into(),
            scale: default_scale(),
            editor: EditorKind::default(),
            show_press_release: true,
            language: Language::default(),
        }
    }
}

fn path() -> PathBuf {
    macro_hub_core::config::config_path().with_file_name("ui.toml")
}

impl UiConfig {
    pub fn load() -> Self {
        fs::read_to_string(path())
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        let p = path();
        fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&p, toml::to_string_pretty(self).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{}: {e}", p.display()))
    }
    pub fn color(&self) -> Color32 {
        parse_hex(&self.accent).unwrap_or_else(|| parse_hex(DEFAULT_ACCENT).unwrap())
    }
}

pub fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Lesbare Schriftfarbe auf einer Akzentfläche.
pub fn on_accent(c: Color32) -> Color32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b());
    if lum > 0.35 {
        Color32::from_rgb(0x04, 0x14, 0x1a)
    } else {
        Color32::WHITE
    }
}

/// Akzent 32 % auf BG gemischt (für feine Umrandungen).
pub fn accent_line(c: Color32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 * 0.32 + b as f32 * 0.68) as u8;
    Color32::from_rgb(m(c.r(), BG.r()), m(c.g(), BG.g()), m(c.b(), BG.b()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono-medium".into()))
}

/// IBM Plex (SIL Open Font License, siehe assets/fonts/OFL.txt) einbetten.
pub fn install_fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let add = |f: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        &mut f,
        "plex-sans",
        include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"),
    );
    add(
        &mut f,
        "plex-sans-semibold",
        include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    );
    add(
        &mut f,
        "plex-mono",
        include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    );
    add(
        &mut f,
        "plex-mono-medium",
        include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf"),
    );
    f.families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "plex-sans".into());
    f.families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "plex-mono".into());
    // Standardschriften bleiben als Fallback (Pfeile, Sonderzeichen)
    let fallback_prop = f.families[&FontFamily::Proportional].clone();
    let fallback_mono = f.families[&FontFamily::Monospace].clone();
    let mut semi = vec!["plex-sans-semibold".to_string()];
    semi.extend(fallback_prop);
    f.families.insert(FontFamily::Name("semibold".into()), semi);
    let mut med = vec!["plex-mono-medium".to_string()];
    med.extend(fallback_mono);
    f.families.insert(FontFamily::Name("mono-medium".into()), med);
    ctx.set_fonts(f);
}

pub fn apply(ctx: &egui::Context, accent: Color32, scale: f32) {
    ctx.set_zoom_factor(scale);
    ctx.global_style_mut(|s| {
        s.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(26.0, FontFamily::Name("semibold".into())),
            ),
            (TextStyle::Body, FontId::proportional(14.5)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Monospace, FontId::monospace(13.5)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size = egui::vec2(40.0, 30.0);
    });
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.extreme_bg_color = BG;
    v.faint_bg_color = SURFACE;
    v.hyperlink_color = accent;
    v.selection.bg_fill = accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, accent);
    let r = CornerRadius::same(3);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = r;
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
        w.fg_stroke = Stroke::new(1.0, TEXT);
    }
    v.widgets.inactive.bg_fill = BG;
    v.widgets.inactive.weak_bg_fill = BG;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, FIELD_LINE);
    v.widgets.hovered.bg_fill = HOVER;
    v.widgets.hovered.weak_bg_fill = HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, MUTED);
    // Beim Drücken in der Akzentfarbe aufleuchten
    v.widgets.active.bg_fill = accent.gamma_multiply(0.35);
    v.widgets.active.weak_bg_fill = accent.gamma_multiply(0.35);
    v.widgets.active.bg_stroke = Stroke::new(1.0, accent);
    v.widgets.open.bg_fill = RAISED;
    v.widgets.open.weak_bg_fill = RAISED;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    ctx.set_visuals(v);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sonst gingen mit den neuen Feldern Akzentfarbe und Größe verloren.
    #[test]
    fn old_ui_file_still_loads() {
        let ui: UiConfig = toml::from_str("accent = \"#ff0000\"\nscale = 1.4\n").unwrap();
        assert_eq!((ui.accent.as_str(), ui.scale), ("#ff0000", 1.4));
        assert_eq!(ui.editor, EditorKind::List);
        assert!(ui.show_press_release);
        assert_eq!(ui.language.code(), "en-US");
    }
}
