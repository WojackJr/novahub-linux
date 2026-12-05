# C# → Rust reconstruction ledger

Legend: **ported** = behaviour and public shape reproduced; **adapted** =
same behaviour on a different Linux primitive; **n/a** = Windows-only
mechanism replaced by an equivalent; **pending** = not in the MVP.

## `NovaLite.Core` → `novahub-core`

| C# source | Rust module | Status | Notes |
| --- | --- | --- | --- |
| `Gamepad.cs`, `Buttons.cs`, `InputState.cs`, `Motors.cs`, `Capabilities.cs` | `model.rs` | ported | bitflags for buttons, normalized axis helpers |
| `Normalize.cs` | `model.rs` | ported | half-to-even and away-from-zero rounding kept |
| `Battery.cs`, `BatteryLevel.cs`, `BatteryReading.cs`, `BatteryStatus.cs`, `BatteryRaw.cs` | `battery.rs` | ported | stale after 120 s, 5 s refresh |
| `NovaLiteDs4BatteryDecoder.cs` | `battery.rs` | ported | 10-step estimate table |
| `SwitchInputDecoder.cs` | `decoders.rs` | ported | report `0x30`, physical ABXY positions |
| `Ds4InputDecoder.cs` | `decoders.rs` | ported | report `0x01`/`0x11` |
| `RawMapping.cs` | `mapping.rs` | ported | |
| `ControllerModes.cs`, `NovaLiteProtocolMode.cs`, `ControllerProfiles.cs` | `modes.rs` | ported | model names and transport labels |
| `TransportClassifier.cs`, `HidCadenceTransportClassifier.cs`, `PhysicalConnection.cs`, `ConnectionAssessment.cs` | `transport.rs` | ported | |
| `CircularitySession.cs`, `RotationCircularitySession.cs`, `StickPoint.cs`, `RotationCircularityResult.cs` | `circularity.rs` | ported | 1800 points, 72 sectors, π/2 interpolation, 0.25 floor |
| `ControllerMonitor.cs`, `SlotSnapshot.cs`, `Observation.cs`, `IControllerApi.cs` | `monitor.rs` | ported | 8 ms poll, session per reconnection |

Automated tests: 34 in `novahub-core`.

## Windows platform → `novahub-platform`

| C# source | Rust module | Status | Notes |
| --- | --- | --- | --- |
| `XInputApi.cs`, `XInputInterfaceAssociation.cs` | `api.rs` | adapted | gilrs/evdev, 4 slots, FF effects |
| `WindowsDevices.cs`, `WindowsInventory.cs`, `WindowsDeviceFilter.cs` | `api.rs` | adapted | gilrs inventory, hidraw fallback |
| `NativeDeviceTopology.cs`, `DeviceTopologyMonitor.cs`, `PnpNode.cs` | `hidraw.rs`, `api.rs` | adapted | `/sys/class/hidraw`, `/sys/class/input`, uevent bus |
| `HidVendorInputCapture.cs`, `HidVendorInterfaceCapture.cs`, `HidVendorCaptureReport.cs` | `hidraw.rs` | adapted | descriptor parser, read-only capture |
| `SwitchInputProbe.cs`, `Ds4BatteryProbe.cs` | `hid_input.rs` | adapted | hidraw read-only, no handshake |
| `PhysicalControllerInventory.cs`, `PhysicalControllerDevice.cs`, `PhysicalBatteryReading.cs` | `api.rs` | adapted | transport heuristics incl. `2.4G` receiver name |

Automated tests: 3 in `novahub-platform` (descriptor/usage parsing and
transport helpers).

## WPF desktop → `novahub`

| C# source | Rust module | Status | Notes |
| --- | --- | --- | --- |
| `ControllerView.cs` | `controller.rs` | ported | vector body, triggers, sticks, face buttons, GameSir wordmark |
| `StickPlot.cs` | `app.rs` | ported | dark disc, crosshair, 90-point trail, precision wedges, error badge |
| `CombinationGlyph.cs` | `app.rs` | ported | M + D-pad, mode buttons, deadzone, layout, turbo |
| `MainWindow.xaml` connection icons | `app.rs` | ported | USB, dongle, Bluetooth, unknown glyphs |
| `MainWindow.Tester.cs` | `app.rs` | ported | button grid, badges, vibration panel |
| `MainWindow.Circularity.cs` | `app.rs` | ported | precision and circularity toggles |
| `MainWindow.Identity.cs` | `app.rs` | ported | session connection override menu |
| `MainWindow.xaml` settings page | `app.rs` | ported | themes, language, links, contribution, Linux diagnostics |
| `ThemeManager.cs` | `theme.rs` | ported | all nine themes and exact colours |
| `LanguageManager.cs` | `i18n.rs` | ported | pt-BR/en-US table |
| `AppSettingsStore.cs` | `settings.rs` | adapted | XDG config `~/.config/novahub/settings.json` |
| `TrayBatteryIcon.cs` | — | pending | tray icon planned for the parity phase |
| `ProgressButton.cs` | `app.rs` | adapted | egui slider/buttons with the same ranges and 5 % snapping |
| `DiagnosticCommandRunner.cs` | `novahub-probe` | adapted | `list`, `monitor`, `capture` |

## Verification

- `cargo test --workspace`: 34 core + 3 platform tests pass.
- `cargo build --release -p novahub` and AppImage packaging succeed.
- Live hardware: `GameSir Nova Lite (3537:1040)`, XInput over the 2.4 GHz
  receiver, bus USB, force feedback present; vendor channel
  `FF7A:0001` at `/dev/hidraw5`.
- GUI captures were taken on Wayland/KDE Plasma 6 at 1180x888 and compared
  with the original screenshots in `docs/screenshots/`.
- The probe confirmed `transporte Dongle24Ghz` from the HID product string
  `2.4G XBOX 360 For Windows`; a cable connection without that string is
  reported as `UsbCable`.

## Intentional differences

- Battery percentage is not invented when Linux exposes no validated source;
  the UI shows the original "?" state.
- The Windows device selector (Windows.Gaming.Input devices) has no Linux
  counterpart; the four evdev/hidraw slots are used directly.
- The original NovaHub logo assets were removed from the port. The truncated
  `home-logo.png` is replaced by a new controller icon
  (`assets/controller-icon.svg` rendered to `assets/icon.png`).
- The AppImage bundles the udev rule as documentation; installing it still
  requires root.
