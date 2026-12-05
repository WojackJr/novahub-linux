//! Nine themes ported one-to-one from the original `ThemeManager`.

use egui::Color32;

#[derive(Clone, Debug)]
pub struct Theme {
    pub key: &'static str,
    pub window_bg: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub input: Color32,
    pub button: Color32,
    pub toggle: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub button_border: Color32,
    pub accent: Color32,
    pub controller_accent: Color32,
    pub active: Color32,
    pub active_ink: Color32,
    pub selected: Color32,
    pub active_surface: Color32,
    pub hover_surface: Color32,
    pub controller_body: Color32,
    pub controller_surface: Color32,
    pub controller_detail: Color32,
    pub circularity_within: Color32,
    pub circularity_beyond: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub inactive: Color32,
}

fn color(value: &str) -> Color32 {
    let value = value.trim_start_matches('#');
    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&value[range], 16).unwrap_or(0)
    };
    Color32::from_rgb(parse(0..2), parse(2..4), parse(4..6))
}

fn mix(first: Color32, second: Color32, amount: f32) -> Color32 {
    let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
    Color32::from_rgb(
        blend(first.r(), second.r()),
        blend(first.g(), second.g()),
        blend(first.b(), second.b()),
    )
}

#[allow(clippy::too_many_arguments)]
fn make(
    key: &'static str,
    background: &str,
    panel: &str,
    surface: &str,
    accent: &str,
    controller_accent: &str,
    active: &str,
    selected: &str,
    active_surface: &str,
    text_primary: Option<&str>,
    text_secondary: Option<&str>,
    text_muted: Option<&str>,
    inactive: Option<&str>,
    controller_body: Option<&str>,
    controller_surface: Option<&str>,
    controller_detail: Option<&str>,
    active_ink: Option<&str>,
    circularity_within: Option<&str>,
    circularity_beyond: Option<&str>,
) -> Theme {
    let background = color(background);
    let surface = color(surface);
    let accent = color(accent);
    let controller_accent = color(controller_accent);
    let selected = color(selected);
    Theme {
        key,
        window_bg: background,
        panel: color(panel),
        surface,
        input: mix(surface, accent, 0.12),
        button: mix(surface, accent, 0.18),
        toggle: mix(surface, accent, 0.14),
        border: mix(surface, accent, 0.22),
        border_strong: mix(surface, accent, 0.34),
        button_border: mix(surface, accent, 0.30),
        accent,
        controller_accent,
        active: color(active),
        active_ink: active_ink.map(color).unwrap_or(background),
        selected,
        active_surface: color(active_surface),
        hover_surface: mix(selected, accent, 0.18),
        controller_body: controller_body
            .map(color)
            .unwrap_or_else(|| mix(background, controller_accent, 0.13)),
        controller_surface: controller_surface
            .map(color)
            .unwrap_or_else(|| mix(background, controller_accent, 0.05)),
        controller_detail: controller_detail
            .map(color)
            .unwrap_or_else(|| mix(background, controller_accent, 0.32)),
        circularity_within: color(circularity_within.unwrap_or("#68DDA3")),
        circularity_beyond: color(circularity_beyond.unwrap_or("#A991FF")),
        text_primary: color(text_primary.unwrap_or("#E8F0F4")),
        text_secondary: color(text_secondary.unwrap_or("#AEBFCB")),
        text_muted: color(text_muted.unwrap_or("#819CA9")),
        inactive: color(inactive.unwrap_or("#93ADA9")),
    }
}

pub fn themes() -> Vec<Theme> {
    vec![
        make(
            "stellar-white", "#E8EDEF", "#F7F9FA", "#FFFFFF", "#297D78", "#1E5964", "#56C7AE",
            "#D7ECE8", "#86CDBD", Some("#18262D"), Some("#51646D"), Some("#71858E"),
            Some("#667C84"), Some("#F5F6F4"), Some("#E2E7E7"), Some("#8FA1A5"), Some("#10272B"),
            Some("#258566"), Some("#7357B5"),
        ),
        make(
            "space-purple", "#14121C", "#201C2B", "#292337", "#C9A7FF", "#E1D1FF", "#A88BE8",
            "#403455", "#614A82", None, None, None, None, Some("#4A3B60"), Some("#261E34"),
            Some("#8F79AB"), None, None, Some("#F2B85B"),
        ),
        make(
            "black", "#050505", "#0D0D0F", "#171719", "#FFFFFF", "#FFFFFF", "#F2F2F2", "#252527",
            "#4A4A4E", Some("#FFFFFF"), Some("#C7C7CB"), Some("#929296"), Some("#A8A8AC"),
            Some("#111113"), Some("#080809"), Some("#58585D"), Some("#050505"), None,
            Some("#69A8FF"),
        ),
        make(
            "gray", "#15191D", "#20262B", "#2B3339", "#BCC8CC", "#F2F4F5", "#92A5AB", "#3A454B",
            "#56666E", None, None, None, None, Some("#5A6064"), Some("#2C3236"), Some("#A2ABB0"),
            None, None, None,
        ),
        make(
            "pink", "#240B18", "#3B1028", "#58163C", "#FF79B0", "#FFF0F6", "#FF91BF", "#6E204A",
            "#A92E6B", Some("#FFF7FA"), Some("#F2BED3"), Some("#C985A2"), Some("#D99AB5"),
            Some("#F3A3C4"), Some("#B84F7B"), Some("#FFD6E6"), Some("#34101F"), Some("#66D6A0"),
            Some("#FFD166"),
        ),
        make(
            "light-blue", "#0E1821", "#172735", "#20384A", "#86D7FF", "#E2F8FF", "#62C3EE",
            "#254A61", "#34779B", None, None, None, None, Some("#79BDD6"), Some("#326E86"),
            Some("#D3F3FF"), Some("#0B2634"), None, None,
        ),
        make(
            "golden-yellow", "#17130E", "#251F17", "#30281E", "#FFD45F", "#FFF0B2", "#E9B832",
            "#4C3B25", "#76552A", None, None, None, None, Some("#D8AA38"), Some("#7B5415"),
            Some("#FFE89A"), Some("#322207"), None, None,
        ),
        make(
            "midnight-blue", "#050A14", "#091426", "#0E2038", "#6E98D4", "#D1E3FF", "#527FBD",
            "#18345B", "#254B7D", None, None, None, None, Some("#142542"), Some("#071225"),
            Some("#4A6795"), None, None, None,
        ),
        make(
            "light-green", "#0D1B16", "#172B22", "#214033", "#86E3AF", "#E4FFF0", "#66D895",
            "#285B43", "#377E59", None, None, None, None, Some("#91D7AC"), Some("#3F8B61"),
            Some("#D8F7E4"), Some("#0C291A"), Some("#67C9FF"), Some("#E5A0FF"),
        ),
    ]
}

pub fn theme_labels(language: &str) -> Vec<(&'static str, &'static str)> {
    match language {
        "en-US" => vec![
            ("stellar-white", " Stellar White"),
            ("space-purple", " Space Purple"),
            ("black", " Black"),
            ("gray", " Gray"),
            ("pink", " Pink"),
            ("light-blue", " Light Blue"),
            ("golden-yellow", " Golden Yellow"),
            ("midnight-blue", " Midnight Blue"),
            ("light-green", " Light Green"),
        ],
        "es-ES" => vec![
            ("stellar-white", " Blanco Estelar"),
            ("space-purple", " Púrpura Espacial"),
            ("black", " Negro"),
            ("gray", " Gris"),
            ("pink", " Rosa"),
            ("light-blue", " Azul Claro"),
            ("golden-yellow", " Amarillo Dorado"),
            ("midnight-blue", " Azul Medianoche"),
            ("light-green", " Verde Claro"),
        ],
        _ => vec![
            ("stellar-white", " Branco Estelar"),
            ("space-purple", " Roxo Espacial"),
            ("black", " Preto"),
            ("gray", " Cinza"),
            ("pink", " Rosa"),
            ("light-blue", " Azul Claro"),
            ("golden-yellow", " Amarelo Dourado"),
            ("midnight-blue", " Azul Meia-noite"),
            ("light-green", " Verde Claro"),
        ],
    }
}
