use crate::model::{Gamepad, Normalize};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StickPoint {
    pub x: f64,
    pub y: f64,
}

/// Raw trail used by the stick plot (90 points) and the circularity test (1800).
#[derive(Clone, Debug, Default)]
pub struct CircularitySession {
    active: bool,
    left: std::collections::VecDeque<StickPoint>,
    right: std::collections::VecDeque<StickPoint>,
}

impl CircularitySession {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn set_active(&mut self, active: bool) {
        if active != self.active {
            self.left.clear();
            self.right.clear();
        }
        self.active = active;
    }

    pub fn observe(&mut self, pad: &Gamepad) {
        if !self.active {
            return;
        }
        self.left.push_back(StickPoint {
            x: Normalize::axis(pad.lx),
            y: Normalize::axis(pad.ly),
        });
        self.right.push_back(StickPoint {
            x: Normalize::axis(pad.rx),
            y: Normalize::axis(pad.ry),
        });
        while self.left.len() > 1800 {
            self.left.pop_front();
        }
        while self.right.len() > 1800 {
            self.right.pop_front();
        }
    }

    pub fn left(&self) -> &std::collections::VecDeque<StickPoint> {
        &self.left
    }

    pub fn right(&self) -> &std::collections::VecDeque<StickPoint> {
        &self.right
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RotationCircularityResult {
    pub covered_sectors: usize,
    pub average_error_percent: Option<f64>,
    pub radii: Vec<Option<f64>>,
}

const SECTOR_COUNT: usize = 72;
const MINIMUM_RADIUS: f64 = 0.25;
const MAXIMUM_INTERPOLATION_STEP: f64 = std::f64::consts::FRAC_PI_2;

#[derive(Clone, Debug)]
struct RotationTracker {
    radii: [Option<f64>; SECTOR_COUNT],
    previous_angle: Option<f64>,
    previous_radius: Option<f64>,
}

impl Default for RotationTracker {
    fn default() -> Self {
        Self {
            radii: [None; SECTOR_COUNT],
            previous_angle: None,
            previous_radius: None,
        }
    }
}

impl RotationTracker {
    fn result(&self) -> RotationCircularityResult {
        let values: Vec<f64> = self.radii.iter().flatten().copied().collect();
        let average = if values.is_empty() {
            None
        } else {
            Some(values.iter().map(|r| (r - 1.0).abs()).sum::<f64>() / values.len() as f64 * 100.0)
        };
        RotationCircularityResult {
            covered_sectors: values.len(),
            average_error_percent: average,
            radii: self.radii.to_vec(),
        }
    }

    fn reset(&mut self) {
        self.radii = [None; SECTOR_COUNT];
        self.previous_angle = None;
        self.previous_radius = None;
    }

    fn observe(&mut self, x: f64, y: f64) {
        let radius = (x * x + y * y).sqrt();
        if radius < MINIMUM_RADIUS {
            self.previous_angle = None;
            self.previous_radius = None;
            return;
        }
        let mut angle = y.atan2(x);
        if angle < 0.0 {
            angle += std::f64::consts::TAU;
        }
        match (self.previous_angle, self.previous_radius) {
            (Some(previous_angle), Some(previous_radius)) => {
                let mut delta = angle - previous_angle;
                if delta > std::f64::consts::PI {
                    delta -= std::f64::consts::TAU;
                } else if delta < -std::f64::consts::PI {
                    delta += std::f64::consts::TAU;
                }
                if delta.abs() <= MAXIMUM_INTERPOLATION_STEP {
                    let step = std::f64::consts::PI / SECTOR_COUNT as f64;
                    let steps = ((delta.abs() / step).ceil() as usize).max(1);
                    for index in 0..=steps {
                        let t = index as f64 / steps as f64;
                        self.fill(
                            previous_angle + delta * t,
                            previous_radius + (radius - previous_radius) * t,
                        );
                    }
                } else {
                    self.fill(angle, radius);
                }
            }
            _ => self.fill(angle, radius),
        }
        self.previous_angle = Some(angle);
        self.previous_radius = Some(radius);
    }

    fn fill(&mut self, angle: f64, radius: f64) {
        let mut angle = angle % std::f64::consts::TAU;
        if angle < 0.0 {
            angle += std::f64::consts::TAU;
        }
        let sector = ((angle / std::f64::consts::TAU * SECTOR_COUNT as f64) as usize)
            .min(SECTOR_COUNT - 1);
        match self.radii[sector] {
            Some(current) if radius <= current => {}
            _ => self.radii[sector] = Some(radius),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RotationCircularitySession {
    active: bool,
    left: RotationTracker,
    right: RotationTracker,
}

impl RotationCircularitySession {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn left(&self) -> RotationCircularityResult {
        self.left.result()
    }

    pub fn right(&self) -> RotationCircularityResult {
        self.right.result()
    }

    pub fn set_active(&mut self, active: bool) {
        if active != self.active {
            self.left.reset();
            self.right.reset();
        }
        self.active = active;
    }

    pub fn observe(&mut self, pad: &Gamepad) {
        if !self.active {
            return;
        }
        self.left
            .observe(Normalize::axis(pad.lx), Normalize::axis(pad.ly));
        self.right
            .observe(Normalize::axis(pad.rx), Normalize::axis(pad.ry));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaptureSample {
    pub at: std::time::Instant,
    pub input: Gamepad,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisStatistics {
    pub mean_x: f64,
    pub mean_y: f64,
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
    pub radial_dispersion: f64,
    pub max_radius: f64,
}

#[derive(Clone, Debug, Default)]
pub struct StickCapture {
    samples: Vec<CaptureSample>,
}

impl StickCapture {
    pub fn add(&mut self, at: std::time::Instant, input: Gamepad) {
        if self.samples.len() < 3000 {
            self.samples.push(CaptureSample { at, input });
        }
    }

    pub fn samples(&self) -> &[CaptureSample] {
        &self.samples
    }

    pub fn stats(&self, left: bool) -> Option<AxisStatistics> {
        if self.samples.is_empty() {
            return None;
        }
        let xs: Vec<f64> = self
            .samples
            .iter()
            .map(|s| Normalize::axis(if left { s.input.lx } else { s.input.rx }))
            .collect();
        let ys: Vec<f64> = self
            .samples
            .iter()
            .map(|s| Normalize::axis(if left { s.input.ly } else { s.input.ry }))
            .collect();
        let mean_x = xs.iter().sum::<f64>() / xs.len() as f64;
        let mean_y = ys.iter().sum::<f64>() / ys.len() as f64;
        let dispersion = (xs
            .iter()
            .zip(&ys)
            .map(|(x, y)| (x - mean_x).powi(2) + (y - mean_y).powi(2))
            .sum::<f64>()
            / xs.len() as f64)
            .sqrt();
        let max_radius = xs
            .iter()
            .zip(&ys)
            .map(|(x, y)| (x * x + y * y).sqrt())
            .fold(0.0_f64, f64::max);
        Some(AxisStatistics {
            mean_x,
            mean_y,
            min_x: xs.iter().copied().fold(f64::INFINITY, f64::min),
            max_x: xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            min_y: ys.iter().copied().fold(f64::INFINITY, f64::min),
            max_y: ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            radial_dispersion: dispersion,
            max_radius,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circularity_is_isolated_and_bounded() {
        let mut first = CircularitySession::default();
        let mut second = CircularitySession::default();
        first.set_active(true);
        for _ in 0..1810 {
            first.observe(&Gamepad {
                lx: 32767,
                ..Default::default()
            });
            second.observe(&Gamepad {
                rx: -32768,
                ..Default::default()
            });
        }
        assert_eq!(first.left().len(), 1800);
        assert_eq!(first.right().len(), 1800);
        assert_eq!(second.left().len(), 0);

        first.set_active(false);
        first.observe(&Gamepad::default());
        assert!(first.left().is_empty() && first.right().is_empty() && !first.active());

        second.set_active(true);
        second.observe(&Gamepad {
            ry: 32767,
            ..Default::default()
        });
        assert_eq!(second.right().len(), 1);
        assert!((second.right()[0].y - 1.0).abs() < 1e-9);
        assert_eq!(first.left().len(), 0);
    }

    #[test]
    fn rotation_coverage_and_error_are_measured() {
        let mut circle = RotationCircularitySession::default();
        circle.set_active(true);
        for i in 0..=360 {
            let angle = i as f64 * std::f64::consts::PI / 180.0;
            circle.observe(&Gamepad {
                lx: (angle.cos() * i16::MAX as f64).round() as i16,
                ly: (angle.sin() * i16::MAX as f64).round() as i16,
                ..Default::default()
            });
        }
        let left = circle.left();
        assert_eq!(left.covered_sectors, 72);
        assert!(left.average_error_percent.unwrap() < 0.01);
        assert_eq!(circle.right().covered_sectors, 0);
    }

    #[test]
    fn sector_keeps_only_the_largest_radius() {
        let mut circle = RotationCircularitySession::default();
        circle.set_active(true);
        for factor in [0.8, 0.6, 0.9] {
            circle.observe(&Gamepad {
                lx: (i16::MAX as f64 * factor) as i16,
                ..Default::default()
            });
        }
        let radius = circle.left().radii[0].unwrap();
        assert!(radius > 0.89 && radius < 0.91);
    }

    #[test]
    fn interpolation_fills_sectors_between_samples() {
        let mut circle = RotationCircularitySession::default();
        circle.set_active(true);
        for degrees in (0..=360).step_by(20) {
            let angle = degrees as f64 * std::f64::consts::PI / 180.0;
            circle.observe(&Gamepad {
                lx: (angle.cos() * i16::MAX as f64).round() as i16,
                ly: (angle.sin() * i16::MAX as f64).round() as i16,
                ..Default::default()
            });
        }
        assert_eq!(circle.left().covered_sectors, 72);
    }

    #[test]
    fn stopping_clears_fill_and_error() {
        let mut circle = RotationCircularitySession::default();
        circle.set_active(true);
        circle.observe(&Gamepad {
            lx: i16::MAX,
            ..Default::default()
        });
        circle.set_active(false);
        circle.observe(&Gamepad::default());
        assert_eq!(circle.left().covered_sectors, 0);
        assert_eq!(circle.left().average_error_percent, None);
        assert!(!circle.active());
    }

    #[test]
    fn capture_metrics_are_reproducible() {
        let now = std::time::Instant::now();
        let mut capture = StickCapture::default();
        capture.add(now, Gamepad::default());
        capture.add(
            now + std::time::Duration::from_secs(1),
            Gamepad {
                lx: 32767,
                ..Default::default()
            },
        );
        let stats = capture.stats(true).unwrap();
        assert!((stats.mean_x - 0.5).abs() < 1e-9);
        assert_eq!(stats.min_x, 0.0);
        assert_eq!(stats.max_x, 1.0);
        assert!((stats.radial_dispersion - 0.5).abs() < 1e-9);
    }
}
