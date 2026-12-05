# Nova Linux

*Native Linux port of [NovaHub](https://github.com/otaviossousa/NovaHub), the free GameSir Nova Lite tester by Otavio Sousa. The original is a C#/.NET WPF application for Windows 10/11; this port keeps its behaviour and artwork and replaces the platform layer with evdev/gilrs, hidraw and sysfs.*

**Aplicación de solo lectura con respecto al controlador:** nunca escribe reportes de salida o características, nunca envía un handshake y nunca cambia la configuración del controlador.

## Características

- Valores en vivo de botones, ejes, gatillos y D-pad para hasta cuatro controladores.
- Dibujo vectorial del controlador con resaltado de botones y trails de 90 puntos.
- Pruebas de precisión y circularidad (1800 puntos grabados, 72 sectores, interpolados como máximo cada π/2, radio mínimo 0.25).
- Vibración temporal y continua a través de force feedback de Linux.
- Categoría de batería y badge de conexión (cable USB, dongle 2.4 GHz, Bluetooth, USB sin resolver).
- Nueve temas originales y lenguajes pt-BR/en-US/es-AR.
- `novahub-probe`: un CLI headless para inventario/monitor de diagnósticos.

## Workspace

```
crates/novahub-core      modelo portátil, decoders, state machine de monitor
crates/novahub-platform  gilrs/evdev, hidraw, sysfs, force feedback
crates/novahub-probe     CLI headless (list, monitor, capture)
crates/novahub           escritorio egui/eframe

assets/                  arte MIT original
packaging/               AppImage, .desktop, reglas udev
docs/reverse/            reporte de descompilación y ledger C# → Rust
```

## Build and run

```sh
# Rust 1.85+ (tested with 1.100.1)
cargo build --workspace
cargo test --workspace

# Desktop application
cargo run -p novahub

# Headless diagnostics
cargo run -p novahub-probe -- list
cargo run -p novahub-probe -- monitor 5
cargo run -p novahub-probe -- capture /dev/hidraw5 5
```

La GUI se abre en la página de test. `F1` regresa a la página de test y `F2` abre la página de ajustes.

## Permissions

Leer el canal vendor (`/dev/hidraw*`) necesita un ACL o una regla udev. Instala la regla bundled una vez:

```sh
sudo install -Dm644 packaging/90-novahub.rules /etc/udev/rules.d/90-novahub.rules
sudo udevadm control --reload-rules
sudo udevadm trigger
```

Luego vuelve a conectar el controlador. Sin la regla, el camino XInput/evdev aún funciona, pero los modos Switch/DS4/Android HID y el canal vendor no son legibles.

## AppImage

```sh
./packaging/build-appimage.sh
# dist/NovaLinux-0.1.0-x86_64.AppImage
```

El script compila el binario release, monta un AppDir, descarga `appimagetool` en el primer uso y produce el AppImage. La regla udev queda incluida dentro del AppImage en `usr/lib/udev/rules.d/90-novahub.rules`; todavía debe instalarse por el usuario porque pertenece a `/etc`.

## Alcance y limitaciones

- El porcentaje de batería solo se muestra cuando Linux expone una fuente validada (fuerza HID Battery Strength estándar, reporte de entrada Switch o estimación DS4). El camino XInput a través del receptor 2.4 GHz no lo expone, por lo que la UI muestra el estado original "?" en lugar de inventar un valor.
- El canal vendor solo se observa. Solicitar reportes de batería/feature vendor implicaría escribir en el dispositivo, lo que el original explícitamente no hace.
- La vibración usa la interfaz de force feedback del kernel. Controladores que no exponen dispositivo FF muestran los botones pero no pueden vibrar.

## Screenshots

![Página de test](assets/screenshots/test-page.png)
![Configuración](assets/screenshots/settings.png)
![Mando conectado](assets/screenshots/connected.png)

## License

MIT. Ver [LICENSE](LICENSE) y [NOTICE](NOTICE). Copyright original (c) 2026 Otavio Sousa. La geometría del controlador, glifos y arte provienen del repositorio original.

---

## English

*Native Linux port of [NovaHub](https://github.com/otaviossousa/NovaHub), the free GameSir Nova Lite tester by Otavio Sousa. The original is a C#/.NET WPF application for Windows 10/11; this port keeps its behaviour and artwork and replaces the platform layer with evdev/gilrs, hidraw and sysfs.*

**Read-only with respect to the controller:** it never writes output or feature reports, never sends a handshake, and never changes the controller configuration.

## Features

- Live button, axis, trigger and D-pad values for up to four controllers.
- Vector controller drawing with button highlights and 90-point stick trails.
- Precision and circularity tests (1800-point recording, 72 sectors, interpolated at most every π/2, minimum radius 0.25).
- Timed and continuous vibration through Linux force feedback.
- Battery category and connection badge (USB cable, 2.4 GHz dongle, Bluetooth, unresolved USB).
- The nine original themes and pt-BR/en-US/es-AR languages.
- `novahub-probe`: a headless inventory/monitor CLI for diagnostics.

## Workspace

```
crates/novahub-core      portable model, decoders, monitor state machine
crates/novahub-platform  gilrs/evdev, hidraw, sysfs, force feedback
crates/novahub-probe     headless CLI (list, monitor, capture)
crates/novahub           egui/eframe desktop application

assets/                  original MIT artwork
packaging/               AppImage, .desktop, udev rules
docs/reverse/            decompilation report and C# → Rust ledger
```

## Build and run

```sh
# Rust 1.85+ (tested with 1.100.1)
cargo build --workspace
cargo test --workspace

# Desktop application
cargo run -p novahub

# Headless diagnostics
cargo run -p novahub-probe -- list
cargo run -p novahub-probe -- monitor 5
cargo run -p novahub-probe -- capture /dev/hidraw5 5
```

The GUI opens on the test page. `F1` returns to the test page and `F2` opens the settings page.

## Permissions

Reading the vendor channel (`/dev/hidraw*`) needs an ACL or a udev rule. Install the bundled rule once:

```sh
sudo install -Dm644 packaging/90-novahub.rules /etc/udev/rules.d/90-novahub.rules
sudo udevadm control --reload-rules
sudo udevadm trigger
```

Then reconnect the controller. Without the rule, the XInput/evdev path still works, but Switch/DS4/Android HID modes and the vendor channel are not readable.

## AppImage

```sh
./packaging/build-appimage.sh
# dist/NovaLinux-0.1.0-x86_64.AppImage
```

The script builds the release binary, stages an AppDir, downloads `appimagetool` on first use, and produces the AppImage. The udev rule is included inside the AppImage at `usr/lib/udev/rules.d/90-novahub.rules`; it must still be installed by the user because it belongs to `/etc`.

## Scope and limitations

- Battery percentage is only shown when Linux exposes a validated source (standard HID Battery Strength, Switch input report or DS4 estimate). The XInput path through the 2.4 GHz receiver does not expose it, so the UI shows the original "?" state instead of inventing a value.
- The vendor channel is only observed. Requesting vendor battery/feature reports would require writing to the device, which the original explicitly does not do.
- Vibration uses the kernel force-feedback interface. Controllers that expose no FF device show the buttons but cannot vibrate.

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Original copyright (c) 2026 Otavio Sousa. The controller geometry, glyphs and artwork come from the original repository.

## Screenshots

![Test page](assets/screenshots/test-page.png)
![Settings](assets/screenshots/settings.png)
![Connected controller](assets/screenshots/connected.png)