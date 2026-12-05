# Contexto de sesión — port NovaHub a Linux

Fecha: 2026-12-04. Este documento es el punto de reanudación completo del
trabajo. Si se retoma en otra sesión, leerlo entero antes de tocar código.

## 1. Objetivo

Descompilar **NovaHub** (Microsoft Store ID `9NDD0QW2VXMS`), el tester gratuito
del mando GameSir Nova Lite de Otavio Sousa, y portarlo a Linux como app
nativa con paridad funcional.

- Stack elegido por el usuario: **Rust nativo**.
- UI: **egui/eframe 0.38** (se descartó Slint: el mando, sticks y glifos son
  paths vectoriales dibujados con `DrawingContext`, y egui permite pintarlos y
  animar trails directamente).
- Primera entrega: **MVP funcional** (detección, botones/ejes/gatillos,
  batería, vibración). Después paridad (temas, bandeja, multi-mando).
- Distribución: **AppImage**.
- Origen para descompilar: **ZIP oficial del release**, no el MSIX de la Store.
- La app original es **MIT**: el port y los assets son redistribuibles
  manteniendo el copyright.

## 2. Ubicaciones

| Qué | Dónde |
| --- | --- |
| Proyecto Rust | `/PATH/TO/PROJECT` |
| ZIP/EXE/DLLs originales | artefactos originales obtenidos por descompilación (ruta del host) |
| Fuente público clonado | directorio público donde se clona el repo |
| C# descompilado del shipped | directorio donde se ejecuta ilspycmd |
| .NET SDK 10.0.404 | SDK .NET instalado en el host |
| ilspycmd 11.2.0.10050 | herramienta de descompilación |
| Rust 1.100.1 | rustup, $HOME/.cargo/bin |
| AppImage | `dist/NovaLinux-0.1.0-x86_64.AppImage` (4.6 MB) |

`/tmp` puede no sobrevivir a un reinicio. Lo importante (workspace, docs,
packaging, dist) está en `/PATH/TO/PROJECT`.

## 3. Artefactos originales y hashes

| Paso | Artefacto | Tamaño | SHA-256 |
| --- | --- | ---: | --- |
| ZIP release | `NovaHub-1.0.1-win-x64.zip` | 79.419.327 B | `af054614e001e24b38ee25939cf683d4d01b8dd1e767904c167859c694959084` |
| Launcher extraído | `NovaHub.exe` | 85.655.807 B | `90f946dccf4cb9c4e7646ea3c290e0ba4fb12aa28939c0daffcd663ea6827344` |
| UI managed | `NovaHub.dll` | 3.822.592 B | `59c97a5aa2cb292ab7a593d2769a7777b42d976b9fb9ea188f9b78a21587f0e7` |
| Core managed | `NovaLite.Core.dll` | 66.560 B | `b88c987c0b64462a7d21c323b0c2abcb293087bf515b3a34bbcc43c4bb6d612b` |

- `NovaHub.exe` es un bundle .NET 10 single-file: 460 nodos, 459 archivos,
  191 MB materializados con REA `extract_artifact`.
- `NovaHub.dll` es `x86_64` (PE32+); `NovaLite.Core.dll` es `anycpu` (PE32).
  Ambos IL-only, sin strong name.
- Verificación REA contra el fuente público tag `v1.0.1`
  (commit `e46a80fb21a751d1d9b95b8f1c2592e06b79b7ed`):
  `NovaLite.Core.dll` coincide, 447 miembros sin cambios, 0 cambiados,
  0 añadidos, 0 eliminados, 136 "unknown" por limitación del analizador.
- `ilspycmd` produjo 82 archivos C# (4 MB).

## 4. Workspace Rust

```
crates/novahub-core      modelo, decoders, monitor (portable, sin Linux)
crates/novahub-platform  gilrs/evdev, hidraw, sysfs, force feedback
crates/novahub-probe     CLI headless: list, monitor, capture
crates/novahub           app egui/eframe
assets/                  artefactos MIT originales
packaging/               AppImage, .desktop, icono, udev, AppRun
docs/reverse/            DECOMPILATION.md, PARITY.md
dist/                    AppImage construido
```

`Cargo.toml` del workspace: versión `0.1.0`, `license = "MIT"`,
release `lto = "thin"`, `strip = true`.

Dependencias clave: `gilrs 0.11`, `eframe/egui 0.38`, `image 0.25`,
`serde`, `serde_json`.

Comandos:

```sh
export PATH=$HOME/.cargo/bin:$PATH
cargo build --workspace
cargo test --workspace          # 34 tests core + 3 platform
cargo run -p novahub
cargo run -p novahub-probe -- list
cargo run -p novahub-probe -- monitor 5
cargo run -p novahub-probe -- capture /dev/hidraw5 5
./packaging/build-appimage.sh  # dist/NovaLinux-0.1.0-x86_64.AppImage
```

Atajos GUI: `F1` página de test, `F2` ajustes, `F3` ciclar slots con input.
Variables de inspección: `NOVAHUB_START_PAGE=settings`,
`NOVAHUB_START_SLOT=1`.

## 5. Qué está hecho

### Core (`novahub-core`)

Portados: `model.rs`, `battery.rs`, `mapping.rs`, `decoders.rs`, `modes.rs`,
`transport.rs`, `circularity.rs`, `monitor.rs`.

Paridad replicada:
- Poll cada 8 ms; sesión nueva por reconexión.
- Batería stale a los 120 s, refresco cada 5 s.
- Vibración: rechazo de duración >5 s o NaN; re-lectura antes de vibrar;
  parada al desconectar.
- Circularidad: 1800 puntos, 72 sectores, interpolación ≤π/2, radio mínimo
  0.25; trail de 90 puntos.
- Redondeo: `DisplayAxis`/`DisplayTrigger` usan `Math.Round` (half-to-even);
  `DisplayUnsignedByteAxis(double)` usa `MidpointRounding.AwayFromZero`.
  Ambos modos reproducidos en Rust.

### Plataforma (`novahub-platform`)

- `hidraw.rs`: escaneo `/sys/class/hidraw`, parser de descriptor, captura
  read-only.
- `api.rs`: `LinuxControllerApi` con gilrs 0.11, 4 slots, batería, FF,
  transporte.
- `hid_input.rs`: Switch/DS4/Android por hidraw read-only.
- Filtro del canal vendor: VID `0x3537` con Usage Page `0xFF7A`/Usage
  `0x0001`, o Usage Page `0x0001`/Usage `0x0004`/`0x0005`; DS4 y Switch por
  `0x0001`/`0x0005`. Solo input reports.
- Heurística de transporte 2.4 GHz: `2.4G`/`DONGLE`/`RECEIVER` en el nombre
  HID.

### GUI (`novahub`)

- `main.rs`, `app.rs`, `controller.rs`, `theme.rs` (9 temas), `i18n.rs`
  (pt-BR/en-US/es-ES), `settings.rs` (XDG config), `svg.rs`.
- Mando vectorial con `Artwork` (texturas `icon.png` —icono de mando propio—,
  `brand-name.png` tintado cian); triggers desplazados −4 px; textos 15.5/17.
- Badges: icono de conexión vectorial (USB/dongle/Bluetooth/?) con menú de
  override `Cabo USB` / `Dongle 2,4 GHz` por `(slot, session)`; batería de 3
  barras 13×18 con `?` central, marco 1.5 px, cap 3×10.
- `StickPlot`: canvas 190×144 (centro 95,67, radio 54), relleno `window_bg`,
  cruz, anillo `border_strong`, cuñas de precisión, badge `Erro médio`,
  punto 4 px, trail 1 px; textos con cultura pt-BR fija (coma decimal,
  `X 0,000   Y 0,000`).
- `CombinationGlyph`: canvas 180×72, M+dpad, View/Menu, LS/RS, A,
  LT/LB/RB/RT+ABXY.
- Panel de vibración: slider full-width, `25%` a la derecha, 4 botones en
  columnas.
- Settings con enlaces externos solo al hacer clic.

### Packaging

- `packaging/novahub.desktop`, `packaging/novahub.png` (512×512),
  `packaging/90-novahub.rules`, `packaging/AppRun`,
  `packaging/build-appimage.sh`.
- `LICENSE` (MIT, doble copyright) y `NOTICE`.
- **AppImage construido y existente**: `dist/NovaLinux-0.1.0-x86_64.AppImage`.

### Documentación

- `README.md`
- `docs/reverse/DECOMPILATION.md` (cadena de artefactos, verificación,
  inventario, telemetría, límites).
- `docs/reverse/PARITY.md` (ledger C# → Rust).
- `docs/SESSION-CONTEXT.md` (este archivo).

## 6. Evidencia en vivo

Mando real conectado: `GameSir Nova Lite (3537:1040)`, modo XInput, bus USB,
FF true, transporte `Dongle24Ghz` (nombre HID `2.4G XBOX 360 For Windows`).
Canal vendor `FF7A:0001` en `/dev/hidraw5`; input `/dev/hidraw2`
(`0001:0006`, 8 bytes).

GUI ejecutada en Wayland/KDE Plasma 6 (CachyOS), ventana 1180×888, capturas
comparadas con `docs/screenshots/pt-BR/light-blue.png`. También se probó con
un mando virtual (`python-evdev` + `/dev/uinput`, nombre
`NovaHub Virtual Pad`, VID:PID `045E:028E`).

Capturas y logs de la sesión: `/tmp/opencode/*.png`, `/tmp/opencode/*.log`
(temporales).

## 7. Pendiente / siguiente paso

1. **AppImage probado** (2026-12-04): arranca por FUSE, contiene `AppRun`,
   `novahub.desktop`, icono 512×512, binario y regla udev en
   `usr/lib/udev/rules.d/`. Se abrió la página de ajustes y la de test, y se
   verificó entrada con un mando virtual (`/dev/uinput`, slot 1): botones,
   ejes, gatillos, D-pad y glifos de combinación responden. Se reconstruyó
   tras los últimos cambios (`dist/NovaLinux-0.1.0-x86_64.AppImage`).
2. Verificación funcional final con mando real: botones/ejes/gatillos,
   vibración, circularidad, captura de pantalla.
3. Fase de paridad restante:
   - Bandeja del sistema (tray) con icono de batería (`TrayBatteryIcon`).
   - 4 mandos simultáneos verificados.
   - Modos HID Switch/DS4/Android con hardware real.
   - Temas (los 9 ya portados; revisar visualmente todos).
4. Registro formal de reconstrucción con REA: las herramientas
   `import_managed_reconstruction` y
   `build_reconstruction_obligation_ledger` están disponibles, pero
   requieren por método el token, hash de firma, hash de IL y el manifiesto
   de obligaciones revisadas. Queda pendiente; la evidencia ya recogida está
   en `docs/reverse/DECOMPILATION.md` y `docs/reverse/PARITY.md`.
5. Opcional: repositorio git (el proyecto no es git todavía) y commit inicial.

## 8. Limitaciones conocidas / bloqueos

- **Batería**: no disponible para `3537:1040` en modo XInput bajo Linux
  (gilrs devuelve `None`/Wired; no hay `power_supply`). La GUI muestra `?`,
  que es el comportamiento honesto. Solo se muestra porcentaje si hay fuente
  validada (HID Battery Strength estándar, report de Switch o estimación
  DS4). El canal vendor solo se observa: pedir feature reports implicaría
  escribir en el dispositivo, y la app original declara ser read-only.
- **`home-logo.png` truncado**: el PNG base64 de `ControllerView.cs` está
  truncado tanto en el fuente público como en el DLL shipped (IDAT declara
  2188 bytes, solo 2150; SHA-256
  `4b659aa4387fdf4d1f94999803f925690ee97a02fa591b3541365bc02d44ea61`;
  zlib falla con "incorrect data check"). El port usa un icono de mando propio
  (`assets/controller-icon.svg` → `assets/icon.png`) y ya no redistribuye los
  logos originales de NovaHub.
- Windows-only sin equivalente Linux: `NativeDeviceTopology`, nodos PnP,
  `BatteryReport` de Windows. Se sustituyen por hidraw/sysfs/gilrs y se
  muestra el estado desconocido cuando no se puede observar.
- `appimagetool` no está instalado: el script lo descarga en `target/appimage`.
- La app original declara cero telemetría; verificado en IL y strings. El
  port no hace ninguna petición de red. Las únicas URLs del original son
  gamesir.com y los enlaces de GitHub, abiertos solo desde Settings.
- Sin root en la máquina. La regla udev debe instalarla el usuario con sudo.

## 9. Entorno de la máquina

CachyOS (Arch), Wayland/KDE Plasma 6, sin root. `libudev` 262,
`hidapi` 0.15.0, `sdl2-config`, GTK4 4.24.1, `python-evdev` 2.0.0,
`/dev/uinput` accesible. Captura de pantalla: `spectacle -b -n -o RUTA`;
activar ventana con script KWin vía
`qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting`.

## 10. Cómo reanudar

1. Leer este archivo y `docs/reverse/DECOMPILATION.md` + `docs/reverse/PARITY.md`.
2. `cd /PATH/TO/PROJECT && export PATH=$HOME/.cargo/bin:$PATH`.
3. `cargo test --workspace` para confirmar que el árbol sigue sano.
4. Probar `dist/NovaLinux-0.1.0-x86_64.AppImage` con el mando conectado.
5. Continuar por la lista de la sección 7.
