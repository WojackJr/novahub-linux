//! Linux controller backend: gilrs (evdev) for input and force feedback,
//! sysfs for identity and transport.

use std::path::Path;
use std::time::{Duration, Instant};

use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, GamepadId, Gilrs, LinuxGamepadExt, PowerInfo};
use novahub_core::battery::BatteryLevel;
use novahub_core::mapping::RawMapping;
use novahub_core::model::{BatteryRaw, Buttons, Capabilities, Gamepad, InputState, Motors};
use novahub_core::modes::{ControllerModes, NovaLiteProtocolMode};
use novahub_core::monitor::ControllerApi;
use novahub_core::transport::PhysicalConnection;

use crate::hid_input::{input_mode, HidBackend};
use crate::hidraw::Bus;

pub const SLOT_COUNT: usize = 4;

#[derive(Clone, Debug)]
pub struct SlotDevice {
    pub slot: u32,
    pub name: String,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub mode: NovaLiteProtocolMode,
    pub transport: PhysicalConnection,
    pub force_feedback: bool,
    pub bus: Bus,
}

pub struct LinuxControllerApi {
    gilrs: Gilrs,
    slots: [Option<GamepadId>; SLOT_COUNT],
    effects: [Option<Effect>; SLOT_COUNT],
    hid: Vec<HidBackend>,
    hid_slots: [Option<usize>; SLOT_COUNT],
    /// evdev slots that describe the same physical device as a hidraw backend.
    duplicates: [bool; SLOT_COUNT],
    last_hid_scan: Instant,
}

impl LinuxControllerApi {
    pub fn new() -> Result<Self, String> {
        let gilrs = Gilrs::new().map_err(|error| format!("gilrs: {error}"))?;
        Ok(Self {
            gilrs,
            slots: [None; SLOT_COUNT],
            effects: Default::default(),
            hid: Vec::new(),
            hid_slots: [None; SLOT_COUNT],
            duplicates: [false; SLOT_COUNT],
            last_hid_scan: Instant::now() - Duration::from_secs(10),
        })
    }

    /// Reconciles gilrs gamepad ids with the four XInput-style slots.
    fn refresh_slots(&mut self) {
        while self.gilrs.next_event().is_some() {}
        let connected: Vec<GamepadId> = self
            .gilrs
            .gamepads()
            .filter(|(_, pad)| pad.is_connected())
            .map(|(id, _)| id)
            .collect();
        for slot in &mut self.slots {
            if let Some(id) = slot {
                if !connected.contains(id) {
                    *slot = None;
                }
            }
        }
        for id in connected {
            if self.slots.iter().flatten().any(|assigned| *assigned == id) {
                continue;
            }
            if let Some(free) = self.slots.iter_mut().find(|slot| slot.is_none()) {
                *free = Some(id);
            }
        }
    }

    fn refresh_hid(&mut self) {
        let interfaces = crate::hidraw::scan();
        let mut candidates: Vec<(crate::hidraw::HidInterface, NovaLiteProtocolMode)> = interfaces
            .into_iter()
            .filter_map(|interface| input_mode(&interface).map(|mode| (interface, mode)))
            .collect();
        // Keep only interfaces that still exist.
        self.hid.retain(|backend| {
            candidates
                .iter()
                .any(|(interface, _)| interface.devnode == backend.devnode)
        });
        // Open new ones; `candidates` is drained so each node opens once.
        while let Some((interface, mode)) = candidates.pop() {
            if self
                .hid
                .iter()
                .any(|backend| backend.devnode == interface.devnode)
            {
                continue;
            }
            if let Some(backend) = HidBackend::open(&interface, mode) {
                self.hid.push(backend);
            }
        }
        // The Switch/DS4 emulation exposes both a hidraw node and one or more
        // evdev gamepads for the same USB device. Keep the hidraw data (it
        // carries the battery) and hide the evdev duplicates.
        let mut slot_ports: [Option<String>; SLOT_COUNT] = Default::default();
        for slot in 0..SLOT_COUNT {
            if let Some(id) = self.slots[slot] {
                slot_ports[slot] = usb_port_of_event(self.gilrs.gamepad(id).devpath());
            }
        }
        self.duplicates = [false; SLOT_COUNT];
        for slot in 0..SLOT_COUNT {
            if let Some(port) = &slot_ports[slot] {
                self.duplicates[slot] = self
                    .hid
                    .iter()
                    .any(|backend| backend.usb_port.as_ref() == Some(port));
            }
        }
        self.hid_slots = [None; SLOT_COUNT];
        for index in 0..self.hid.len() {
            let port = self.hid[index].usb_port.clone();
            let target = (0..SLOT_COUNT)
                .find(|slot| {
                    self.hid_slots[*slot].is_none()
                        && self.duplicates[*slot]
                        && port.is_some()
                        && slot_ports[*slot] == port
                })
                .or_else(|| {
                    (0..SLOT_COUNT).find(|slot| {
                        self.hid_slots[*slot].is_none()
                            && !self.duplicates[*slot]
                            && self.slots[*slot].is_none()
                    })
                });
            if let Some(slot) = target {
                self.hid_slots[slot] = Some(index);
            }
        }
    }

    fn refresh_hid_if_due(&mut self, force: bool) {
        let now = Instant::now();
        if force || now.duration_since(self.last_hid_scan) >= Duration::from_secs(2) {
            self.last_hid_scan = now;
            self.refresh_hid();
        }
    }

    pub fn devices(&mut self) -> Vec<SlotDevice> {
        self.refresh_slots();
        self.refresh_hid_if_due(true);
        // The 2.4 GHz receiver advertises itself as "2.4G XBOX 360 For Windows".
        // A cable connection uses the same XInput VID/PID, so the HID product
        // string is the only local evidence that separates the two.
        let hid = crate::hidraw::scan();
        let mut out = Vec::new();
        for slot in 0..SLOT_COUNT {
            if self.hid_slots[slot].is_some() || self.duplicates[slot] {
                continue;
            }
            let Some(id) = self.slots[slot] else {
                continue;
            };
            let pad = self.gilrs.gamepad(id);
            let vendor_id = pad.vendor_id();
            let product_id = pad.product_id();
            let mode = match (vendor_id, product_id) {
                (Some(vendor), Some(product)) => ControllerModes::identify(vendor, product),
                _ => NovaLiteProtocolMode::Unknown,
            };
            let bus = bus_of_event(pad.devpath());
            let transport = match bus {
                Bus::Bluetooth => PhysicalConnection::Bluetooth,
                Bus::Usb => {
                    let wireless = vendor_id.zip(product_id).is_some_and(|(vendor, product)| {
                        hid.iter().any(|interface| {
                            interface.vendor_id == vendor
                                && interface.product_id == product
                                && is_wireless_receiver(&interface.name)
                        })
                    });
                    if wireless {
                        PhysicalConnection::Dongle24Ghz
                    } else {
                        PhysicalConnection::UsbCable
                    }
                }
                _ => PhysicalConnection::Unknown,
            };
            out.push(SlotDevice {
                slot: slot as u32,
                name: pad.name().to_string(),
                vendor_id,
                product_id,
                mode,
                transport,
                force_feedback: pad.is_ff_supported(),
                bus,
            });
        }
        for slot in 0..SLOT_COUNT {
            let Some(index) = self.hid_slots[slot] else {
                continue;
            };
            let Some(backend) = self.hid.get(index) else {
                continue;
            };
            let transport = match backend.bus {
                Bus::Bluetooth => PhysicalConnection::Bluetooth,
                Bus::Usb => {
                    if is_wireless_receiver(&backend.name)
                        || is_emulated_wireless(
                            backend.vendor_id,
                            backend.product_id,
                            backend.usb_manufacturer.as_deref(),
                        )
                    {
                        PhysicalConnection::Dongle24Ghz
                    } else {
                        PhysicalConnection::UsbCable
                    }
                }
                _ => PhysicalConnection::Unknown,
            };
            out.push(SlotDevice {
                slot: slot as u32,
                name: backend.name.clone(),
                vendor_id: Some(backend.vendor_id),
                product_id: Some(backend.product_id),
                mode: backend.mode,
                transport,
                force_feedback: false,
                bus: backend.bus,
            });
        }
        out.sort_by_key(|device| device.slot);
        out
    }

    pub fn device_name(&mut self, slot: u32) -> Option<String> {
        self.refresh_slots();
        self.refresh_hid_if_due(false);
        if let Some(index) = self.hid_slots.get(slot as usize).copied().flatten() {
            return self.hid.get(index).map(|backend| backend.name.clone());
        }
        if self.duplicates.get(slot as usize).copied().unwrap_or(false) {
            return None;
        }
        if let Some(id) = self.slots.get(slot as usize).copied().flatten() {
            return Some(self.gilrs.gamepad(id).name().to_string());
        }
        None
    }

    fn stop_effect(&mut self, slot: usize) {
        if let Some(effect) = self.effects[slot].take() {
            let _ = effect.stop();
        }
    }

    fn play_effect(&mut self, slot: usize, left: u16, right: u16) -> bool {
        let Some(id) = self.slots[slot] else {
            return false;
        };
        let pad = self.gilrs.gamepad(id);
        if !pad.is_ff_supported() {
            return false;
        }
        self.stop_effect(slot);
        let mut builder = EffectBuilder::new();
        builder.add_effect(BaseEffect {
            kind: BaseEffectType::Strong { magnitude: left },
            scheduling: Replay {
                play_for: Ticks::from_ms(60_000),
                ..Default::default()
            },
            envelope: Default::default(),
        });
        builder.add_effect(BaseEffect {
            kind: BaseEffectType::Weak { magnitude: right },
            scheduling: Replay {
                play_for: Ticks::from_ms(60_000),
                ..Default::default()
            },
            envelope: Default::default(),
        });
        builder.gamepads(&[id]);
        match builder.finish(&mut self.gilrs) {
            Ok(effect) => {
                if effect.play().is_err() {
                    return false;
                }
                self.effects[slot] = Some(effect);
                true
            }
            Err(_) => false,
        }
    }
}

impl ControllerApi for LinuxControllerApi {
    fn read(&mut self, slot: u32) -> (u32, Option<InputState>) {
        self.refresh_slots();
        self.refresh_hid_if_due(false);
        if let Some(index) = self.hid_slots.get(slot as usize).copied().flatten() {
            if let Some(backend) = self.hid.get_mut(index) {
                return (0, backend.pump());
            }
        }
        let Some(id) = self.slots.get(slot as usize).copied().flatten() else {
            return (novahub_core::battery::BatteryDecoder::XINPUT_DISCONNECTED, None);
        };
        if self.duplicates.get(slot as usize).copied().unwrap_or(false) {
            return (novahub_core::battery::BatteryDecoder::XINPUT_DISCONNECTED, None);
        }
        let pad = self.gilrs.gamepad(id);
        if !pad.is_connected() {
            return (novahub_core::battery::BatteryDecoder::XINPUT_DISCONNECTED, None);
        }
        let mut buttons = Buttons::empty();
        // Some GameSir pads report the west/north face buttons swapped in
        // XInput mode, so X and Y end up exchanged in Linux.
        let gamesir = pad.vendor_id() == Some(0x3537);
        for (button, flag) in [
            (Button::South, Buttons::A),
            (Button::East, Buttons::B),
            (Button::West, Buttons::X),
            (Button::North, Buttons::Y),
            (Button::LeftTrigger, Buttons::LB),
            (Button::RightTrigger, Buttons::RB),
            (Button::Select, Buttons::View),
            (Button::Start, Buttons::Menu),
            (Button::LeftThumb, Buttons::LS),
            (Button::RightThumb, Buttons::RS),
            (Button::DPadUp, Buttons::Up),
            (Button::DPadDown, Buttons::Down),
            (Button::DPadLeft, Buttons::Left),
            (Button::DPadRight, Buttons::Right),
        ] {
            let button = if gamesir {
                match button {
                    Button::West => Button::North,
                    Button::North => Button::West,
                    other => other,
                }
            } else {
                button
            };
            if pad.is_pressed(button) {
                buttons |= flag;
            }
        }
        let trigger = |axis: Axis| RawMapping::display_trigger(pad.value(axis) as f64);
        // GameSir pads report the vertical stick axes with the opposite sign
        // to the XInput convention used by the UI, so flip only Y.
        let (x_sign, y_sign) = if gamesir { (1.0, 1.0) } else { (1.0, -1.0) };
        let stick = |axis: Axis, sign: f64| {
            RawMapping::display_axis(sign * pad.value(axis) as f64)
        };
        let pad_state = Gamepad {
            buttons,
            lx: stick(Axis::LeftStickX, x_sign),
            ly: stick(Axis::LeftStickY, y_sign),
            rx: stick(Axis::RightStickX, x_sign),
            ry: stick(Axis::RightStickY, y_sign),
            lt: trigger(Axis::LeftZ),
            rt: trigger(Axis::RightZ),
        };
        (0, Some(InputState { packet: 0, gamepad: pad_state }))
    }

    fn battery(&mut self, slot: u32) -> (u32, BatteryRaw) {
        self.refresh_slots();
        self.refresh_hid_if_due(false);
        if let Some(index) = self.hid_slots.get(slot as usize).copied().flatten() {
            if let Some(backend) = self.hid.get(index) {
                return (0, backend.battery);
            }
        }
        let Some(id) = self.slots.get(slot as usize).copied().flatten() else {
            return (novahub_core::battery::BatteryDecoder::XINPUT_DISCONNECTED, BatteryRaw::default());
        };
        if self.duplicates.get(slot as usize).copied().unwrap_or(false) {
            return (0, BatteryRaw::default());
        }
        let pad = self.gilrs.gamepad(id);
        match pad.power_info() {
            PowerInfo::Wired => (0, BatteryRaw { kind: 1, level: 255 }),
            PowerInfo::Discharging(percent) | PowerInfo::Charging(percent) => {
                (0, BatteryRaw { kind: 3, level: category(percent) })
            }
            PowerInfo::Charged => (0, BatteryRaw { kind: 3, level: BatteryLevel::Full as u8 }),
            PowerInfo::Unknown => (0, BatteryRaw { kind: 2, level: 255 }),
        }
    }

    fn capabilities(&mut self, slot: u32) -> (u32, Capabilities) {
        self.refresh_slots();
        self.refresh_hid_if_due(false);
        if self.hid_slots.get(slot as usize).copied().flatten().is_some() {
            return (
                0,
                Capabilities {
                    kind: 1,
                    subtype: 1,
                    flags: 0,
                    gamepad: Gamepad::default(),
                    vibration: Motors::default(),
                },
            );
        }
        let Some(id) = self.slots.get(slot as usize).copied().flatten() else {
            return (novahub_core::battery::BatteryDecoder::XINPUT_DISCONNECTED, Capabilities::default());
        };
        if self.duplicates.get(slot as usize).copied().unwrap_or(false) {
            return (0, Capabilities::default());
        }
        let pad = self.gilrs.gamepad(id);
        let vibration = if pad.is_ff_supported() {
            Motors { left: u16::MAX, right: u16::MAX }
        } else {
            Motors::default()
        };
        (
            0,
            Capabilities {
                kind: 1,
                subtype: 1,
                flags: if pad.is_ff_supported() { 0x0001 } else { 0 },
                gamepad: Gamepad::default(),
                vibration,
            },
        )
    }

    fn vibrate(&mut self, slot: u32, left: u16, right: u16) -> u32 {
        if slot as usize >= SLOT_COUNT {
            return novahub_core::battery::BatteryDecoder::XINPUT_DISCONNECTED;
        }
        self.refresh_slots();
        if self.slots[slot as usize].is_none() {
            if self.hid_slots[slot as usize].is_some() {
                return 1;
            }
            return novahub_core::battery::BatteryDecoder::XINPUT_DISCONNECTED;
        }
        if left == 0 && right == 0 {
            self.stop_effect(slot as usize);
            return 0;
        }
        if self.play_effect(slot as usize, left, right) {
            0
        } else {
            1
        }
    }
}

impl Drop for LinuxControllerApi {
    fn drop(&mut self) {
        for slot in 0..SLOT_COUNT {
            self.stop_effect(slot);
        }
    }
}

fn category(percent: u8) -> u8 {
    match percent {
        0..=10 => BatteryLevel::Empty as u8,
        11..=35 => BatteryLevel::Low as u8,
        36..=75 => BatteryLevel::Medium as u8,
        _ => BatteryLevel::Full as u8,
    }
}

fn is_wireless_receiver(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    name.contains("2.4G") || name.contains("DONGLE") || name.contains("RECEIVER")
}

/// A Pro Controller or DS4 emulated over USB by a third-party receiver is
/// really a 2.4 GHz dongle, even though the bus itself is USB.
fn is_emulated_wireless(vendor_id: u16, product_id: u16, manufacturer: Option<&str>) -> bool {
    let Some(manufacturer) = manufacturer else {
        return false;
    };
    match (vendor_id, product_id) {
        (0x057E, 0x2009) => !manufacturer.eq_ignore_ascii_case("Nintendo"),
        (0x054C, 0x09CC) => !manufacturer.eq_ignore_ascii_case("Sony"),
        _ => false,
    }
}

/// USB port path of a `/dev/input/eventX` node, used to match it with the
/// hidraw interface of the same physical device.
fn usb_port_of_event(devpath: &Path) -> Option<String> {
    let name = devpath.file_name()?.to_str()?;
    let sys = std::fs::canonicalize(format!("/sys/class/input/{name}/device")).ok()?;
    crate::hidraw::usb_port_of(&sys)
}

/// Reads the bus byte from `/sys/class/input/eventX/device/uevent`.
pub fn bus_of_event(devpath: &Path) -> Bus {
    let Some(name) = devpath.file_name().and_then(|name| name.to_str()) else {
        return Bus::Unknown;
    };
    let uevent = std::fs::read_to_string(format!("/sys/class/input/{name}/device/uevent"))
        .unwrap_or_default();
    let bus = uevent
        .lines()
        .find_map(|line| line.strip_prefix("PRODUCT="))
        .and_then(|value| value.split('/').next())
        .and_then(|value| u32::from_str_radix(value, 16).ok());
    match bus {
        Some(0x03) => Bus::Usb,
        Some(0x05) => Bus::Bluetooth,
        _ => Bus::Unknown,
    }
}

/// Enumerates controllers without holding a long-lived gilrs instance.
/// Used by the GUI to refresh slot names and transports every couple of seconds.
pub fn scan_devices() -> Vec<SlotDevice> {
    match LinuxControllerApi::new() {
        Ok(mut api) => api.devices(),
        Err(_) => Vec::new(),
    }
}

/// Convenience wrapper for probes that need a bounded sampling window.
pub struct Sampler {
    pub api: LinuxControllerApi,
    pub started: Instant,
    pub duration: Duration,
}

impl Sampler {
    pub fn new(duration: Duration) -> Result<Self, String> {
        Ok(Self {
            api: LinuxControllerApi::new()?,
            started: Instant::now(),
            duration,
        })
    }

    pub fn finished(&self) -> bool {
        self.started.elapsed() >= self.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_categories_match_the_original_four_levels() {
        assert_eq!(category(0), BatteryLevel::Empty as u8);
        assert_eq!(category(10), BatteryLevel::Empty as u8);
        assert_eq!(category(11), BatteryLevel::Low as u8);
        assert_eq!(category(35), BatteryLevel::Low as u8);
        assert_eq!(category(36), BatteryLevel::Medium as u8);
        assert_eq!(category(75), BatteryLevel::Medium as u8);
        assert_eq!(category(76), BatteryLevel::Full as u8);
    }
}
