//! Minimal SVG-path parser for the controller artwork.
//!
//! The original WPF view uses only `M`, `L`, `C`, `Q` and `Z` commands. This
//! parser supports those plus their relative forms and `H`/`V`/`S`/`T`.

use egui::{Color32, Pos2, Shape, Stroke};

#[derive(Clone, Debug, Default)]
pub struct SubPath {
    pub points: Vec<Pos2>,
    pub closed: bool,
}

#[derive(Clone, Copy, Debug)]
enum Token {
    Command(char),
    Number(f32),
}

fn tokenize(data: &str) -> Vec<Token> {
    let bytes = data.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() || byte == b',' {
            index += 1;
            continue;
        }
        if byte.is_ascii_alphabetic() {
            tokens.push(Token::Command(byte as char));
            index += 1;
            continue;
        }
        let start = index;
        if byte == b'-' || byte == b'+' {
            index += 1;
        }
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index < bytes.len() && bytes[index] == b'.' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
        }
        if index < bytes.len() && (bytes[index] == b'e' || bytes[index] == b'E') {
            index += 1;
            if index < bytes.len() && (bytes[index] == b'-' || bytes[index] == b'+') {
                index += 1;
            }
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
        }
        if let Ok(value) = data[start..index].parse::<f32>() {
            tokens.push(Token::Number(value));
        } else {
            index += 1;
        }
    }
    tokens
}

fn flatten_cubic(
    from: Pos2,
    c1: Pos2,
    c2: Pos2,
    to: Pos2,
    out: &mut Vec<Pos2>,
    segments: usize,
) {
    for step in 1..=segments {
        let t = step as f32 / segments as f32;
        let u = 1.0 - t;
        let point = Pos2::new(
            u * u * u * from.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * to.x,
            u * u * u * from.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * to.y,
        );
        out.push(point);
    }
}

fn flatten_quad(from: Pos2, control: Pos2, to: Pos2, out: &mut Vec<Pos2>, segments: usize) {
    for step in 1..=segments {
        let t = step as f32 / segments as f32;
        let u = 1.0 - t;
        out.push(Pos2::new(
            u * u * from.x + 2.0 * u * t * control.x + t * t * to.x,
            u * u * from.y + 2.0 * u * t * control.y + t * t * to.y,
        ));
    }
}

pub fn parse(data: &str) -> Vec<SubPath> {
    let tokens = tokenize(data);
    let mut paths = Vec::new();
    let mut current = SubPath::default();
    let mut position = Pos2::ZERO;
    let mut start = Pos2::ZERO;
    let mut previous_control: Option<Pos2> = None;
    let mut command = 'M';
    let mut index = 0;

    let number = |index: &mut usize| -> Option<f32> {
        match tokens.get(*index) {
            Some(Token::Number(value)) => {
                *index += 1;
                Some(*value)
            }
            _ => None,
        }
    };
    let point = |index: &mut usize| -> Option<Pos2> {
        let x = number(index)?;
        let y = number(index)?;
        Some(Pos2::new(x, y))
    };

    while index < tokens.len() {
        if let Token::Command(next) = tokens[index] {
            command = next;
            index += 1;
            if command == 'Z' || command == 'z' {
                current.closed = true;
                if !current.points.is_empty() {
                    paths.push(std::mem::take(&mut current));
                }
                position = start;
                previous_control = None;
                continue;
            }
        }
        let relative = command.is_ascii_lowercase();
        let upper = command.to_ascii_uppercase();
        let origin = if relative { position } else { Pos2::ZERO };
        match upper {
            'M' => {
                let Some(point) = point(&mut index) else { break };
                if !current.points.is_empty() {
                    paths.push(std::mem::take(&mut current));
                }
                position = origin + point.to_vec2();
                start = position;
                current.points.push(position);
                command = if relative { 'l' } else { 'L' };
                previous_control = None;
            }
            'L' => {
                let Some(point) = point(&mut index) else { break };
                position = origin + point.to_vec2();
                current.points.push(position);
                previous_control = None;
            }
            'H' => {
                let Some(x) = number(&mut index) else { break };
                position.x = if relative { position.x + x } else { x };
                current.points.push(position);
                previous_control = None;
            }
            'V' => {
                let Some(y) = number(&mut index) else { break };
                position.y = if relative { position.y + y } else { y };
                current.points.push(position);
                previous_control = None;
            }
            'C' => {
                let Some(c1) = point(&mut index) else { break };
                let Some(c2) = point(&mut index) else { break };
                let Some(to) = point(&mut index) else { break };
                let c1 = origin + c1.to_vec2();
                let c2 = origin + c2.to_vec2();
                let to = origin + to.to_vec2();
                flatten_cubic(position, c1, c2, to, &mut current.points, 18);
                position = to;
                previous_control = Some(c2);
            }
            'S' => {
                let Some(c2) = point(&mut index) else { break };
                let Some(to) = point(&mut index) else { break };
                let c1 = previous_control
                    .map(|control| position + (position - control))
                    .unwrap_or(position);
                let c2 = origin + c2.to_vec2();
                let to = origin + to.to_vec2();
                flatten_cubic(position, c1, c2, to, &mut current.points, 18);
                position = to;
                previous_control = Some(c2);
            }
            'Q' => {
                let Some(control) = point(&mut index) else { break };
                let Some(to) = point(&mut index) else { break };
                let control = origin + control.to_vec2();
                let to = origin + to.to_vec2();
                flatten_quad(position, control, to, &mut current.points, 14);
                position = to;
                previous_control = Some(control);
            }
            'T' => {
                let Some(to) = point(&mut index) else { break };
                let control = previous_control
                    .map(|control| position + (position - control))
                    .unwrap_or(position);
                let to = origin + to.to_vec2();
                flatten_quad(position, control, to, &mut current.points, 14);
                position = to;
                previous_control = Some(control);
            }
            _ => {
                // Unsupported command: skip one token to avoid an infinite loop.
                index += 1;
            }
        }
    }
    if !current.points.is_empty() {
        paths.push(current);
    }
    paths
}

/// Sutherland-Hodgman clip against `y >= minimum`.
pub fn clip_below(points: &[Pos2], minimum: f32) -> Vec<Pos2> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for index in 0..points.len() {
        let current = points[index];
        let previous = points[(index + points.len() - 1) % points.len()];
        let current_inside = current.y >= minimum;
        let previous_inside = previous.y >= minimum;
        if current_inside != previous_inside {
            let t = (minimum - previous.y) / (current.y - previous.y);
            out.push(Pos2::new(
                previous.x + (current.x - previous.x) * t,
                minimum,
            ));
        }
        if current_inside {
            out.push(current);
        }
    }
    out
}

pub fn paint(
    painter: &egui::Painter,
    subpaths: &[SubPath],
    map: impl Fn(Pos2) -> Pos2,
    fill: Option<Color32>,
    stroke: Option<(f32, Color32)>,
) {
    for subpath in subpaths {
        let points: Vec<Pos2> = subpath.points.iter().map(|point| map(*point)).collect();
        if let Some(fill) = fill {
            if points.len() >= 3 {
                fill_polygon(painter, &points, fill);
            }
        }
        if let Some((width, color)) = stroke {
            let mut line = points.clone();
            if subpath.closed && !line.is_empty() {
                line.push(line[0]);
            }
            if line.len() >= 2 {
                painter.add(Shape::line(line, Stroke::new(width, color)));
            }
        }
    }
}

pub fn paint_points(
    painter: &egui::Painter,
    points: &[Pos2],
    fill: Option<Color32>,
    stroke: Option<(f32, Color32)>,
) {
    if let Some(fill) = fill {
        if points.len() >= 3 {
            fill_polygon(painter, points, fill);
        }
    }
    if let Some((width, color)) = stroke {
        if points.len() >= 2 {
            painter.add(Shape::line(points.to_vec(), Stroke::new(width, color)));
        }
    }
}

pub fn fill_polygon(painter: &egui::Painter, points: &[Pos2], fill: Color32) {
    let coords: Vec<f64> = points
        .iter()
        .flat_map(|point| [point.x as f64, point.y as f64])
        .collect();
    let Ok(triangles) = earcutr::earcut(&coords, &[], 2) else {
        return;
    };
    if triangles.is_empty() {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for point in points {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *point,
            uv: egui::epaint::WHITE_UV,
            color: fill,
        });
    }
    for triangle in triangles.chunks(3) {
        mesh.indices
            .extend([triangle[0] as u32, triangle[1] as u32, triangle[2] as u32]);
    }
    painter.add(Shape::mesh(mesh));
}

/// Builds a rotated rounded rectangle as a polygon (clockwise).
pub fn rounded_rect(
    center: Pos2,
    width: f32,
    height: f32,
    radius: f32,
    angle_degrees: f32,
) -> Vec<Pos2> {
    let radius = radius.min(width / 2.0).min(height / 2.0);
    let half_w = width / 2.0 - radius;
    let half_h = height / 2.0 - radius;
    let corners = [
        (half_w, half_h, 0.0),
        (-half_w, half_h, 90.0),
        (-half_w, -half_h, 180.0),
        (half_w, -half_h, 270.0),
    ];
    let angle = angle_degrees.to_radians();
    let (sin, cos) = angle.sin_cos();
    let mut points = Vec::new();
    for (cx, cy, start) in corners {
        for step in 0..=6 {
            let theta = (start + step as f32 * 15.0).to_radians();
            let x = cx + radius * theta.cos();
            let y = cy + radius * theta.sin();
            points.push(Pos2::new(
                center.x + x * cos - y * sin,
                center.y + x * sin + y * cos,
            ));
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_body_path_into_closed_subpath() {
        let paths = parse("M 0,0 L 10,0 L 10,10 Z");
        assert_eq!(paths.len(), 1);
        assert!(paths[0].closed);
        assert_eq!(paths[0].points.len(), 3);
    }

    #[test]
    fn flattens_cubic_curves() {
        let paths = parse("M 0,0 C 10,0 10,10 20,10");
        assert_eq!(paths.len(), 1);
        assert!(paths[0].points.len() > 10);
        let last = *paths[0].points.last().unwrap();
        assert!((last.x - 20.0).abs() < 0.01 && (last.y - 10.0).abs() < 0.01);
    }

    #[test]
    fn clips_a_square_to_its_lower_half() {
        let square = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(10.0, 10.0),
            Pos2::new(0.0, 10.0),
        ];
        let clipped = clip_below(&square, 5.0);
        assert_eq!(clipped.len(), 4);
        assert!(clipped.iter().all(|point| point.y >= 5.0));
    }
}
