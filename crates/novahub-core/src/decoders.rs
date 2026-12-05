use crate::battery::BatteryLevel;
use crate::mapping::RawMapping;
use crate::model::{Buttons, Gamepad};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchInputReading {
    pub input: Gamepad,
    pub battery: BatteryLevel,
    pub raw_battery_level: u8,
}

/// Decodes the standard full input report 0x30 used by Switch Pro-compatible controllers.
pub struct SwitchInputDecoder;

impl SwitchInputDecoder {
    pub fn try_decode(report: &[u8]) -> Option<SwitchInputReading> {
        if report.len() < 12 || report[0] != 0x30 {
            return None;
        }

        let right = report[3];
        let shared = report[4];
        let left = report[5];
        let mut buttons = Buttons::empty();
        // Preserve physical positions in the Xbox-style drawing.
        if right & 0x04 != 0 {
            buttons |= Buttons::A; // Switch B, bottom
        }
        if right & 0x08 != 0 {
            buttons |= Buttons::B; // Switch A, right
        }
        if right & 0x01 != 0 {
            buttons |= Buttons::X; // Switch Y, left
        }
        if right & 0x02 != 0 {
            buttons |= Buttons::Y; // Switch X, top
        }
        if right & 0x40 != 0 {
            buttons |= Buttons::RB;
        }
        if left & 0x40 != 0 {
            buttons |= Buttons::LB;
        }
        if shared & 0x01 != 0 {
            buttons |= Buttons::View;
        }
        if shared & 0x02 != 0 {
            buttons |= Buttons::Menu;
        }
        if shared & 0x04 != 0 {
            buttons |= Buttons::RS;
        }
        if shared & 0x08 != 0 {
            buttons |= Buttons::LS;
        }
        if left & 0x01 != 0 {
            buttons |= Buttons::Down;
        }
        if left & 0x02 != 0 {
            buttons |= Buttons::Up;
        }
        if left & 0x04 != 0 {
            buttons |= Buttons::Right;
        }
        if left & 0x08 != 0 {
            buttons |= Buttons::Left;
        }

        fn axis(low: u8, packed: u8, high_nibble: bool) -> i32 {
            if high_nibble {
                ((packed >> 4) as i32) | ((low as i32) << 4)
            } else {
                (low as i32) | (((packed & 0x0F) as i32) << 8)
            }
        }

        fn display(raw: i32, invert: bool) -> i16 {
            let raw = raw.clamp(0, 4095);
            let centered = match raw {
                2047 | 2048 => 0.0,
                0..=2046 => (raw as f64 - 2047.0) / 2047.0,
                _ => (raw as f64 - 2048.0) / 2047.0,
            };
            RawMapping::display_axis(if invert { -centered } else { centered })
        }

        let raw_battery = (report[2] >> 4) & 0x0F;
        let battery = match raw_battery {
            0 => BatteryLevel::Empty,
            1..=4 => BatteryLevel::Low,
            6 => BatteryLevel::Medium,
            _ => BatteryLevel::Full,
        };

        let input = Gamepad {
            buttons,
            lt: if left & 0x80 != 0 { 255 } else { 0 },
            rt: if right & 0x80 != 0 { 255 } else { 0 },
            lx: display(axis(report[6], report[7], false), false),
            ly: display(axis(report[8], report[7], true), false),
            rx: display(axis(report[9], report[10], false), false),
            ry: display(axis(report[11], report[10], true), false),
        };

        Some(SwitchInputReading {
            input,
            battery,
            raw_battery_level: raw_battery,
        })
    }
}

pub struct Ds4InputDecoder;

impl Ds4InputDecoder {
    pub fn try_decode(report: &[u8]) -> Option<Gamepad> {
        if report.len() < 12 || report[0] != 17 {
            return None;
        }
        let b = report[7];
        let b2 = report[8];
        let mut buttons = Buttons::empty();
        if b & 0x20 != 0 {
            buttons |= Buttons::A;
        }
        if b & 0x40 != 0 {
            buttons |= Buttons::B;
        }
        if b & 0x10 != 0 {
            buttons |= Buttons::X;
        }
        if b & 0x80 != 0 {
            buttons |= Buttons::Y;
        }
        if b2 & 0x01 != 0 {
            buttons |= Buttons::LB;
        }
        if b2 & 0x02 != 0 {
            buttons |= Buttons::RB;
        }
        if b2 & 0x10 != 0 {
            buttons |= Buttons::View;
        }
        if b2 & 0x20 != 0 {
            buttons |= Buttons::Menu;
        }
        if b2 & 0x40 != 0 {
            buttons |= Buttons::LS;
        }
        if b2 & 0x80 != 0 {
            buttons |= Buttons::RS;
        }
        buttons |= match b & 0x0F {
            0 => Buttons::Up,
            1 => Buttons::Up | Buttons::Right,
            2 => Buttons::Right,
            3 => Buttons::Down | Buttons::Right,
            4 => Buttons::Down,
            5 => Buttons::Down | Buttons::Left,
            6 => Buttons::Left,
            7 => Buttons::Up | Buttons::Left,
            _ => Buttons::empty(),
        };

        Some(Gamepad {
            buttons,
            lx: RawMapping::display_unsigned_byte_axis(report[3]),
            ly: RawMapping::display_unsigned_byte_axis_with(report[4], true),
            rx: RawMapping::display_unsigned_byte_axis(report[5]),
            ry: RawMapping::display_unsigned_byte_axis_with(report[6], true),
            lt: report[10],
            rt: report[11],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_report_maps_battery_buttons_triggers_and_sticks() {
        let mut report = [0u8; 49];
        report[0] = 0x30;
        report[2] = 0x40;
        report[3] = 0x04 | 0x40 | 0x80;
        report[4] = 0x01 | 0x08;
        report[5] = 0x02 | 0x04 | 0x40 | 0x80;
        report[6] = 0x00;
        report[7] = 0x08;
        report[8] = 0x80;
        report[9] = 0xFF;
        report[10] = 0x0F;
        report[11] = 0x00;

        let reading = SwitchInputDecoder::try_decode(&report).expect("decodes");
        assert_eq!(reading.battery, BatteryLevel::Low);
        assert_eq!(reading.raw_battery_level, 4);
        assert_eq!(reading.input.lx, 0);
        assert_eq!(reading.input.ly, 0);
        assert_eq!(reading.input.rx, i16::MAX);
        assert_eq!(reading.input.ry, i16::MIN);
        assert_eq!(reading.input.lt, 255);
        assert_eq!(reading.input.rt, 255);
        for button in [
            Buttons::A,
            Buttons::LB,
            Buttons::RB,
            Buttons::LS,
            Buttons::View,
            Buttons::Up,
            Buttons::Right,
        ] {
            assert!(reading.input.buttons.contains(button), "missing {button:?}");
        }
    }

    #[test]
    fn ds4_report_maps_buttons_axes_and_triggers() {
        let mut report = [0u8; 78];
        report[0] = 0x11;
        report[3] = 128;
        report[4] = 128;
        report[5] = 255;
        report[6] = 0;
        report[7] = 0x20 | 0x01;
        report[8] = 0x01 | 0x20 | 0x80;
        report[10] = 64;
        report[11] = 192;

        let pad = Ds4InputDecoder::try_decode(&report).expect("decodes");
        assert_eq!(pad.lx, 0);
        assert_eq!(pad.ly, 0);
        assert_eq!(pad.rx, i16::MAX);
        assert_eq!(pad.ry, i16::MAX);
        assert_eq!(pad.lt, 64);
        assert_eq!(pad.rt, 192);
        for button in [
            Buttons::A,
            Buttons::Up,
            Buttons::Right,
            Buttons::LB,
            Buttons::Menu,
            Buttons::RS,
        ] {
            assert!(pad.buttons.contains(button), "missing {button:?}");
        }
    }
}
