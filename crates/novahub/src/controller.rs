//! Controller artwork ported from the original WPF `ControllerView`.
//!
//! The original draws vector paths with `DrawingContext`. Here the same paths
//! are flattened and filled through a small SVG parser, so the proportions and
//! hit highlights stay identical.

use std::sync::OnceLock;

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions};
use novahub_core::model::{Buttons, Gamepad, Normalize};

use crate::svg::{self, SubPath};
use crate::theme::Theme;

pub const DESIGN_WIDTH: f32 = 560.0;
pub const DESIGN_HEIGHT: f32 = 390.0;

/// Textures embedded in the original `ControllerView`.
pub struct Artwork {
    pub app_icon: TextureHandle,
    pub brand_name: TextureHandle,
}

impl Artwork {
    /// Loads the artwork used by the controller drawing. `brand-name.png` is a
    /// dark mask on transparency, so its RGB channels become white while the
    /// alpha is kept; `Painter::image` then tints it with the theme accent.
    pub fn load(ctx: &egui::Context) -> Self {
        let brand = decode(include_bytes!("../../../assets/brand-name.png"), true);
        let icon = decode(include_bytes!("../../../assets/icon.png"), false);
        Self {
            app_icon: ctx.load_texture("novahub-icon", icon, TextureOptions::LINEAR),
            brand_name: ctx.load_texture("novahub-brand", brand, TextureOptions::LINEAR),
        }
    }
}

fn decode(bytes: &[u8], recolor: bool) -> egui::ColorImage {
    let image = image::load_from_memory(bytes)
        .expect("embedded PNG")
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let mut pixels = image.into_raw();
    if recolor {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[0] = 255;
            pixel[1] = 255;
            pixel[2] = 255;
        }
    }
    egui::ColorImage::from_rgba_unmultiplied(size, &pixels)
}

struct ViewMap {
    center: Pos2,
    scale: f32,
}

impl ViewMap {
    fn new(rect: Rect) -> Self {
        Self {
            center: rect.center(),
            scale: (rect.width() / DESIGN_WIDTH)
                .min(rect.height() / DESIGN_HEIGHT)
                .max(0.001),
        }
    }

    fn p(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(
            self.center.x + (x - DESIGN_WIDTH / 2.0) * self.scale,
            self.center.y + (y - DESIGN_HEIGHT / 2.0) * self.scale * 0.95,
        )
    }

    fn width(&self, width: f32) -> f32 {
        (width * self.scale).max(0.6)
    }

    fn text(&self, painter: &Painter, text: &str, x: f32, y: f32, color: Color32, size: f32) {
        painter.text(
            self.p(x, y),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(self.width(size)),
            color,
        );
    }
}

fn body_path() -> &'static [SubPath] {
    static PATHS: OnceLock<Vec<SubPath>> = OnceLock::new();
    PATHS.get_or_init(|| {
        svg::parse(
            "M 157,69 C 112,68 90,93 75,135 C 52,188 22,294 37,340 \
             C 43,372 61,396 78,386 C 101,373 126,338 149,320 \
             C 165,309 185,306 210,306 L 350,306 \
             C 375,306 395,309 411,320 C 434,338 459,373 482,386 \
             C 499,396 517,372 523,340 C 538,294 508,188 485,135 \
             C 470,93 448,68 403,69 Z",
        )
    })
}

fn center_panel_path() -> &'static [SubPath] {
    static PATHS: OnceLock<Vec<SubPath>> = OnceLock::new();
    PATHS.get_or_init(|| {
        svg::parse(
            "M 185,69 L 215,138 Q 220,160 240,161 L 320,161 \
             Q 340,160 345,138 L 375,69",
        )
    })
}

fn pressed(input: Option<&Gamepad>, button: Buttons) -> bool {
    input.is_some_and(|pad| pad.buttons.contains(button))
}

pub fn draw(
    painter: &Painter,
    rect: Rect,
    input: Option<&Gamepad>,
    theme: &Theme,
    art: &Artwork,
) {
    let map = ViewMap::new(rect);
    let accent = theme.controller_accent;
    let surface = theme.controller_surface;
    let active = theme.active;
    let ink = theme.active_ink;

    svg::paint(
        painter,
        body_path(),
        |point| map.p(point.x, point.y),
        Some(theme.controller_body),
        Some((map.width(2.35), accent)),
    );
    svg::paint(
        painter,
        center_panel_path(),
        |point| map.p(point.x, point.y),
        None,
        Some((map.width(1.35), theme.controller_detail)),
    );
    let brand_min = map.p(230.0, 166.0);
    let brand_max = map.p(330.0, 194.5);
    painter.image(
        art.brand_name.id(),
        Rect::from_min_max(brand_min, brand_max),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        accent,
    );

    // Triggers and bumpers, moved up 4 design units as in the original.
    trigger(painter, &map, 154.0, input.map(|pad| pad.lt), theme);
    trigger(painter, &map, 406.0, input.map(|pad| pad.rt), theme);
    shoulder(painter, &map, 154.0, pressed(input, Buttons::LB), "LB", theme);
    shoulder(painter, &map, 406.0, pressed(input, Buttons::RB), "RB", theme);

    stick(
        painter,
        &map,
        Pos2::new(135.0, 168.0),
        input.map(|pad| (Normalize::axis(pad.lx), Normalize::axis(pad.ly))),
        pressed(input, Buttons::LS),
        "LS",
        theme,
    );
    stick(
        painter,
        &map,
        Pos2::new(351.0, 250.0),
        input.map(|pad| (Normalize::axis(pad.rx), Normalize::axis(pad.ry))),
        pressed(input, Buttons::RS),
        "RS",
        theme,
    );

    draw_dpad(painter, &map, input, theme);
    face_button(painter, &map, "Y", pressed(input, Buttons::Y), 426.0, 141.0, theme);
    face_button(painter, &map, "X", pressed(input, Buttons::X), 397.0, 170.0, theme);
    face_button(painter, &map, "B", pressed(input, Buttons::B), 455.0, 170.0, theme);
    face_button(painter, &map, "A", pressed(input, Buttons::A), 426.0, 199.0, theme);

    system_button(
        painter,
        &map,
        Pos2::new(220.0, 109.0),
        65.0,
        pressed(input, Buttons::View),
        false,
        theme,
    );
    system_button(
        painter,
        &map,
        Pos2::new(340.0, 109.0),
        -65.0,
        pressed(input, Buttons::Menu),
        true,
        theme,
    );

    painter.circle_filled(map.p(280.0, 101.0), map.width(20.0), surface);
    painter.circle_stroke(
        map.p(280.0, 101.0),
        map.width(20.0),
        Stroke::new(map.width(1.55), accent),
    );
    map.text(painter, "G", 280.0, 101.0, accent, 17.0);

    rounded(
        painter,
        &map,
        Pos2::new(280.0, 144.0),
        40.0,
        17.0,
        6.0,
        0.0,
        surface,
        Some(accent),
    );
    painter.circle_filled(map.p(280.0, 144.0), map.width(3.0), accent);
    rounded(
        painter,
        &map,
        Pos2::new(280.0, 285.5),
        40.0,
        17.0,
        6.0,
        0.0,
        surface,
        Some(accent),
    );
    map.text(painter, "M", 280.0, 285.5, accent, 10.0);

    let _ = (active, ink);
}

fn trigger(painter: &Painter, map: &ViewMap, x: f32, value: Option<u8>, theme: &Theme) {
    let amount = (value.unwrap_or(0) as f32 / 255.0).clamp(0.0, 1.0);
    let path = format!(
        "M {a},4 C {a},-6 {b},-13 {c},-13 C {d},-13 {e},-6 {e},4 \
         C {f},12 {g},24 {f},32 Q {f},36 {h},36 L {i},36 Q {j},36 {j},32 \
         C {k},24 {k},12 {a},4 Z",
        a = x - 20.0,
        b = x - 11.0,
        c = x,
        d = x + 11.0,
        e = x + 20.0,
        f = x + 22.0,
        g = x + 23.0,
        h = x + 18.0,
        i = x - 18.0,
        j = x - 22.0,
        k = x - 23.0,
    );
    let paths = svg::parse(&path);
    svg::paint(
        painter,
        &paths,
        |point| map.p(point.x, point.y),
        Some(theme.controller_surface),
        None,
    );
    if amount > 0.0 {
        let clipped = svg::clip_below(&paths[0].points, 36.0 - 49.0 * amount);
        let mapped: Vec<Pos2> = clipped.iter().map(|point| map.p(point.x, point.y)).collect();
        svg::paint_points(painter, &mapped, Some(theme.active), None);
    }
    svg::paint(
        painter,
        &paths,
        |point| map.p(point.x, point.y),
        None,
        Some((map.width(1.55), theme.controller_accent)),
    );
    map.text(
        painter,
        if x < 280.0 { "LT" } else { "RT" },
        x,
        15.5,
        if amount >= 0.55 { theme.active_ink } else { theme.controller_accent },
        14.0,
    );
}

fn shoulder(
    painter: &Painter,
    map: &ViewMap,
    x: f32,
    is_pressed: bool,
    label: &str,
    theme: &Theme,
) {
    let path = format!(
        "M {a},42 L {b},42 Q {c},42 {c},46 C {c},54 {d},60 {e},62 \
         C {f},64 {g},64 {h},62 C {i},60 {j},54 {j},46 Q {j},42 {k},42 Z",
        a = x - 19.0,
        b = x + 19.0,
        c = x + 23.0,
        d = x + 20.0,
        e = x + 15.0,
        f = x + 7.0,
        g = x - 7.0,
        h = x - 15.0,
        i = x - 20.0,
        j = x - 23.0,
        k = x - 19.0,
    );
    let paths = svg::parse(&path);
    svg::paint(
        painter,
        &paths,
        |point| map.p(point.x, point.y),
        Some(if is_pressed { theme.active } else { theme.controller_surface }),
        Some((map.width(1.45), theme.controller_accent)),
    );
    map.text(
        painter,
        label,
        x,
        51.0,
        if is_pressed { theme.active_ink } else { theme.controller_accent },
        10.5,
    );
}

fn stick(
    painter: &Painter,
    map: &ViewMap,
    center: Pos2,
    position: Option<(f64, f64)>,
    is_pressed: bool,
    label: &str,
    theme: &Theme,
) {
    let pen = Stroke::new(map.width(1.45), theme.controller_accent);
    painter.circle_filled(
        map.p(center.x, center.y),
        map.width(38.0),
        theme.controller_surface,
    );
    painter.circle_stroke(map.p(center.x, center.y), map.width(38.0), pen);
    let cap = position
        .map(|(x, y)| {
            Pos2::new(
                center.x + x as f32 * 14.0,
                center.y - y as f32 * 14.0,
            )
        })
        .unwrap_or(center);
    painter.circle_filled(
        map.p(cap.x, cap.y),
        map.width(23.0),
        if is_pressed { theme.active } else { theme.controller_surface },
    );
    painter.circle_stroke(map.p(cap.x, cap.y), map.width(23.0), pen);
    map.text(
        painter,
        label,
        cap.x,
        cap.y,
        if is_pressed { theme.active_ink } else { theme.controller_accent },
        13.0,
    );
}

fn draw_dpad(painter: &Painter, map: &ViewMap, input: Option<&Gamepad>, theme: &Theme) {
    let x = 207.0;
    let y = 250.0;
    let scale = 0.74;
    let dpad = |px: f32, py: f32| -> Pos2 {
        let sx = x + (px - x) * scale;
        let sy = y + (py - y) * scale;
        map.p(sx, sy)
    };
    let shape = format!(
        "M {a},{b} L {c},{b} Q {d},{b} {d},{e} L {d},{f} L {g},{f} Q {h},{f} {h},{i} \
         L {h},{j} Q {h},{k} {g},{k} L {d},{k} L {d},{l} Q {d},{m} {c},{m} L {a},{m} \
         Q {n},{m} {n},{l} L {n},{k} L {o},{k} Q {p},{k} {p},{j} L {p},{i} Q {p},{f} {o},{f} \
         L {n},{f} L {n},{e} Q {n},{b} {a},{b} Z",
        a = x - 12.0,
        b = y - 45.0,
        c = x + 12.0,
        d = x + 18.0,
        e = y - 38.0,
        f = y - 18.0,
        g = x + 38.0,
        h = x + 45.0,
        i = y - 11.0,
        j = y + 11.0,
        k = y + 18.0,
        l = y + 38.0,
        m = y + 45.0,
        n = x - 18.0,
        o = x - 38.0,
        p = x - 45.0,
    );
    let paths = svg::parse(&shape);
    let mapped: Vec<Vec<Pos2>> = paths
        .iter()
        .map(|subpath| subpath.points.iter().map(|point| dpad(point.x, point.y)).collect())
        .collect();
    for points in &mapped {
        svg::fill_polygon(painter, points, theme.controller_surface);
        let mut line = points.clone();
        if let Some(first) = line.first().copied() {
            line.push(first);
        }
        painter.add(egui::Shape::line(
            line,
            Stroke::new(map.width(1.55), theme.controller_accent),
        ));
    }

    let directions = [
        (
            Buttons::Up,
            format!(
                "M {a},{b} L {c},{b} L {c},{d} Q {c},{e} {f},{e} L {g},{e} Q {h},{e} {h},{d} Z",
                a = x - 17.0,
                b = y - 18.0,
                c = x + 17.0,
                d = y - 38.0,
                e = y - 44.0,
                f = x + 11.0,
                g = x - 11.0,
                h = x - 17.0
            ),
        ),
        (
            Buttons::Down,
            format!(
                "M {a},{b} L {c},{b} L {c},{d} Q {c},{e} {f},{e} L {g},{e} Q {h},{e} {h},{d} Z",
                a = x - 17.0,
                b = y + 18.0,
                c = x + 17.0,
                d = y + 38.0,
                e = y + 44.0,
                f = x + 11.0,
                g = x - 11.0,
                h = x - 17.0
            ),
        ),
        (
            Buttons::Left,
            format!(
                "M {a},{b} L {c},{b} Q {d},{b} {d},{e} L {d},{f} Q {d},{g} {c},{g} L {a},{g} Z",
                a = x - 18.0,
                b = y - 17.0,
                c = x - 38.0,
                d = x - 44.0,
                e = y - 11.0,
                f = y + 11.0,
                g = y + 17.0
            ),
        ),
        (
            Buttons::Right,
            format!(
                "M {a},{b} L {c},{b} Q {d},{b} {d},{e} L {d},{f} Q {d},{g} {c},{g} L {a},{g} Z",
                a = x + 18.0,
                b = y - 17.0,
                c = x + 38.0,
                d = x + 44.0,
                e = y - 11.0,
                f = y + 11.0,
                g = y + 17.0
            ),
        ),
    ];
    for (button, path) in directions {
        if pressed(input, button) {
            let paths = svg::parse(&path);
            let mapped: Vec<Pos2> = paths
                .iter()
                .flat_map(|subpath| subpath.points.iter().map(|point| dpad(point.x, point.y)))
                .collect();
            svg::paint_points(painter, &mapped, Some(theme.active), None);
        }
    }

    let arrows = [
        (Buttons::Up, x, y - 34.0, x - 4.0, y - 28.0, x + 4.0, y - 28.0),
        (Buttons::Down, x, y + 34.0, x - 4.0, y + 28.0, x + 4.0, y + 28.0),
        (Buttons::Left, x - 34.0, y, x - 28.0, y - 4.0, x - 28.0, y + 4.0),
        (Buttons::Right, x + 34.0, y, x + 28.0, y - 4.0, x + 28.0, y + 4.0),
    ];
    for (button, ax, ay, bx, by, cx, cy) in arrows {
        let points = [
            dpad(ax, ay),
            dpad(bx, by),
            dpad(cx, cy),
        ];
        svg::fill_polygon(
            painter,
            &points,
            if pressed(input, button) { theme.active_ink } else { theme.controller_accent },
        );
    }
}

fn face_button(
    painter: &Painter,
    map: &ViewMap,
    label: &str,
    is_pressed: bool,
    x: f32,
    y: f32,
    theme: &Theme,
) {
    painter.circle_filled(
        map.p(x, y),
        map.width(17.0),
        if is_pressed { theme.active } else { theme.controller_surface },
    );
    painter.circle_stroke(
        map.p(x, y),
        map.width(17.0),
        Stroke::new(map.width(1.45), theme.controller_accent),
    );
    map.text(
        painter,
        label,
        x,
        y,
        if is_pressed { theme.active_ink } else { theme.controller_accent },
        15.0,
    );
}

#[allow(clippy::too_many_arguments)]
fn system_button(
    painter: &Painter,
    map: &ViewMap,
    center: Pos2,
    angle: f32,
    is_pressed: bool,
    menu: bool,
    theme: &Theme,
) {
    let points = svg::rounded_rect(center, 40.0, 17.0, 6.0, angle);
    let mapped: Vec<Pos2> = points.iter().map(|point| map.p(point.x, point.y)).collect();
    svg::fill_polygon(
        painter,
        &mapped,
        if is_pressed { theme.active } else { theme.controller_surface },
    );
    let mut line = mapped.clone();
    if let Some(first) = line.first().copied() {
        line.push(first);
    }
    painter.add(egui::Shape::line(
        line,
        Stroke::new(map.width(1.45), theme.controller_accent),
    ));
    let ink = if is_pressed { theme.active_ink } else { theme.controller_accent };
    if menu {
        for offset in [-4.0, 0.0, 4.0] {
            let a = rotate(Pos2::new(center.x - 6.0, center.y + offset), center, angle);
            let b = rotate(Pos2::new(center.x + 6.0, center.y + offset), center, angle);
            painter.line_segment(
                [map.p(a.x, a.y), map.p(b.x, b.y)],
                Stroke::new(map.width(1.15), ink),
            );
        }
    } else {
        for (cx, cy, w, h) in [
            (center.x - 6.0, center.y - 4.0, 7.0, 6.0),
            (center.x - 1.0, center.y - 1.0, 7.0, 6.0),
        ] {
            let corners = [
                Pos2::new(cx, cy),
                Pos2::new(cx + w, cy),
                Pos2::new(cx + w, cy + h),
                Pos2::new(cx, cy + h),
            ];
            let mapped: Vec<Pos2> = corners
                .iter()
                .map(|point| {
                    let rotated = rotate(*point, center, angle);
                    map.p(rotated.x, rotated.y)
                })
                .collect();
            let mut line = mapped.clone();
            line.push(mapped[0]);
            painter.add(egui::Shape::line(
                line,
                Stroke::new(map.width(1.15), ink),
            ));
        }
    }
}

fn rotate(point: Pos2, center: Pos2, angle_degrees: f32) -> Pos2 {
    let angle = angle_degrees.to_radians();
    let (sin, cos) = angle.sin_cos();
    let x = point.x - center.x;
    let y = point.y - center.y;
    Pos2::new(center.x + x * cos - y * sin, center.y + x * sin + y * cos)
}

#[allow(clippy::too_many_arguments)]
fn rounded(
    painter: &Painter,
    map: &ViewMap,
    center: Pos2,
    width: f32,
    height: f32,
    radius: f32,
    angle: f32,
    fill: Color32,
    stroke: Option<Color32>,
) {
    let points = svg::rounded_rect(center, width, height, radius, angle);
    let mapped: Vec<Pos2> = points.iter().map(|point| map.p(point.x, point.y)).collect();
    svg::fill_polygon(painter, &mapped, fill);
    if let Some(color) = stroke {
        let mut line = mapped.clone();
        line.push(mapped[0]);
        painter.add(egui::Shape::line(
            line,
            Stroke::new(map.width(1.55), color),
        ));
    }
}
