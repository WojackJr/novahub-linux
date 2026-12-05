use bitflags::bitflags;

bitflags! {
    /// XInput-compatible button mask, preserved bit-for-bit from the original.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Buttons: u16 {
        const Up = 1;
        const Down = 2;
        const Left = 4;
        const Right = 8;
        const Menu = 16;
        const View = 32;
        const LS = 64;
        const RS = 128;
        const LB = 256;
        const RB = 512;
        const A = 4096;
        const B = 8192;
        const X = 16384;
        const Y = 32768;
    }
}

impl Buttons {
    /// ABXY swap used by the "Switch ABXY Layout" combination.
    pub fn swap_abxy(self) -> Self {
        let mut out = self - Self::A - Self::B - Self::X - Self::Y;
        if self.contains(Self::A) {
            out |= Self::B;
        }
        if self.contains(Self::B) {
            out |= Self::A;
        }
        if self.contains(Self::X) {
            out |= Self::Y;
        }
        if self.contains(Self::Y) {
            out |= Self::X;
        }
        out
    }
}

/// One controller sample in the same layout used by `XINPUT_GAMEPAD`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gamepad {
    pub buttons: Buttons,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    pub packet: u32,
    pub gamepad: Gamepad,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BatteryRaw {
    pub kind: u8,
    pub level: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motors {
    pub left: u16,
    pub right: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub kind: u8,
    pub subtype: u8,
    pub flags: u16,
    pub gamepad: Gamepad,
    pub vibration: Motors,
}

pub struct Normalize;

impl Normalize {
    /// Signed 16-bit axis to -1.0..=1.0, without the asymmetry bug of `v / 32767`.
    pub fn axis(value: i16) -> f64 {
        if value < 0 {
            value as f64 / 32768.0
        } else {
            value as f64 / 32767.0
        }
    }

    pub fn trigger(value: u8) -> f64 {
        value as f64 / 255.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extremes_and_center_are_symmetric() {
        assert_eq!(Normalize::axis(i16::MIN), -1.0);
        assert_eq!(Normalize::axis(i16::MAX), 1.0);
        assert_eq!(Normalize::axis(0), 0.0);
        assert_eq!(Normalize::trigger(255), 1.0);
        assert_eq!(Normalize::trigger(0), 0.0);
    }

    #[test]
    fn abxy_swap_is_involutive() {
        let b = Buttons::A | Buttons::X;
        assert_eq!(b.swap_abxy().swap_abxy(), b);
        assert_eq!(b.swap_abxy(), Buttons::B | Buttons::Y);
    }
}
