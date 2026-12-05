//! Linux platform layer for NovaHub: evdev/gilrs input, hidraw inventory,
//! sysfs identity and transport evidence. No Windows code is used.

pub mod api;
pub mod hid_input;
pub mod hidraw;

pub use api::{bus_of_event, scan_devices, LinuxControllerApi, SlotDevice, SLOT_COUNT};
pub use hidraw::{Bus, HidInterface};
