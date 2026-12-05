//! Read-only access to Linux hidraw interfaces and their HID report descriptors.
//!
//! The Windows original enumerates HID collections through SetupAPI and only
//! reads input reports. This module mirrors that contract: it never writes an
//! output or feature report.

use std::fs;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Bus {
    Usb,
    Bluetooth,
    Virtual,
    Unknown,
}

#[derive(Clone, Debug, Serialize)]
pub struct HidInterface {
    pub devnode: PathBuf,
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: String,
    pub usage_page: u16,
    pub usage: u16,
    pub report_bytes: usize,
    pub bus: Bus,
    pub physical_path: String,
    /// USB device port path (e.g. `3-2`), shared with the evdev nodes of the
    /// same physical controller.
    pub usb_port: Option<String>,
    /// USB manufacturer string of the parent device, used to tell a real
    /// console controller from a third-party 2.4 GHz receiver.
    pub usb_manufacturer: Option<String>,
    pub readable: bool,
}

impl HidInterface {
    /// The vendor channel the Windows app watches on GameSir hardware.
    pub fn is_gamesir_vendor_channel(&self) -> bool {
        self.vendor_id == 0x3537
            && ((self.usage_page == 0xFF7A && self.usage == 0x0001)
                || (self.usage_page == 0x0001 && matches!(self.usage, 0x0004 | 0x0005)))
    }

    pub fn is_switch_input(&self) -> bool {
        self.vendor_id == 0x057E && self.product_id == 0x2009 && self.usage_page == 0x0001
    }

    pub fn is_ds4_input(&self) -> bool {
        self.vendor_id == 0x054C
            && self.product_id == 0x09CC
            && self.usage_page == 0x0001
            && self.usage == 0x0005
    }
}

/// Enumerates `/sys/class/hidraw` without opening any device.
pub fn scan() -> Vec<HidInterface> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/hidraw") else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("hidraw") {
            continue;
        }
        let sys = entry.path();
        let uevent = fs::read_to_string(sys.join("device/uevent")).unwrap_or_default();
        let mut hid_id = None;
        let mut hid_name = String::new();
        let mut hid_phys = String::new();
        for line in uevent.lines() {
            if let Some(value) = line.strip_prefix("HID_ID=") {
                hid_id = parse_hid_id(value);
            } else if let Some(value) = line.strip_prefix("HID_NAME=") {
                hid_name = value.trim().to_string();
            } else if let Some(value) = line.strip_prefix("HID_PHYS=") {
                hid_phys = value.trim().to_string();
            }
        }
        let Some((bus, vendor_id, product_id)) = hid_id else {
            continue;
        };
        let descriptor =
            fs::read(sys.join("device/report_descriptor")).unwrap_or_default();
        let info = parse_descriptor(&descriptor);
        let sysfs = fs::canonicalize(&sys).unwrap_or_else(|_| sys.clone());
        out.push(HidInterface {
            devnode: PathBuf::from(format!("/dev/{name}")),
            vendor_id,
            product_id,
            name: hid_name,
            usage_page: info.usage_page,
            usage: info.usage,
            report_bytes: info.input_bytes,
            bus,
            physical_path: hid_phys,
            usb_port: usb_port_of(&sysfs),
            usb_manufacturer: usb_manufacturer_of(&sysfs),
            readable: fs::File::open(format!("/dev/{name}")).is_ok(),
        });
    }
    out.sort_by(|a, b| a.devnode.cmp(&b.devnode));
    out
}

fn parse_hid_id(value: &str) -> Option<(Bus, u16, u16)> {
    let mut parts = value.trim().split(':');
    let bus = u32::from_str_radix(parts.next()?, 16).ok()?;
    let vendor = u32::from_str_radix(parts.next()?, 16).ok()?;
    let product = u32::from_str_radix(parts.next()?, 16).ok()?;
    let bus = match bus {
        0x0003 => Bus::Usb,
        0x0005 => Bus::Bluetooth,
        0x0001 => Bus::Virtual,
        _ => Bus::Unknown,
    };
    Some((bus, vendor as u16, product as u16))
}

/// Extracts the USB device port path (e.g. `3-2` or `3-2.1`) from a sysfs path.
/// Interface nodes (`3-2:1.0`) and HID nodes (`0003:057E:2009.0008`) are
/// skipped because they contain a colon.
pub fn usb_port_of(path: &Path) -> Option<String> {
    for component in path.components() {
        let name = component.as_os_str().to_str()?;
        if name.contains(':') || !name.contains('-') {
            continue;
        }
        if name.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return Some(name.to_string());
        }
    }
    None
}

/// Reads the USB manufacturer string from the parent USB device of `path`.
pub fn usb_manufacturer_of(path: &Path) -> Option<String> {
    for ancestor in path.ancestors() {
        if ancestor.join("idVendor").exists() {
            return fs::read_to_string(ancestor.join("manufacturer"))
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty());
        }
    }
    None
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DescriptorInfo {
    pub usage_page: u16,
    pub usage: u16,
    pub input_bytes: usize,
}

/// Minimal HID report-descriptor walker: top-level usage plus the largest
/// input report size. Enough to identify the collections the original app used.
pub fn parse_descriptor(bytes: &[u8]) -> DescriptorInfo {
    let mut info = DescriptorInfo::default();
    let mut usage_page: u16 = 0;
    let mut first_usage: Option<u16> = None;
    let mut in_first_collection = false;
    let mut seen_collection = false;
    let mut report_size: usize = 0;
    let mut report_count: usize = 0;
    let mut report_id_bytes: usize = 0;
    let mut max_input: usize = 0;
    let mut index = 0;

    while index < bytes.len() {
        let prefix = bytes[index];
        index += 1;
        if prefix == 0xFE {
            // Long item: skip size byte and data.
            if index + 1 >= bytes.len() {
                break;
            }
            let size = bytes[index] as usize;
            index += 2 + size;
            continue;
        }
        let size = match prefix & 0x03 {
            0 => 0,
            1 => 1,
            2 => 2,
            _ => 4,
        };
        if index + size > bytes.len() {
            break;
        }
        let data = &bytes[index..index + size];
        index += size;
        let kind = (prefix >> 2) & 0x03;
        let tag = prefix >> 4;
        let unsigned = |data: &[u8]| -> u32 {
            data.iter()
                .enumerate()
                .fold(0u32, |acc, (i, b)| acc | ((*b as u32) << (8 * i)))
        };
        match (kind, tag) {
            (1, 0) => usage_page = unsigned(data) as u16, // Usage Page
            (2, 0) => {
                if first_usage.is_none() {
                    first_usage = Some(unsigned(data) as u16);
                }
            }
            (0, 10) => {
                // Collection
                if !seen_collection {
                    seen_collection = true;
                    in_first_collection = true;
                    info.usage_page = usage_page;
                    info.usage = first_usage.unwrap_or(0);
                }
            }
            (0, 12) => in_first_collection = false, // End Collection
            (1, 7) => report_size = unsigned(data) as usize, // Report Size
            (1, 9) => report_count = unsigned(data) as usize, // Report Count
            (1, 8) => report_id_bytes = 1,          // Report ID
            (0, 8) => {
                // Input
                let bits = report_size.saturating_mul(report_count);
                let bytes = bits.div_ceil(8) + report_id_bytes;
                max_input = max_input.max(bytes);
                if !in_first_collection && !seen_collection {
                    info.usage_page = usage_page;
                    info.usage = first_usage.unwrap_or(0);
                }
            }
            _ => {}
        }
    }
    info.input_bytes = max_input;
    info
}

/// Reads input reports for `duration`, preserving arrival order and timing.
/// Opens the node read-only and non-blocking. No report is ever written.
pub fn capture_input_reports(path: &Path, duration: Duration) -> Vec<Vec<u8>> {
    let Ok(mut file) = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
    else {
        return Vec::new();
    };
    let mut reports = Vec::new();
    let deadline = Instant::now() + duration;
    let mut buffer = [0u8; 256];
    while Instant::now() < deadline && reports.len() < 4096 {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => reports.push(buffer[..count].to_vec()),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(_) => break,
        }
    }
    reports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vendor_descriptor_from_the_shipped_driver() {
        // 06 7a ff 09 01 a1 01 09 02 a1 00 09 03 15 00 25 ff
        // 75 08 95 40 81 02 09 05 91 02 c0 c0
        let descriptor = [
            0x06, 0x7A, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x09, 0x02, 0xA1, 0x00, 0x09, 0x03, 0x15,
            0x00, 0x25, 0xFF, 0x75, 0x08, 0x95, 0x40, 0x81, 0x02, 0x09, 0x05, 0x91, 0x02, 0xC0,
            0xC0,
        ];
        let info = parse_descriptor(&descriptor);
        assert_eq!(info.usage_page, 0xFF7A);
        assert_eq!(info.usage, 0x0001);
        assert_eq!(info.input_bytes, 64);
    }

    #[test]
    fn parses_hid_id_bus_and_ids() {
        let (bus, vendor, product) = parse_hid_id("0003:00003537:00002106").unwrap();
        assert_eq!(bus, Bus::Usb);
        assert_eq!(vendor, 0x3537);
        assert_eq!(product, 0x2106);
    }
}
