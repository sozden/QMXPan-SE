# QMXPan Special Edition

A low-cost panadapter for the **QRP Labs QMX / QMX+** transceiver, running on the
**Waveshare ESP32-S3-Touch-LCD-4.3** (800×480 touch display). The board plugs into the
QMX's USB port, reads its I/Q audio and CAT port, and shows a live spectrum and waterfall.
Tap the spectrum to tune the radio.

*Türkçe: [README.tr.md](README.tr.md)*

> **Dedicated to Hans Summers, G0UPL, designer of the QMX.**
> The whole interface is built on the QMX's own two-line dot-matrix LCD, carried over to a
> graphic display.

This is the special edition of [QMXPan](https://github.com/sozden/QMXPan), which keeps the
original look. Both run on the same board and store their settings in the same way, so you can
switch from one to the other without erasing the board.

![QMXPan in a 3D-printed case on top of a QMX+](docs/photos/qmxpan-se-on-qmx-plus.jpg)

![QMXPan screens](docs/screens/overview.png)

## Features

| | Full | Lite |
|---|:-:|:-:|
| Spectrum + waterfall, zoom ×1…×16, tap/drag to tune | ✓ | ✓ |
| Dot-matrix LCD look in four colour schemes: QMX, Full LCD, Night, Color | ✓ | ✓ |
| Peak hold line and band-plan strip (simplified IARU Region 1) | ✓ | ✓ |
| Band buttons with per-band frequency memory, modes (LSB/USB/CW/DIGI/AM) | ✓ | ✓ |
| Frequency keypad and 12 memory channels (frequency + mode) | ✓ | ✓ |
| The QMX's own S-meter; power and SWR while you transmit | ✓ | ✓ |
| CW decoder, FT8 decoder (list and waterfall labels) | ✓ | ✓ |
| METERS page: analog SWR / S-meter / power meters | ✓ | ✓ |
| UTC clock | internet (NTP) | set by hand, auto-trimmed by FT8 |
| WiFi, web settings page, firmware update over WiFi | ✓ | – |
| DX cluster spots on the spectrum | ✓ | – |
| PROPAGATION page (solar data, day/night map) | ✓ | – |

**Which one should I choose?**
- **Full** if you have WiFi where you operate.
- **Lite** for portable / field use with no WiFi.

Lite does not start any WiFi at all. That leaves more memory free and gives a simpler start-up.

## What you need

- QRP Labs QMX or QMX+ with firmware that has I/Q mode (CAT command `Q9`).
- Waveshare **ESP32-S3-Touch-LCD-4.3** (8 MB PSRAM; both the 16 MB and the older
  8 MB flash versions, from firmware 0.16.2 on).
- USB cable: the board's **USB OTG** port goes to the QMX's USB port. The board's
  other USB port (UART) is only used for installing the firmware.
- 5 V power for the board.

> **QMX+ owners:** use the firmware made for the QMX+. The plain-QMX firmware on a QMX+
> refuses some bands; QMXPan then shows *"QMX: xx m not available"*.

### Suggested case

The [ESP32-S3 4.3" LCD Case](https://www.printables.com/model/1690244-esp32-s3-43-lcd-case)
on Printables fits the Waveshare board well and leaves both USB ports reachable from the side.
It sits nicely on top of a QMX+ (photo above). The case is designed by
[Andrei S. (@AndreiS_406073)](https://www.printables.com/@AndreiS_406073) and released into
the public domain (CC0). It is not part of QMXPan. Thanks, Andrei!

## Installing

### Easiest: from the browser

1. Open the **[installer page](https://sozden.github.io/QMXPan-SE/)** in Chrome or Edge on a computer.
2. Connect the board's **UART** USB port to the computer.
3. Click **Install Full** or **Install Lite**, choose the serial port, and confirm.

On a first install, tick **Erase device**. When updating, leave it unticked: your WiFi,
callsign and settings are kept.

### By hand

Download `qmxpan-se-full-<version>.bin` or `qmxpan-se-lite-<version>.bin` from the
[Releases](https://github.com/sozden/QMXPan-SE/releases) page and write it at address `0x0`:

```bash
espflash write-bin 0x0 qmxpan-se-full-0.16.2.bin
```

or

```bash
esptool.py --chip esp32s3 write_flash 0x0 qmxpan-se-full-0.16.2.bin
```

This single-file image also clears the stored settings.

## First start

1. Connect the board to the QMX, then power the board.
2. **Switch the QMX's 12 V off and on once.** The QMX only enumerates on USB after a power cycle.
   QMXPan retries the USB port by itself. When QMXPan restarts on its own (WiFi saved, firmware
   update), it first switches the QMX off: hold the QMX's VOL knob to switch it on again.
   If the board simply loses power, power-cycle the QMX as above.
3. **Full:** the board opens a WiFi network called `QMXPan-Setup`.
   1. Join it.
   2. Browse to `http://192.168.71.1`.
   3. Enter your home WiFi name and password.
   4. Once the board restarts, its IP address is shown at the top for a few seconds, and later under **MENU → ABOUT**.
      Open that address for settings:
      - callsign and DX cluster
      - locator for the map
      - spectrum level calibration
      - firmware update
4. **Lite (or Full without WiFi):**
   1. Tap the clock at the top right (**set time**).
   2. Type your callsign.
   3. Set the hours and minutes to the *next* minute of an accurate clock.
   4. Press **SET TIME** exactly when that clock's seconds reach :00.

   FT8 decoding then trims the clock automatically.

The same window is also under **MENU → STATION**.

## Screens

| | |
|---|---|
| ![Main screen](docs/screens/pan.png) **Main screen:** 48 kHz spectrum and waterfall | ![FT8 list](docs/screens/ft8-list.png) **FT8 list:** decodes, with callsigns on the spectrum |
| ![FT8 waterfall](docs/screens/ft8-waterfall.png) **FT8 waterfall:** the FT8 sub-band at ×16 | ![CW decoder](docs/screens/cw.png) **CW decoder** |
| ![Band window](docs/screens/band.png) **Band window** | ![Display settings](docs/screens/display.png) **Display settings** |
| ![Callsign and clock](docs/screens/station.png) **Callsign & clock** | ![Meters](docs/screens/meters.png) **METERS page** |
| ![Frequency keypad](docs/screens/keypad.png) **Frequency keypad** | ![Mode window](docs/screens/mode.png) **Mode window** |
| ![Menu](docs/screens/menu.png) **Menu:** the spectrum stays live above it | ![Memories](docs/screens/memory.png) **Memories** |
| ![Propagation](docs/screens/prop.png) **PROPAGATION page** (Full) | ![About](docs/screens/about.png) **About** |
| ![Full LCD colours](docs/screens/skin-full-lcd.png) **Full LCD colours** | ![Night colours](docs/screens/skin-night.png) **Night colours** |
| ![Color scheme](docs/screens/skin-color.png) **Color scheme** | ![FT8 waterfall in Color](docs/screens/ft8-color.png) **FT8 waterfall in Color** |

## Using it

- **Tap or drag** on the spectrum or waterfall to tune. A short tap on an FT8/DX label tunes to that station.
- Tap the **frequency** to type one in: `14.074` is MHz, `14074` is kHz.
- Tap the **last three digits** of the frequency to change the tuning step. As on the QMX, an
  underline marks the digit: 1 kHz, 100 Hz or 10 Hz.
- **BAND** and **MODE** (or the mode at the top) open the band and mode windows.
- **MENU → MEMORIES** holds 12 channels. Tap an empty one to store the current frequency and mode.
- **ZOOM** steps ×1 → ×2 → ×4 → ×8 → ×16.
- **FT8** steps through: list → waterfall with labels → off. The waterfall view zooms to the FT8 sub-band.
- **CW** shows the CW decoder.
- **MENU → DISPLAY → Colors** picks the look: **QMX** (lit LCD on top, dark spectrum),
  **Full LCD** (the whole screen is lit), **Night** (dark everywhere) or **Color** (same letters, full colour).
- **MENU** also has the METERS page (or tap the S-meter), DISPLAY settings, STATION and, on Full,
  the PROPAGATION page.
- The strip under the spectrum is the band plan: dotted is CW, dashed digital, solid phone,
  thick beacons (in **Color** the parts have different colours instead). It is simplified; always check your own licence and national plan.
- While the QMX transmits, the S-meter changes to power and SWR ("!" above 2, inverted above 3).
  QMXPan itself never makes the QMX transmit.
- **AM** listens to AM broadcasts, e.g. the 41 m band (7.2–7.45 MHz). It needs QMX firmware
  1_04_001 or later, where QRP Labs added AM as an experimental, receive-only mode with a
  3.2 kHz filter. Tap a carrier to tune to it in 1 kHz steps; the audio comes from the QMX.

## Updating

- **Full:** on the board's web page, choose `qmxpan-se-full-ota-<version>.bin` and press **Upload**.
  If the first attempt drops the connection, the page retries by itself.
- **Lite:** use the installer page again, leaving *Erase device* unticked.

## Building from source

- Rust `esp` toolchain ([espup](https://github.com/esp-rs/espup)), `ldproxy` and `espflash`.
- ESP-IDF v5.4.2 is downloaded automatically by `esp-idf-sys`.

```bash
cargo build --release
```

```bash
cargo build --release --no-default-features
```

The first command builds Full; the second builds Lite. `tools/package.ps1` builds both
and writes all release files to `dist/`.

> `sdkconfig.defaults` holds an absolute path to `partitions.csv`
> (`CONFIG_PARTITION_TABLE_CUSTOM_FILENAME`). Change it to your checkout path.

## Thanks

- **TA2GY Cem Karagöz** and **TA7MVL Mevlüt Zengin**, for their suggestions and contributions.

## Credits

- [ft8_lib](https://github.com/kgoba/ft8_lib) by Karlis Goba (MIT): FT8 decoding.
- Solar data: [N0NBH, hamqsl.com](https://www.hamqsl.com/solar.html) (Full only).
- Map: [Natural Earth](https://www.naturalearthdata.com/) (public domain).
- Espressif ESP-IDF and the esp-rs crates.
- Suggested case: [ESP32-S3 4.3" LCD Case](https://www.printables.com/model/1690244-esp32-s3-43-lcd-case) by Andrei S. (CC0).

QMX and QMX+ are products of QRP Labs. QMXPan is an independent project and is not
affiliated with QRP Labs.

## License

MIT, see [LICENSE](LICENSE). The bundled ft8_lib (`components/ft8_lib`) keeps its own MIT license.
