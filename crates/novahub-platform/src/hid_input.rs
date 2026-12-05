//! Read-only HID input for the non-XInput Nova Lite modes.
//!
//! The Windows original watches the Switch and DualShock 4 HID collections.
//! This module mirrors that: it opens the hidraw node read-only and decodes
//! input reports. It never writes an output or feature report, and it never
//! sends a handshake, so a controller that requires one stays silent.

use std::fs::File;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use novahub_core::battery::{BatteryLevel, NovaLiteDs4BatteryDecoder};
use novahub_core::decoders::{Ds4InputDecoder, SwitchInputDecoder};
use novahub_core::model::{BatteryRaw, InputState};
use novahub_core::modes::NovaLiteProtocolMode;

use crate::hidraw::{Bus, HidInterface};

pub struct HidBackend {
    pub devnode: PathBuf,
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub mode: NovaLiteProtocolMode,
    pub bus: Bus,
    pub usb_port: Option<String>,
    pub usb_manufacturer: Option<String>,
    file: File,
    pub battery: BatteryRaw,
    last: Option<InputState>,
    packet: u32,
}

impl HidBackend {
    pub fn open(interface: &HidInterface, mode: NovaLiteProtocolMode) -> Option<Self> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&interface.devnode)
            .ok()?;
        Some(Self {
            devnode: interface.devnode.clone(),
            name: interface.name.clone(),
            vendor_id: interface.vendor_id,
            product_id: interface.product_id,
            mode,
            bus: interface.bus,
            usb_port: interface.usb_port.clone(),
            usb_manufacturer: interface.usb_manufacturer.clone(),
            file,
            battery: BatteryRaw::default(),
            last: None,
            packet: 0,
        })
    }

    /// Drains every pending input report and keeps the newest decoded state.
    pub fn pump(&mut self) -> Option<InputState> {
        let mut buffer = [0u8; 512];
        for _ in 0..64 {
            match self.file.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => {
                    self.packet = self.packet.wrapping_add(1);
                    let report = &buffer[..count];
                    match self.mode {
                        NovaLiteProtocolMode::Switch => {
                            if let Some(reading) = SwitchInputDecoder::try_decode(report) {
                                self.battery = BatteryRaw {
                                    kind: 3,
                                    level: reading.battery as u8,
                                };
                                self.last = Some(InputState {
                                    packet: self.packet,
                                    gamepad: reading.input,
                                });
                            }
                        }
                        NovaLiteProtocolMode::DualShock4 => {
                            if let Some(pad) = Ds4InputDecoder::try_decode(report) {
                                self.last = Some(InputState {
                                    packet: self.packet,
                                    gamepad: pad,
                                });
                            }
                            if report.len() > 32 {
                                let power = report[32];
                                let step = (power & 0x0F) as i32;
                                let estimate = NovaLiteDs4BatteryDecoder::decode(step);
                                self.battery = BatteryRaw {
                                    kind: 3,
                                    level: category(estimate.percent_for_category),
                                };
                            }
                        }
                        _ => {}
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        self.last
    }
}

fn category(percent: u32) -> u8 {
    match percent {
        0..=10 => BatteryLevel::Empty as u8,
        11..=35 => BatteryLevel::Low as u8,
        36..=75 => BatteryLevel::Medium as u8,
        _ => BatteryLevel::Full as u8,
    }
}

/// The collection the original app watched, plus the Switch usage 0x0004 that
/// some Nova Lite-compatible firmware exposes on Linux.
pub fn input_mode(interface: &HidInterface) -> Option<NovaLiteProtocolMode> {
    match (interface.vendor_id, interface.product_id) {
        (0x057E, 0x2009)
            if interface.usage_page == 0x0001
                && matches!(interface.usage, 0x0004 | 0x0005)
                && interface.report_bytes >= 12 =>
        {
            Some(NovaLiteProtocolMode::Switch)
        }
        (0x054C, 0x09CC)
            if interface.usage_page == 0x0001
                && interface.usage == 0x0005
                && interface.report_bytes >= 12 =>
        {
            Some(NovaLiteProtocolMode::DualShock4)
        }
        (0x3537, 0x1041) if interface.report_bytes >= 10 => {
            Some(NovaLiteProtocolMode::AndroidHid)
        }
        _ => None,
    }
}
