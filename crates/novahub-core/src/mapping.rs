use std::collections::{HashMap, HashSet};

use crate::model::{Buttons, Gamepad};

/// Hat switch position. The original used the WinRT enum names as strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hat {
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
    Neutral,
}

impl Hat {
    pub fn buttons(self) -> Buttons {
        match self {
            Hat::Up => Buttons::Up,
            Hat::UpRight => Buttons::Up | Buttons::Right,
            Hat::Right => Buttons::Right,
            Hat::DownRight => Buttons::Down | Buttons::Right,
            Hat::Down => Buttons::Down,
            Hat::DownLeft => Buttons::Down | Buttons::Left,
            Hat::Left => Buttons::Left,
            Hat::UpLeft => Buttons::Up | Buttons::Left,
            Hat::Neutral => Buttons::empty(),
        }
    }
}

/// Diagnostic-only mapping. It never remaps games or writes to a device.
#[derive(Clone, Debug, Default)]
pub struct RawMapping {
    pub buttons: HashMap<Buttons, usize>,
    pub axes: HashMap<&'static str, usize>,
    pub inverted: HashSet<&'static str>,
    pub hat: Option<usize>,
}

impl RawMapping {
    pub fn convert(&self, buttons: &[bool], axes: &[f64], hats: &[Hat]) -> Gamepad {
        let mut result = Gamepad::default();
        for (button, index) in &self.buttons {
            if let Some(pressed) = buttons.get(*index) {
                if *pressed {
                    result.buttons |= *button;
                }
            }
        }
        if let Some(hat_index) = self.hat {
            if let Some(hat) = hats.get(hat_index) {
                result.buttons |= hat.buttons();
            }
        }
        let value = |name: &str| -> Option<f64> {
            let index = *self.axes.get(name)?;
            let raw = *axes.get(index)?;
            if !raw.is_finite() {
                return None;
            }
            let clamped = raw.clamp(0.0, 1.0);
            Some(if self.inverted.contains(name) {
                1.0 - clamped
            } else {
                clamped
            })
        };
        let stick = |name: &str| -> i16 {
            value(name)
                .map(Self::display_unsigned_byte_axis_f64)
                .unwrap_or(0)
        };
        result.lx = stick("LX");
        result.ly = stick("LY");
        result.rx = stick("RX");
        result.ry = stick("RY");
        result.lt = Self::display_trigger(value("LT").unwrap_or(0.0));
        result.rt = Self::display_trigger(value("RT").unwrap_or(0.0));
        result
    }

    /// C# `Math.Round(double)` rounds halfway cases to the nearest even value.
    fn round_half_even(value: f64) -> f64 {
        let floor = value.floor();
        if value - floor == 0.5 {
            if (floor as i64) % 2 == 0 {
                floor
            } else {
                floor + 1.0
            }
        } else {
            value.round()
        }
    }

    pub fn display_axis(value: f64) -> i16 {
        if !value.is_finite() {
            return 0;
        }
        let clamped = value.clamp(-1.0, 1.0);
        Self::round_half_even(clamped * if clamped < 0.0 { 32768.0 } else { 32767.0 }) as i16
    }

    pub fn display_unsigned_byte_axis_f64(normalized: f64) -> i16 {
        if !normalized.is_finite() {
            return 0;
        }
        // The original used MidpointRounding.AwayFromZero here, unlike DisplayAxis.
        let raw = (normalized.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self::display_unsigned_byte_axis(raw)
    }

    /// HID axes with an even 0..255 range have two middle samples (127 and 128).
    pub fn display_unsigned_byte_axis(raw: u8) -> i16 {
        Self::display_unsigned_byte_axis_with(raw, false)
    }

    pub fn display_unsigned_byte_axis_with(raw: u8, invert: bool) -> i16 {
        let centered = match raw {
            127 | 128 => 0.0,
            0..=126 => (raw as f64 - 127.0) / 127.0,
            _ => (raw as f64 - 128.0) / 127.0,
        };
        Self::display_axis(if invert { -centered } else { centered })
    }

    pub fn display_trigger(value: f64) -> u8 {
        if !value.is_finite() {
            return 0;
        }
        Self::round_half_even(value.clamp(0.0, 1.0) * 255.0) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_8bit_axis_accepts_both_centers() {
        assert_eq!(RawMapping::display_unsigned_byte_axis(127), 0);
        assert_eq!(RawMapping::display_unsigned_byte_axis(128), 0);
        assert_eq!(RawMapping::display_unsigned_byte_axis(0), i16::MIN);
        assert_eq!(RawMapping::display_unsigned_byte_axis(255), i16::MAX);
    }

    #[test]
    fn explicit_mapping_handles_diagonal_inversion_and_trigger() {
        let mut mapping = RawMapping::default();
        mapping.buttons.insert(Buttons::A, 1);
        mapping.axes.insert("LX", 0);
        mapping.axes.insert("LY", 1);
        mapping.axes.insert("LT", 2);
        mapping.inverted.insert("LY");
        mapping.hat = Some(0);

        let pad = mapping.convert(&[false, true], &[1.0, 0.0, 0.5], &[Hat::UpRight]);
        assert_eq!(
            pad.buttons,
            Buttons::A | Buttons::Up | Buttons::Right
        );
        assert_eq!(pad.lx, 32767);
        assert_eq!(pad.ly, 32767);
        assert_eq!(pad.lt, 128);
    }

    #[test]
    fn missing_indexes_do_not_reuse_entries() {
        let mapping = RawMapping::default();
        let pad = mapping.convert(&[], &[], &[]);
        assert_eq!(pad.buttons, Buttons::empty());
        assert_eq!(pad.lx, 0);
    }

    #[test]
    fn non_finite_input_does_not_contaminate_drawing() {
        let mut mapping = RawMapping::default();
        mapping.axes.insert("LX", 0);
        let pad = mapping.convert(&[], &[f64::NAN], &[]);
        assert_eq!(pad.lx, 0);
    }
}
