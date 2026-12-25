//! Palette, fonts and global egui styling.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText, Stroke, Vec2};
use std::sync::{Arc, RwLock};

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub rail: Color32,
    pub side: Color32,
    pub main: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub active: Color32,
    pub line: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub rose: Color32,
    pub sky: Color32,
    pub leaf: Color32,
    pub violet: Color32,
    /// Animations allowed (off for reduced motion and lite mode).
    pub motion: bool,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const DUSK: Palette = Palette {
    dark: true,
    rail: c(22, 18, 26),
    side: c(30, 25, 35),
    main: c(38, 32, 44),
    raised: c(48, 41, 55),
    hover: c(45, 38, 52),
    active: c(59, 50, 67),
    line: c(60, 51, 68),
    text: c(245, 239, 243),
    sub: c(194, 182, 196),
    faint: c(146, 132, 150),
    accent: c(255, 193, 69),
    accent_ink: c(43, 28, 6),
    rose: c(242, 128, 142),
    sky: c(131, 184, 235),
    leaf: c(146, 206, 146),
    violet: c(186, 160, 242),
    motion: true,
};

pub const THEMES: [&str; 6] = ["Dusk", "Daybreak", "Small hours", "Ember", "Harbor", "Custom"];

pub fn preset(i: usize) -> Palette {
    match i {
        1 => Palette {
            dark: false,
            rail: c(226, 219, 229),
            side: c(237, 232, 239),
            main: c(250, 248, 251),
            raised: c(255, 255, 255),
            hover: c(229, 222, 232),
            active: c(217, 207, 221),
            line: c(217, 208, 221),
            text: c(41, 31, 46),
            sub: c(92, 78, 98),
            faint: c(125, 110, 131),
            accent: c(250, 182, 48),
            accent_ink: c(43, 28, 6),
            rose: c(193, 53, 78),
            sky: c(32, 104, 168),
            leaf: c(42, 124, 60),
            violet: c(112, 74, 190),
            motion: true,
        },
        2 => Palette {
            rail: c(8, 8, 11),
            side: c(13, 13, 18),
            main: c(18, 18, 25),
            raised: c(28, 28, 38),
            hover: c(26, 26, 35),
            active: c(38, 38, 51),
            line: c(40, 40, 54),
            ..DUSK
        },
        3 => derive(c(43, 30, 27), c(255, 140, 92)),
        4 => derive(c(26, 38, 51), c(255, 206, 120)),
        _ => DUSK,
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

pub fn luma(x: Color32) -> f32 {
    (0.299 * x.r() as f32 + 0.587 * x.g() as f32 + 0.114 * x.b() as f32) / 255.0
}

/// Readable ink for text on a solid fill.
pub fn ink_on(x: Color32) -> Color32 {
    if luma(x) > 0.55 { mix(x, c(20, 10, 14), 0.86) } else { c(255, 255, 255) }
}

/// Build a full palette from one background and one accent color.
pub fn derive(bg: Color32, accent: Color32) -> Palette {
    let dark = luma(bg) < 0.5;
    let base = if dark { DUSK } else { preset(1) };
    let (lift, sink) = if dark { (Color32::WHITE, Color32::BLACK) } else { (Color32::WHITE, c(60, 40, 66)) };
    let s = if dark { 1.0 } else { 0.55 };
    Palette {
        dark,
        rail: mix(bg, sink, 0.38 * s),
        side: mix(bg, sink, 0.19 * s),
        main: bg,
        raised: mix(bg, lift, if dark { 0.055 } else { 0.7 }),
        hover: mix(bg, if dark { lift } else { sink }, 0.045),
        active: mix(bg, if dark { lift } else { sink }, 0.11),
        line: mix(bg, if dark { lift } else { sink }, 0.11),
        accent,
        accent_ink: ink_on(accent),
        ..base
    }
}

static PAL: RwLock<Palette> = RwLock::new(DUSK);

pub fn pal() -> Palette {
    *PAL.read().unwrap()
}

pub fn alpha(x: Color32, a: f32) -> Color32 {
    x.gamma_multiply(a)
}

#[derive(Clone, Copy, PartialEq)]
pub enum W {
    R,
    M,
    S,
    B,
    /// Display face for names of places and screens.
    D,
}

pub fn fam(name: &'static str) -> FontFamily {
    FontFamily::Name(name.into())
}

pub fn font(size: f32, w: W) -> FontId {
    let family = match w {
        W::R => FontFamily::Proportional,
        W::M => fam("medium"),
        W::S => fam("semibold"),
        W::B => fam("bold"),
        W::D => fam("display"),
    };
    FontId::new(size, family)
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn ico(size: f32) -> FontId {
    FontId::new(size, fam("ico"))
}

pub fn ico_fill(size: f32) -> FontId {
    FontId::new(size, fam("icofill"))
}

pub fn t(s: impl Into<String>, size: f32, w: W, color: Color32) -> RichText {
    RichText::new(s).font(font(size, w)).color(color)
}

pub fn ic(s: &str, size: f32, color: Color32) -> RichText {
    RichText::new(s).font(ico(size)).color(color)
}

pub fn icf(s: &str, size: f32, color: Color32) -> RichText {
    RichText::new(s).font(ico_fill(size)).color(color)
}

/// Fonts people can pick for their display name.
pub const NAME_FONTS: [(&str, &str); 6] = [
    ("Porch", "semibold"),
    ("Rounded", "fredoka"),
    ("Script", "pacifico"),
    ("Pixel", "silkscreen"),
    ("Marker", "caveat"),
    ("Wide", "unbounded"),
];

pub fn install_fonts(ctx: &egui::Context) {
    let mut d = FontDefinitions::default();
    let fallback = d.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mono_fallback = d.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    macro_rules! add {
        ($name:literal, $file:literal) => {
            d.font_data.insert($name.into(), Arc::new(FontData::from_static(include_bytes!(concat!("../assets/fonts/", $file)))));
        };
    }
    add!("figtree", "figtree-400.ttf");
    add!("medium", "figtree-500.ttf");
    add!("semibold", "figtree-600.ttf");
    add!("bold", "figtree-700.ttf");
    add!("display", "bricolage-grotesque-800.ttf");
    add!("jb", "jetbrains-mono-400.ttf");
    add!("fredoka", "fredoka-600.ttf");
    add!("pacifico", "pacifico-400.ttf");
    add!("silkscreen", "silkscreen-400.ttf");
    add!("caveat", "caveat-700.ttf");
    add!("unbounded", "unbounded-700.ttf");
    add!("ico", "icons-regular.ttf");
    add!("icofill", "icons-fill.ttf");
    add!("icobold", "icons-bold.ttf");
    let with = |first: &str, rest: &[String]| {
        let mut v = vec![first.to_owned()];
        v.extend(rest.iter().cloned());
        v
    };
    d.families.insert(FontFamily::Proportional, with("figtree", &fallback));
    d.families.insert(FontFamily::Monospace, with("jb", &mono_fallback));
    for n in ["medium", "semibold", "bold", "display", "fredoka", "pacifico", "silkscreen", "caveat", "unbounded"] {
        d.families.insert(FontFamily::Name(n.into()), with(n, &fallback));
    }
    for n in ["ico", "icofill", "icobold"] {
        d.families.insert(FontFamily::Name(n.into()), vec![n.to_owned()]);
    }
    ctx.set_fonts(d);
}

pub fn apply(ctx: &egui::Context, p: Palette) {
    *PAL.write().unwrap() = p;
    ctx.set_theme(if p.dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        v.dark_mode = p.dark;
        v.override_text_color = None;
        v.panel_fill = p.main;
        v.window_fill = p.raised;
        v.window_stroke = Stroke::new(1.0, p.line);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = p.rail;
        v.text_edit_bg_color = Some(p.side);
        v.faint_bg_color = p.hover;
        v.hyperlink_color = p.sky;
        v.selection.bg_fill = alpha(p.accent, 0.35);
        v.selection.stroke = Stroke::new(1.0, p.accent);
        let shadow = egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(if p.dark { 110 } else { 46 }) };
        v.window_shadow = shadow;
        v.popup_shadow = shadow;
        v.text_cursor.stroke = Stroke::new(2.0, p.accent);
        for (w, bg, fg) in [
            (&mut v.widgets.noninteractive, p.main, p.sub),
            (&mut v.widgets.inactive, p.raised, p.sub),
            (&mut v.widgets.hovered, p.active, p.text),
            (&mut v.widgets.active, p.active, p.text),
            (&mut v.widgets.open, p.active, p.text),
        ] {
            w.bg_fill = bg;
            w.weak_bg_fill = bg;
            w.bg_stroke = Stroke::new(1.0, p.line);
            w.fg_stroke = Stroke::new(1.0, fg);
            w.corner_radius = CornerRadius::same(8);
            w.expansion = 0.0;
        }
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.window_margin = Margin::same(0);
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.spacing.scroll.floating = true;
        s.interaction.tooltip_delay = 0.35;
        s.interaction.selectable_labels = false;
        use egui::TextStyle as T;
        s.text_styles = [
            (T::Small, font(12.0, W::R)),
            (T::Body, font(14.5, W::R)),
            (T::Button, font(14.0, W::M)),
            (T::Heading, font(22.0, W::D)),
            (T::Monospace, mono(13.0)),
        ]
        .into();
    });
}
