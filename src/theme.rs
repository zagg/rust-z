//! Thème et composants visuels de Rust-Z (couleurs, polices, cartes, boutons, icône).
//!
//! L'inspiration vient de CPU-Z (bandeau bleu nuit, onglets soulignés, fiches
//! denses en deux colonnes), avec une finition plus moderne : cartes arrondies,
//! libellés en petites capitales et accent bleu vif.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Label, Layout, Margin, Mesh, Painter, Rect, Response, RichText, Sense,
    Shape, Stroke, StrokeKind, TextStyle, Ui,
};
use std::path::PathBuf;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

/// Fond général de la fenêtre.
pub const BG: Color32 = Color32::from_rgb(0xF2, 0xF4, 0xF8);
/// Fond très clair pour les zones secondaires (puces neutres, pistes de jauges).
pub const BG_SOFT: Color32 = Color32::from_rgb(0xEE, 0xF1, 0xF6);
/// Fond des cartes et des barres d'outils.
pub const SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Fond au survol.
pub const BG_HOVER: Color32 = Color32::from_rgb(0xEC, 0xF1, 0xF9);
/// Bordure fine des cartes et des contrôles.
pub const BORDER: Color32 = Color32::from_rgb(0xD9, 0xE0, 0xEA);
/// Bordure plus marquée (survol, boutons secondaires).
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0xC3, 0xCE, 0xDD);
/// Séparateurs internes aux cartes.
pub const DIVIDER: Color32 = Color32::from_rgb(0xE8, 0xEC, 0xF2);

/// Bleu principal de Rust-Z.
pub const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
/// Bleu foncé (texte sur fond bleu clair).
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x1A, 0x45, 0xB8);
/// Fond bleu très clair (puces, sélections).
pub const ACCENT_TINT: Color32 = Color32::from_rgb(0xE8, 0xF0, 0xFE);
/// Fond bleu clair au clic.
pub const ACCENT_TINT_STRONG: Color32 = Color32::from_rgb(0xD6, 0xE3, 0xFD);

/// Bleu nuit profond du bandeau et des titres.
pub const NAVY: Color32 = Color32::from_rgb(0x10, 0x22, 0x44);
/// Texte principal.
pub const TEXT: Color32 = Color32::from_rgb(0x1B, 0x26, 0x3A);
/// Texte secondaire.
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x5C, 0x6B, 0x82);
/// Texte discret (détails, unités).
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x82, 0x8F, 0xA3);

/// Vert (états actifs, ok).
pub const GOOD: Color32 = Color32::from_rgb(0x14, 0x8A, 0x54);
pub const GOOD_DARK: Color32 = Color32::from_rgb(0x0F, 0x6B, 0x40);
pub const GOOD_TINT: Color32 = Color32::from_rgb(0xE2, 0xF6, 0xEB);
/// Orange (avertissements).
pub const WARN: Color32 = Color32::from_rgb(0xC2, 0x6B, 0x0A);
pub const WARN_DARK: Color32 = Color32::from_rgb(0x92, 0x4C, 0x04);
pub const WARN_TINT: Color32 = Color32::from_rgb(0xFE, 0xF4, 0xE2);
/// Rouge (erreurs, action destructive).
pub const DANGER: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
pub const DANGER_TINT: Color32 = Color32::from_rgb(0xFD, 0xEC, 0xEC);
/// Violet (score multi-thread).
pub const VIOLET: Color32 = Color32::from_rgb(0x6D, 0x28, 0xD9);
/// Ambre (passage à l'échelle).
pub const AMBER: Color32 = Color32::from_rgb(0xB4, 0x53, 0x09);

/// Fond haut du bandeau.
pub const HEADER_TOP: Color32 = Color32::from_rgb(0x0A, 0x18, 0x30);
/// Fond bas du bandeau.
pub const HEADER_BOTTOM: Color32 = Color32::from_rgb(0x10, 0x2A, 0x52);
/// Texte secondaire sur fond sombre.
pub const HEADER_MUTED: Color32 = Color32::from_rgb(0x9F, 0xB8, 0xDD);
/// Texte principal sur fond sombre.
pub const HEADER_TEXT: Color32 = Color32::from_rgb(0xE4, 0xEC, 0xFA);

/// Famille « grasse » (Segoe UI Bold si présent, sinon repli).
pub fn bold_family() -> FontFamily {
    FontFamily::Name(Arc::from("bold"))
}

fn mono_bold_family() -> FontFamily {
    FontFamily::Name(Arc::from("mono_bold"))
}

/// Texte en gras.
pub fn bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .size(size)
        .color(color)
        .family(bold_family())
}

/// Texte courant.
pub fn regular(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).size(size).color(color).family(FontFamily::Proportional)
}

/// Texte à chasse fixe.
pub fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).size(size).color(color).family(FontFamily::Monospace)
}

// ---------------------------------------------------------------------------
// Installation du thème et des polices
// ---------------------------------------------------------------------------

/// Installe les polices système (si disponibles) et le style visuel.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::ThemePreference::Light);
    ctx.all_styles_mut(configure_style);
}

fn windows_fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

fn read_font(name: &str) -> Option<Vec<u8>> {
    let bytes = std::fs::read(windows_fonts_dir().join(name)).ok()?;
    // Contrôle minimal : une police TrueType/OpenType commence par un en-tête connu.
    let tag = bytes.get(0..4)?;
    let valid = matches!(tag, [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"ttcf");
    valid.then_some(bytes)
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let mut proportional_front: Vec<String> = Vec::new();
    if let Some(bytes) = read_font("segoeui.ttf") {
        fonts
            .font_data
            .insert("Segoe UI".to_owned(), Arc::new(FontData::from_owned(bytes)));
        proportional_front.push("Segoe UI".to_owned());
    }
    if let Some(bytes) = read_font("segoeuib.ttf") {
        fonts.font_data.insert(
            "Segoe UI Bold".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
    }
    if let Some(bytes) = read_font("consola.ttf") {
        fonts.font_data.insert(
            "Consolas".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
    }
    if let Some(bytes) = read_font("consolab.ttf") {
        fonts.font_data.insert(
            "Consolas Bold".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
    }

    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        for name in proportional_front.iter().rev() {
            family.insert(0, name.clone());
        }
    }
    if fonts.font_data.contains_key("Consolas") {
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, "Consolas".to_owned());
        }
    }

    // Famille « bold » : Segoe UI Bold en tête, puis la chaîne proportionnelle complète.
    let proportional_chain = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut bold_chain: Vec<String> = Vec::new();
    if fonts.font_data.contains_key("Segoe UI Bold") {
        bold_chain.push("Segoe UI Bold".to_owned());
    }
    bold_chain.extend(proportional_chain);
    fonts.families.insert(bold_family(), bold_chain);

    // Famille « mono_bold » : Consolas Bold, puis le repli monospace.
    let mono_chain = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let mut mono_bold_chain: Vec<String> = Vec::new();
    if fonts.font_data.contains_key("Consolas Bold") {
        mono_bold_chain.push("Consolas Bold".to_owned());
    }
    mono_bold_chain.extend(mono_chain);
    fonts.families.insert(mono_bold_family(), mono_bold_chain);

    ctx.set_fonts(fonts);
}

fn configure_style(style: &mut egui::Style) {
    style.text_styles = [
        (TextStyle::Heading, FontId::new(20.0, bold_family())),
        (
            TextStyle::Body,
            FontId::new(13.5, FontFamily::Proportional),
        ),
        (TextStyle::Button, FontId::new(13.0, bold_family())),
        (
            TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        ),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);

    let visuals = &mut style.visuals;
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.extreme_bg_color = BG_SOFT;
    visuals.faint_bg_color = BG_SOFT;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = DANGER;
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.weak_bg_fill = BG_HOVER;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);

    visuals.widgets.hovered.bg_fill = SURFACE;
    visuals.widgets.hovered.weak_bg_fill = ACCENT_TINT;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, NAVY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);

    visuals.widgets.active.bg_fill = ACCENT_TINT;
    visuals.widgets.active.weak_bg_fill = ACCENT_TINT_STRONG;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, NAVY);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);

    visuals.widgets.open = visuals.widgets.hovered;

    // Les popups (listes déroulantes) reçoivent une ombre douce.
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(15, 23, 42, 40),
    };
}

// ---------------------------------------------------------------------------
// Composants
// ---------------------------------------------------------------------------

/// Découpe un rectangle horizontal en deux colonnes égales (empilées si étroit).
pub fn two_columns(
    ui: &mut Ui,
    left: impl FnOnce(&mut Ui),
    right: impl FnOnce(&mut Ui),
) {
    let width = ui.available_width();
    if width < 780.0 {
        left(ui);
        ui.add_space(12.0);
        right(ui);
        return;
    }
    // `Ui::columns` partage la largeur en deux colonnes égales et fait
    // avancer le curseur jusqu'au bas de la plus grande des deux.
    let previous_spacing = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 16.0;
    ui.columns(2, |columns| {
        left(&mut columns[0]);
        right(&mut columns[1]);
    });
    ui.spacing_mut().item_spacing.x = previous_spacing;
}

/// Carte blanche avec titre, trait d'accent et sous-titre optionnel aligné à droite.
pub fn card<R>(
    ui: &mut Ui,
    title: &str,
    subtitle: Option<&str>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let frame = Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18));
    frame
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (bar, _) = ui.allocate_exact_size(egui::vec2(4.0, 14.0), Sense::hover());
                ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
                ui.add(Label::new(bold(title, 14.5, TEXT)).selectable(false));
                if let Some(sub) = subtitle {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            Label::new(regular(sub, 11.0, TEXT_MUTED))
                                .selectable(false)
                                .truncate(),
                        );
                    });
                }
            });
            divider(ui);
            ui.add_space(4.0);
            add_contents(ui)
        })
        .inner
}

/// Ligne de séparation horizontale avec un peu d'air autour.
pub fn divider(ui: &mut Ui) {
    ui.add_space(7.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, DIVIDER);
    ui.add_space(3.0);
}

/// Un champ : libellé en petites capitales + valeur en gras, sur deux lignes.
pub fn field(ui: &mut Ui, label: &str, value: &str) {
    ui.add(
        Label::new(bold(label.to_uppercase(), 10.0, TEXT_MUTED))
            .selectable(false)
            .truncate(),
    );
    ui.add(Label::new(bold(value, 13.5, TEXT)).wrap());
}

/// Grille de champs sur deux colonnes (une seule si la carte est étroite).
pub fn field_grid(ui: &mut Ui, fields: &[(&str, String)]) {
    let width = ui.available_width();
    if width < 400.0 {
        for (label, value) in fields {
            field(ui, label, value);
            ui.add_space(8.0);
        }
        return;
    }
    let gap = 18.0;
    let col_w = ((width - gap) / 2.0).floor();
    for pair in fields.chunks(2) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, (label, value)) in pair.iter().enumerate() {
                if index > 0 {
                    ui.add_space(gap);
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_min_width(col_w);
                        ui.set_max_width(col_w);
                        field(ui, label, value);
                    },
                );
            }
        });
        ui.add_space(10.0);
    }
}

/// Note explicative en italique discret.
pub fn note(ui: &mut Ui, text: &str) {
    ui.add(
        Label::new(regular(text, 11.0, TEXT_MUTED).italics())
            .selectable(false)
            .wrap(),
    );
}

/// Puce colorée (badge arrondi), dessinée à la main.
///
/// La puce est un widget de taille fixe connue d'avance (`allocate_exact_size`) :
/// dans une rangée qui passe à la ligne (`horizontal_wrapped`), c'est donc la
/// puce entière qui descend sur la ligne suivante, jamais son texte qui se
/// replie à l'intérieur d'elle-même.
pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    let font = FontId::new(10.5, bold_family());
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let width = galley.size().x + 18.0;
    let height = (galley.size().y + 6.0).max(20.0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(9), bg);
        painter.galley(
            egui::pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            fg,
        );
    }
    response
}

/// Suite de puces qui passent à la ligne automatiquement.
pub fn chips(ui: &mut Ui, items: &[String], fg: Color32, bg: Color32) {
    if items.is_empty() {
        ui.add(Label::new(regular("Aucun élément détecté", 12.0, TEXT_FAINT)).selectable(false));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for item in items {
            badge(ui, item, fg, bg);
        }
    });
}

/// Pastille de légende (point coloré + libellé).
pub fn legend_dot(ui: &mut Ui, color: Color32, label: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    ui.add(Label::new(regular(label, 11.0, TEXT_MUTED)).selectable(false));
}

/// Monogramme dans une tuile arrondie (initiales d'un fabricant, « RAM »…).
pub fn monogram(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(12), bg);
    let size = if text.chars().count() > 2 { 12.0 } else { 17.0 };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::new(size, bold_family()),
        fg,
    );
    response
}

/// Onglet de la barre de navigation, avec soulignement bleu lorsqu'il est actif.
pub fn tab(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let font = FontId::new(13.0, bold_family());
    let color = if selected { NAVY } else { TEXT_MUTED };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let width = galley.size().x + 30.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 42.0), Sense::click());
    let hovered = response.hovered();
    let painter = ui.painter_at(rect);

    if selected {
        let highlight = Rect::from_min_max(
            egui::pos2(rect.left() + 6.0, rect.top() + 6.0),
            egui::pos2(rect.right() - 6.0, rect.bottom() - 4.0),
        );
        painter.rect_filled(highlight, CornerRadius::same(7), ACCENT_TINT);
        let underline = Rect::from_min_max(
            egui::pos2(rect.left() + 10.0, rect.bottom() - 3.0),
            egui::pos2(rect.right() - 10.0, rect.bottom()),
        );
        painter.rect_filled(underline, CornerRadius::same(2), ACCENT);
    } else if hovered {
        let highlight = Rect::from_min_max(
            egui::pos2(rect.left() + 6.0, rect.top() + 6.0),
            egui::pos2(rect.right() - 6.0, rect.bottom() - 4.0),
        );
        painter.rect_filled(highlight, CornerRadius::same(7), BG_HOVER);
    }

    let text_pos = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.center().y - galley.size().y / 2.0 - 1.0,
    );
    painter.galley(text_pos, galley, color);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// Style de bouton dessiné à la main (états survol / clic cohérents).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

/// Bouton actif.
pub fn button(ui: &mut Ui, label: &str, kind: ButtonKind) -> Response {
    button_enabled(ui, label, kind, true)
}

/// Bouton avec état désactivé explicite (grisé, non cliquable).
pub fn button_enabled(ui: &mut Ui, label: &str, kind: ButtonKind, enabled: bool) -> Response {
    let (height, pad_x, radius) = match kind {
        ButtonKind::Primary | ButtonKind::Danger => (36.0, 18.0, 8u8),
        ButtonKind::Secondary => (34.0, 14.0, 8),
        ButtonKind::Ghost => (30.0, 11.0, 7),
    };
    let (fg, fill, fill_hover, fill_pressed, stroke) = match kind {
        ButtonKind::Primary => (Color32::WHITE, ACCENT, Color32::from_rgb(0x1D, 0x4F, 0xD7), Color32::from_rgb(0x1A, 0x44, 0xBD), None),
        ButtonKind::Secondary => (NAVY, SURFACE, Color32::from_rgb(0xF1, 0xF5, 0xFB), Color32::from_rgb(0xE3, 0xEB, 0xF7), Some(BORDER_STRONG)),
        ButtonKind::Ghost => (ACCENT_DARK, Color32::TRANSPARENT, BG_HOVER, ACCENT_TINT, None),
        ButtonKind::Danger => (Color32::WHITE, DANGER, Color32::from_rgb(0xB9, 0x1C, 0x1C), Color32::from_rgb(0x99, 0x1B, 0x1B), None),
    };
    let (fg, fill, fill_hover, fill_pressed, stroke) = if enabled {
        (fg, fill, fill_hover, fill_pressed, stroke)
    } else {
        (TEXT_FAINT, BG_SOFT, BG_SOFT, BG_SOFT, Some(BORDER))
    };

    let font = FontId::new(13.0, bold_family());
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, fg);
    let width = (galley.size().x + pad_x * 2.0).max(24.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let bg = if pressed {
        fill_pressed
    } else if hovered {
        fill_hover
    } else {
        fill
    };

    let painter = ui.painter_at(rect);
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(radius), bg);
    }
    if let Some(stroke_color) = stroke {
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(1.0, stroke_color),
            StrokeKind::Inside,
        );
    }
    let text_pos = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(text_pos, galley, fg);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// Tuile sélectionnable à deux lignes (emplacements mémoire).
pub fn selectable_tile(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    selected: bool,
    width: f32,
) -> Response {
    let height = 58.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(120.0), height), Sense::click());
    let hovered = response.hovered();
    let (bg, border, title_color, border_w) = if selected {
        (ACCENT_TINT, ACCENT, NAVY, 1.5)
    } else if hovered {
        (BG_HOVER, BORDER_STRONG, NAVY, 1.0)
    } else {
        (SURFACE, BORDER, TEXT, 1.0)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(border_w, border),
        StrokeKind::Inside,
    );
    let mut tx = rect.left() + 14.0;
    if selected {
        let bar = Rect::from_center_size(
            egui::pos2(rect.left() + 11.0, rect.center().y),
            egui::vec2(3.0, 26.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), ACCENT);
        tx += 8.0;
    }
    let max_text = (rect.right() - tx - 10.0).max(20.0);
    let title_font = FontId::new(12.5, bold_family());
    let title_text = fit_text(&painter, title, title_font.clone(), max_text);
    painter.text(
        egui::pos2(tx, rect.top() + 19.0),
        Align2::LEFT_CENTER,
        title_text,
        title_font,
        title_color,
    );
    let sub_font = FontId::new(10.5, FontFamily::Proportional);
    let sub_text = fit_text(&painter, subtitle, sub_font.clone(), max_text);
    painter.text(
        egui::pos2(tx, rect.top() + 39.0),
        Align2::LEFT_CENTER,
        sub_text,
        sub_font,
        TEXT_MUTED,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// Barre de progression arrondie.
pub fn progress_bar(ui: &mut Ui, fraction: f32, height: f32, fill: Color32, track: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let radius = CornerRadius::same(((height / 2.0).ceil() as u8).min(127));
    painter.rect_filled(rect, radius, track);
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.001 {
        let filled_w = (rect.width() * f).clamp(height.min(rect.width()), rect.width());
        let filled = Rect::from_min_size(rect.min, egui::vec2(filled_w, rect.height()));
        painter.rect_filled(filled, radius, fill);
    }
}

/// Ton d'un encadré d'information.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Good,
    Warn,
    Muted,
}

impl Tone {
    fn colors(self) -> (Color32, Color32, Color32) {
        match self {
            Tone::Info => (ACCENT_TINT, ACCENT, ACCENT_DARK),
            Tone::Good => (GOOD_TINT, GOOD, GOOD_DARK),
            Tone::Warn => (WARN_TINT, WARN, WARN_DARK),
            Tone::Muted => (BG_SOFT, BORDER_STRONG, TEXT_MUTED),
        }
    }
}

/// Encadré d'information coloré (avertissement, succès, explication).
pub fn callout(ui: &mut Ui, tone: Tone, title: &str, body: &str) {
    let (bg, bar_color, title_color) = tone.colors();
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (bar, _) = ui.allocate_exact_size(egui::vec2(3.0, 15.0), Sense::hover());
                ui.painter().rect_filled(bar, CornerRadius::same(2), bar_color);
                ui.add(Label::new(bold(title, 12.0, title_color)).selectable(false));
            });
            if !body.is_empty() {
                ui.add_space(3.0);
                ui.add(Label::new(regular(body, 12.0, TEXT)).wrap());
            }
        });
}

/// Tronque un texte avec une ellipsis pour qu'il tienne dans `max_width`.
pub fn fit_text(painter: &Painter, text: &str, font: FontId, max_width: f32) -> String {
    if max_width <= 6.0 {
        return "…".to_owned();
    }
    let full = painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    if full.size().x <= max_width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    loop {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        let width = painter
            .layout_no_wrap(candidate.clone(), font.clone(), Color32::WHITE)
            .size()
            .x;
        if width <= max_width || chars.is_empty() {
            return candidate;
        }
    }
}

/// Remplit un rectangle par un dégradé horizontal (maillage à deux couleurs).
pub fn gradient_rect(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    painter.add(Shape::mesh(mesh));
}

/// Remplit un rectangle par un dégradé vertical.
pub fn gradient_rect_vertical(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    painter.add(Shape::mesh(mesh));
}

// ---------------------------------------------------------------------------
// Icône de l'application (générée en code : tuile dégradée, « Z » blanc, LED orange)
// ---------------------------------------------------------------------------

fn inside_rounded(fx: f32, fy: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if fx < x0 || fx > x1 || fy < y0 || fy > y1 {
        return false;
    }
    let cx = fx.clamp(x0 + r, x1 - r);
    let cy = fy.clamp(y0 + r, y1 - r);
    let dx = fx - cx;
    let dy = fy - cy;
    dx * dx + dy * dy <= r * r
}

fn inside_polygon(fx: f32, fy: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = poly.len().saturating_sub(1);
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if ((yi > fy) != (yj > fy)) && (fx < (xj - xi) * (fy - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

const Z_TOP: [(f32, f32); 4] = [(0.22, 0.25), (0.78, 0.25), (0.78, 0.39), (0.22, 0.39)];
const Z_BOTTOM: [(f32, f32); 4] = [(0.22, 0.61), (0.78, 0.61), (0.78, 0.75), (0.22, 0.75)];
const Z_DIAGONAL: [(f32, f32); 4] = [(0.64, 0.38), (0.78, 0.38), (0.36, 0.62), (0.22, 0.62)];

/// Icône 64×64 de Rust-Z (suréchantillonnée 4× pour un liseré propre).
pub fn app_icon() -> egui::IconData {
    const OUT: usize = 64;
    const SS: usize = 4;
    let n = OUT * SS;
    let mut rgba = vec![0u8; OUT * OUT * 4];
    let grad_a = Color32::from_rgb(0x3B, 0x8B, 0xFF);
    let grad_b = Color32::from_rgb(0x12, 0x3C, 0x9E);
    let led = Color32::from_rgb(0xFF, 0x9F, 0x43);

    for oy in 0..OUT {
        for ox in 0..OUT {
            let mut rgb_sum = [0f32; 3];
            let mut alpha_sum = 0u32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = ox * SS + sx;
                    let y = oy * SS + sy;
                    let fx = (x as f32 + 0.5) / n as f32;
                    let fy = (y as f32 + 0.5) / n as f32;
                    if !inside_rounded(fx, fy, 0.03, 0.03, 0.97, 0.97, 0.22) {
                        continue;
                    }
                    let t = (fx * 0.55 + fy * 0.45).clamp(0.0, 1.0);
                    let mut color = lerp_color(grad_a, grad_b, t);
                    if inside_polygon(fx, fy, &Z_TOP)
                        || inside_polygon(fx, fy, &Z_BOTTOM)
                        || inside_polygon(fx, fy, &Z_DIAGONAL)
                    {
                        color = Color32::from_rgb(0xF8, 0xFA, 0xFF);
                    }
                    let dx = fx - 0.80;
                    let dy = fy - 0.185;
                    if dx * dx + dy * dy <= 0.055 * 0.055 {
                        color = led;
                    }
                    rgb_sum[0] += color.r() as f32;
                    rgb_sum[1] += color.g() as f32;
                    rgb_sum[2] += color.b() as f32;
                    alpha_sum += 1;
                }
            }
            let idx = (oy * OUT + ox) * 4;
            if alpha_sum > 0 {
                let a = alpha_sum as f32 / (SS * SS) as f32;
                rgba[idx] = (rgb_sum[0] / alpha_sum as f32).round() as u8;
                rgba[idx + 1] = (rgb_sum[1] / alpha_sum as f32).round() as u8;
                rgba[idx + 2] = (rgb_sum[2] / alpha_sum as f32).round() as u8;
                rgba[idx + 3] = (a * 255.0).round() as u8;
            }
        }
    }

    egui::IconData {
        rgba,
        width: OUT as u32,
        height: OUT as u32,
    }
}
