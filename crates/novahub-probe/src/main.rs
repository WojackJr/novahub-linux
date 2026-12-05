//! Read-only diagnostic probe for the NovaHub Linux port.
//!
//! It never writes to a device: no output report, feature report or vendor
//! command is sent. This mirrors the safety contract of the Windows original.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use novahub_core::battery::{BatteryStatus, BatteryLevel};
use novahub_core::monitor::{ControllerMonitor, SlotSnapshot};
use novahub_platform::hidraw;
use novahub_platform::{LinuxControllerApi, SLOT_COUNT};
use serde::Serialize;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("list");
    let result = match command {
        "list" => list(),
        "monitor" => monitor(&args[1..]),
        "capture" => capture(&args[1..]),
        "help" | "--help" | "-h" => {
            usage();
            Ok(())
        }
        other => {
            eprintln!("Comando desconocido: {other}");
            usage();
            std::process::exit(2);
        }
    };
    if let Err(error) = result {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn usage() {
    println!(
        "novahub-probe — sonda de solo lectura\n\n\
         USO:\n  novahub-probe list\n  novahub-probe monitor [segundos] [--json RUTA]\n  novahub-probe capture /dev/hidrawN [segundos]\n\n\
         Nunca se escribe en el dispositivo."
    );
}

fn list() -> Result<(), String> {
    let mut api = LinuxControllerApi::new()?;
    let devices = api.devices();
    println!("Controladores evdev/gilrs: {}", devices.len());
    for device in &devices {
        println!(
            "  slot {}: {} (VID:PID {}:{:04X}) modo {:?} transporte {:?} FF {} bus {:?}",
            device.slot,
            device.name,
            device.vendor_id.map(|v| format!("{v:04X}")).unwrap_or_else(|| "????".into()),
            device.product_id.unwrap_or(0),
            device.mode,
            device.transport,
            device.force_feedback,
            device.bus
        );
    }

    let interfaces = hidraw::scan();
    println!("\nInterfaces hidraw: {}", interfaces.len());
    for interface in &interfaces {
        let tag = if interface.is_gamesir_vendor_channel() {
            " [canal vendor GameSir]"
        } else if interface.is_switch_input() {
            " [entrada Switch]"
        } else if interface.is_ds4_input() {
            " [entrada DS4]"
        } else {
            ""
        };
        println!(
            "  {} {} (VID:PID {:04X}:{:04X}) usage {:04X}:{:04X} {} bytes bus {:?} legible {}{}",
            interface.devnode.display(),
            interface.name,
            interface.vendor_id,
            interface.product_id,
            interface.usage_page,
            interface.usage,
            interface.report_bytes,
            interface.bus,
            interface.readable,
            tag
        );
        if !interface.physical_path.is_empty() {
            println!("      ruta física: {}", interface.physical_path);
        }
    }
    Ok(())
}

fn monitor(args: &[String]) -> Result<(), String> {
    let mut seconds = 5u64;
    let mut json_path: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--json" => {
                index += 1;
                json_path = args.get(index).map(PathBuf::from);
            }
            value => {
                seconds = value
                    .parse()
                    .map_err(|_| format!("segundos inválidos: {value}"))?;
            }
        }
        index += 1;
    }
    seconds = seconds.clamp(1, 120);

    let mut api = LinuxControllerApi::new()?;
    let devices = api.devices();
    let mut monitor = ControllerMonitor::new(Box::new(api));
    let started = Instant::now();
    let duration = Duration::from_secs(seconds);
    let mut next_poll = started;
    while started.elapsed() < duration {
        let now = Instant::now();
        if now >= next_poll {
            monitor.poll(now);
            monitor.tick(now);
            next_poll = now + Duration::from_millis(8);
        }
        std::thread::sleep(Duration::from_millis(1));
    }

    let snapshot = monitor.snapshot();
    println!("Sondeo de {seconds}s. Solo lectura; ningún motor fue accionado.");
    for slot in &snapshot {
        println!(
            "  slot {}: retorno {}; sesión {}; batería {} ({:?}); entrada {}",
            slot.slot,
            slot.return_code,
            slot.session.map(|s| s.to_string()).unwrap_or_else(|| "-".into()),
            slot.battery.label,
            slot.battery.level(),
            if slot.input.is_some() { "sí" } else { "no" }
        );
    }

    if let Some(path) = json_path {
        let report = build_report(&devices, &snapshot, started.elapsed(), seconds);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let text = serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?;
        std::fs::write(&path, text).map_err(|error| error.to_string())?;
        println!("Informe escrito en {}", path.display());
    }
    Ok(())
}

fn capture(args: &[String]) -> Result<(), String> {
    let path = args
        .first()
        .ok_or_else(|| "falta la ruta /dev/hidrawN".to_string())?;
    let seconds: u64 = args
        .get(1)
        .map(|value| value.parse())
        .transpose()
        .map_err(|_| "segundos inválidos".to_string())?
        .unwrap_or(3)
        .clamp(1, 30);
    let reports = hidraw::capture_input_reports(
        std::path::Path::new(path),
        Duration::from_secs(seconds),
    );
    println!(
        "{} informes de entrada en {}s (solo lectura)",
        reports.len(),
        seconds
    );
    for (index, report) in reports.iter().enumerate().take(64) {
        println!("  {:>3}: {}", index + 1, hex(report));
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02X}"));
    }
    out
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Report {
    schema_version: u32,
    created_at_unix: u64,
    application: String,
    evidence: String,
    api: String,
    model: String,
    duration_seconds: u64,
    devices: Vec<DeviceReport>,
    slots: Vec<SlotReport>,
    events: usize,
    limitations: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceReport {
    slot: u32,
    name: String,
    vendor_id: Option<u16>,
    product_id: Option<u16>,
    mode: String,
    transport: String,
    force_feedback: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct SlotReport {
    slot: u32,
    session: Option<u64>,
    return_code: u32,
    connected: bool,
    battery_status: String,
    battery_label: String,
    battery_level: Option<String>,
    raw_type: Option<u8>,
    raw_level: Option<u8>,
    buttons: Option<u16>,
    left_stick: Option<(i16, i16)>,
    right_stick: Option<(i16, i16)>,
    triggers: Option<(u8, u8)>,
}

fn build_report(
    devices: &[novahub_platform::SlotDevice],
    slots: &[SlotSnapshot; SLOT_COUNT],
    elapsed: Duration,
    seconds: u64,
) -> Report {
    Report {
        schema_version: 1,
        created_at_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
        application: "NovaHub Linux • 0.1".into(),
        evidence: "Observaciones reales de evdev/gilrs y sysfs; no certifica el modelo ni el funcionamiento físico".into(),
        api: "Linux evdev (gilrs)".into(),
        model: "No identificado automáticamente".into(),
        duration_seconds: seconds,
        devices: devices
            .iter()
            .map(|device| DeviceReport {
                slot: device.slot,
                name: device.name.clone(),
                vendor_id: device.vendor_id,
                product_id: device.product_id,
                mode: format!("{:?}", device.mode),
                transport: format!("{:?}", device.transport),
                force_feedback: device.force_feedback,
            })
            .collect(),
        slots: slots
            .iter()
            .map(|slot| SlotReport {
                slot: slot.slot,
                session: slot.session,
                return_code: slot.return_code,
                connected: slot.input.is_some(),
                battery_status: format!("{:?}", slot.battery.status),
                battery_label: slot.battery.label.clone(),
                battery_level: slot.battery.level().map(|level| format!("{level:?}")),
                raw_type: slot.battery.raw_type,
                raw_level: slot.battery.raw_level,
                buttons: slot.input.as_ref().map(|input| input.gamepad.buttons.bits()),
                left_stick: slot
                    .input
                    .as_ref()
                    .map(|input| (input.gamepad.lx, input.gamepad.ly)),
                right_stick: slot
                    .input
                    .as_ref()
                    .map(|input| (input.gamepad.rx, input.gamepad.ry)),
                triggers: slot
                    .input
                    .as_ref()
                    .map(|input| (input.gamepad.lt, input.gamepad.rt)),
            })
            .collect(),
        events: 0,
        limitations: vec![
            "Un slot de evdev no es una identidad física persistente.".into(),
            "La batería se deriva de power_supply cuando el kernel la expone.".into(),
            format!("Muestreo durante {} ms; sin escritura de configuración ni firmware.", elapsed.as_millis()),
            "El canal vendor GameSir se enumera, pero no se decodifica sin documentación del protocolo.".into(),
        ],
    }
}

#[allow(dead_code)]
fn status_name(status: BatteryStatus) -> &'static str {
    match status {
        BatteryStatus::Disconnected => "Disconnected",
        BatteryStatus::Unknown => "Unknown",
        BatteryStatus::Unsupported => "Unsupported",
        BatteryStatus::Wired => "Wired",
        BatteryStatus::Valid => "Valid",
        BatteryStatus::Error => "Error",
        BatteryStatus::Stale => "Stale",
    }
}

#[allow(dead_code)]
fn level_name(level: BatteryLevel) -> &'static str {
    match level {
        BatteryLevel::Empty => "Empty",
        BatteryLevel::Low => "Low",
        BatteryLevel::Medium => "Medium",
        BatteryLevel::Full => "Full",
    }
}
