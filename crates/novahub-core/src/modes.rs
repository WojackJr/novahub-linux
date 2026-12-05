use crate::mapping::RawMapping;
use crate::model::Buttons;
use crate::transport::PhysicalConnection;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NovaLiteProtocolMode {
    Unknown,
    XInput,
    AndroidHid,
    DualShock4,
    Switch,
}

pub struct ControllerModes;

impl ControllerModes {
    pub fn identify(vendor_id: u16, product_id: u16) -> NovaLiteProtocolMode {
        match (vendor_id, product_id) {
            (0x3537, 0x1040) => NovaLiteProtocolMode::XInput,
            (0x3537, 0x1041) => NovaLiteProtocolMode::AndroidHid,
            (0x054C, 0x09CC) => NovaLiteProtocolMode::DualShock4,
            (0x057E, 0x2009) => NovaLiteProtocolMode::Switch,
            _ => NovaLiteProtocolMode::Unknown,
        }
    }

    pub fn display_name(
        vendor_id: u16,
        product_id: u16,
        connection: PhysicalConnection,
    ) -> Option<&'static str> {
        match Self::identify(vendor_id, product_id) {
            NovaLiteProtocolMode::XInput => Some(match connection {
                PhysicalConnection::Dongle24Ghz => "GameSir Nova Lite • Dongle 2,4 GHz",
                PhysicalConnection::UsbCable => "GameSir Nova Lite • Cabo USB",
                _ => "GameSir Nova Lite • USB não identificado",
            }),
            NovaLiteProtocolMode::AndroidHid => Some("GameSir Nova Lite • Android"),
            NovaLiteProtocolMode::DualShock4 => Some("GameSir Nova Lite • DualShock"),
            NovaLiteProtocolMode::Switch => Some("GameSir Nova Lite • Switch"),
            NovaLiteProtocolMode::Unknown => None,
        }
    }
}

pub struct ControllerProfiles;

impl ControllerProfiles {
    pub fn is_nova_lite_switch_mode(vendor_id: u16, product_id: u16) -> bool {
        ControllerModes::identify(vendor_id, product_id) == NovaLiteProtocolMode::Switch
    }

    pub fn create(
        vendor_id: u16,
        product_id: u16,
        button_count: usize,
        axis_count: usize,
        switch_count: usize,
    ) -> Option<RawMapping> {
        // GameSir Nova Lite in Bluetooth/Android mode, observed as 3537:1041:
        // 16 HID buttons, four stick axes, two triggers and one hat switch.
        if vendor_id != 0x3537
            || product_id != 0x1041
            || button_count < 10
            || axis_count < 6
            || switch_count < 1
        {
            return None;
        }

        let mut mapping = RawMapping::default();
        for (button, index) in [
            (Buttons::A, 0),
            (Buttons::B, 1),
            (Buttons::X, 3),
            (Buttons::Y, 4),
            (Buttons::LB, 6),
            (Buttons::RB, 7),
            (Buttons::View, 10),
            (Buttons::Menu, 11),
            (Buttons::LS, 13),
            (Buttons::RS, 14),
        ] {
            mapping.buttons.insert(button, index);
        }
        for (axis, index) in [
            ("LX", 0),
            ("LY", 1),
            ("RX", 2),
            ("RY", 3),
            ("LT", 5),
            ("RT", 4),
        ] {
            mapping.axes.insert(axis, index);
        }
        mapping.inverted.insert("LY");
        mapping.inverted.insert("RY");
        mapping.hat = Some(0);
        Some(mapping)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapping::Hat;

    #[test]
    fn modes_are_identified_explicitly() {
        assert_eq!(
            ControllerModes::identify(0x3537, 0x1040),
            NovaLiteProtocolMode::XInput
        );
        assert_eq!(
            ControllerModes::identify(0x3537, 0x1041),
            NovaLiteProtocolMode::AndroidHid
        );
        assert_eq!(
            ControllerModes::identify(0x054C, 0x09CC),
            NovaLiteProtocolMode::DualShock4
        );
        assert_eq!(
            ControllerModes::identify(0x057E, 0x2009),
            NovaLiteProtocolMode::Switch
        );
        assert_eq!(
            ControllerModes::display_name(0x3537, 0x1040, PhysicalConnection::Dongle24Ghz),
            Some("GameSir Nova Lite • Dongle 2,4 GHz")
        );
        assert_eq!(
            ControllerModes::display_name(0x054C, 0x09CC, PhysicalConnection::Bluetooth),
            Some("GameSir Nova Lite • DualShock")
        );
        assert_eq!(
            ControllerModes::display_name(0x3537, 0x1040, PhysicalConnection::UsbUnresolved),
            Some("GameSir Nova Lite • USB não identificado")
        );
    }

    #[test]
    fn bluetooth_profile_maps_the_expected_controls() {
        let profile = ControllerProfiles::create(0x3537, 0x1041, 16, 6, 1).expect("profile");
        let mut buttons = [false; 16];
        for index in [0usize, 6, 10, 13] {
            buttons[index] = true;
        }
        let pad = profile.convert(&buttons, &[0.5, 0.0, 0.75, 1.0, 1.0, 0.5], &[Hat::DownLeft]);
        for button in [
            Buttons::A,
            Buttons::LB,
            Buttons::View,
            Buttons::LS,
            Buttons::Down,
            Buttons::Left,
        ] {
            assert!(pad.buttons.contains(button), "missing {button:?}");
        }
        assert_eq!(pad.ly, 32767);
        assert_eq!(pad.ry, -32768);
        assert_eq!(pad.lt, 128);
        assert_eq!(pad.rt, 255);
    }

    #[test]
    fn bluetooth_profile_is_not_applied_to_other_pids() {
        assert!(ControllerProfiles::create(0x3537, 0x1040, 16, 6, 1).is_none());
        assert!(ControllerProfiles::is_nova_lite_switch_mode(0x057E, 0x2009));
        assert!(!ControllerProfiles::is_nova_lite_switch_mode(0x3537, 0x1041));
    }
}
