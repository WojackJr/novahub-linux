# NovaHub 1.0.1 — decompilation and verification report

This document records how the Linux port was derived from the shipped
Windows release. It is intentionally reproducible: every artifact below has a
hash and every tool invocation is listed.

## 1. Artifact chain

| Step | Artifact | Size | SHA-256 |
| --- | --- | ---: | --- |
| Release ZIP | `NovaHub-1.0.1-win-x64.zip` | 79,419,327 B | `af054614e001e24b38ee25939cf683d4d01b8dd1e767904c167859c694959084` |
| Extracted launcher | `NovaHub.exe` | 85,655,807 B | `90f946dccf4cb9c4e7646ea3c290e0ba4fb12aa28939c0daffcd663ea6827344` |
| Managed UI assembly | `NovaHub.dll` | 3,822,592 B | `59c97a5aa2cb292ab7a593d2769a7777b42d976b9fb9ea188f9b78a21587f0e7` |
| Managed core assembly | `NovaLite.Core.dll` | 66,560 B | `b88c987c0b64462a7d21c323b0c2abcb293087bf515b3a34bbcc43c4bb6d612b` |

`NovaHub.exe` is a .NET 10 single-file bundle. The bundle contains 460 nodes
(459 files) and materialises to 191 MB. The release ZIP was used instead of
the Microsoft Store MSIX because the ZIP is the exact artifact the public
repository publishes and it contains the managed assemblies unmodified.

`NovaHub.dll` targets `x86_64` (PE32+); `NovaLite.Core.dll` is `AnyCPU`
(PE32). Both are IL-only and have no strong-name signature.

## 2. Verification against the public source

The shipped assemblies were compared with the public repository
`https://github.com/otaviossousa/NovaHub` at tag `v1.0.1`
(commit `e46a80fb21a751d1d9b95b8f1c2592e06b79b7ed`).

`NovaLite.Core.dll` matched the source build:

- 447 members unchanged.
- 0 members changed, added or removed.
- 136 members reported as "unknown" by the analyzer, all with identical IL
  bodies (the analyzer could not resolve their declaring context).

This establishes that the decompiled core used for the port is the same code
that shipped in the release, not a later development snapshot.

## 3. Toolchain

| Tool | Version |
| --- | --- |
| REA | artifact extraction and managed verification |
| .NET SDK | 10.0.404 |
| ilspycmd | 11.2.0.10050 |
| Rust | 1.100.1 |

Commands used:

```sh
rea extract_artifact NovaHub.exe            # 459 files, 191 MB
dotnet tool install -g ilspycmd
ilspycmd -p -o decompiled NovaLite.Core.dll
ilspycmd -p -o decompiled NovaHub.dll
```

The decompiled tree contains 82 C# files (4.0 MB). The shipped tree exposes
types that the public sources split across partial classes
(`MainWindow.Tester.cs`, `MainWindow.Windows.cs`, `MainWindow.Identity.cs`,
`MainWindow.Circularity.cs`); the decompiler folds them into
`MainWindow.xaml.cs`, so the port used both the decompiled IL and the public
partials to recover the exact call sites.

## 4. Decompiled inventory

`NovaLite.Core` (platform-neutral, ported to `novahub-core`):

- `Gamepad`, `Buttons`, `InputState`, `Motors`, `Capabilities`
- `Normalize` (`DisplayAxis`, `DisplayTrigger`, `DisplayUnsignedByteAxis`)
- `BatteryDecoder`, `BatteryLevel`, `BatteryReading`, `BatteryStatus`,
  `BatteryRaw`, `NovaLiteDs4BatteryDecoder`
- `SwitchInputDecoder`, `Ds4InputDecoder`, `RawMapping`
- `ControllerModes`, `NovaLiteProtocolMode`, `ControllerProfiles`
- `TransportClassifier`, `HidCadenceTransportClassifier`,
  `PhysicalConnection`, `ConnectionAssessment`
- `CircularitySession`, `RotationCircularitySession`, `StickPoint`,
  `RotationCircularityResult`
- `ControllerMonitor`, `SlotSnapshot`, `Observation`, `IControllerApi`

`NovaHub` (Windows/WPF, replaced by `novahub-platform` and `novahub`):

- `ControllerView`, `StickPlot`, `CombinationGlyph`, `ProgressButton`
- `MainWindow.*` (layout, tester, identity, windows, circularity)
- `ThemeManager`, `LanguageManager`, `AppSettingsStore`
- `NativeDeviceTopology`, `WindowsDevices`, `WindowsDeviceFilter`,
  `WindowsBattery`, `HidVendorInputCapture`, `SwitchInputProbe`,
  `Ds4BatteryProbe`, `TrayBatteryIcon`, `DeviceTopologyMonitor`

## 5. Telemetry and network access

The decompiled IL and the assembly strings contain no telemetry, analytics,
crash-reporting or upload code. The only URLs are:

- `https://gamesir.com/pt-BR/support/manuals/gamesir-nova-lite`
- `https://github.com/otaviossousa`
- `https://github.com/otaviossousa/NovaHub`
- `https://github.com/sponsors/otaviossousa`

All four are opened only from the settings page when the user clicks a link.
The `PRIVACY.md` shipped with the original states the same: no accounts, no
advertisements, no telemetry, no tracking, no in-app purchases. The port
keeps that property: it makes no network requests at all.

Note: the icon PNG carries C2PA metadata with `trufo.ai` certificate URLs.
Those are image provenance strings, not code paths, and are never fetched by
the application.

## 6. Behaviour details preserved by the port

- `ControllerMonitor` polls every 8 ms; a new session starts on every
  reconnection.
- Battery readings become stale after 120 s and are refreshed every 5 s.
- Vibration durations above 5 s or NaN are rejected; the controller is
  re-read before vibrating; motors are stopped on disconnect.
- Circularity recording keeps 1800 points; the trail keeps 90 points.
- Rotation circularity uses 72 sectors, interpolates at most every π/2 and
  clamps the minimum radius to 0.25.
- `DisplayAxis`/`DisplayTrigger` use `Math.Round` (half-to-even);
  `DisplayUnsignedByteAxis(double)` uses `MidpointRounding.AwayFromZero`.
  The Rust port reproduces both rounding modes.
- The vendor channel is filtered by VID `0x3537` with usage page `0xFF7A`
  usage `0x0001`, or usage page `0x0001` usage `0x0004`/`0x0005`; DS4 and
  Switch use `0x0001`/`0x0005`. Only input reports are read.
- The port never writes an output or feature report, matching the original's
  "Read-only: nothing is written to the controller" statement.

## 7. Known decompilation limits

- The `home-logo.png` embedded as base64 in `ControllerView.cs` is truncated
  in both the public source and the shipped DLL (IDAT declares 2188 bytes,
  only 2150 are present; zlib fails with "incorrect data check"). The port
  therefore uses its own controller icon (`assets/controller-icon.svg`,
  rendered to `assets/icon.png`) for the title bar and window icon, and the
  GameSir wordmark for the controller face. The original NovaHub logo assets
  are not redistributed.
- Windows-only evidence (`NativeDeviceTopology`, PnP nodes, Windows
  `BatteryReport`) has no Linux equivalent. The port substitutes hidraw
  enumeration, sysfs bus bytes and gilrs capabilities; where a value cannot
  be observed it shows the original unknown state instead of guessing.
