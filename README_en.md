# table2img · Cross-platform prototype (Rust + egui)

> Language: **[English](README_en.md)** · [简体中文](README.md)

[![Bilibili](https://img.shields.io/badge/Bilibili-%E4%BA%91%E6%A8%B1%E6%A2%A6%E6%B5%B7-FB7299?logo=bilibili&logoColor=white)](https://space.bilibili.com/385101157)

A small tool that renders an .xlsx worksheet **pixel-faithfully** into a high-resolution PNG.
This repository is the **cross-platform prototype** of the Windows-only table2img
(native Win32/GDI, ~423 KB exe): the data layer is the same pure-Rust code, while the
rendering stack becomes **tiny-skia (rectangles/borders) + cosmic-text (text layout and
rasterization)**, and the shell becomes **egui/eframe (window, drag & drop, preview) +
arboard (clipboard image)**.

![preview](docs/preview.png)

> Win11 Fluent UI (self-drawn title bar, light Mica, system corner rounding). Design mockup: [docs/design/table2img-egui-fluent.html](docs/design/table2img-egui-fluent.html) · [full-page screenshot](docs/design/preview.png)


## Why this prototype

The original build is bound to Win32/GDI and therefore Windows-only; the research conclusion
was "keep Rust, use egui/eframe for the GUI". This prototype answers one key question first:
**after replacing the rendering stack, does a Chinese spreadsheet still line up with WPS?**

Answer: **yes** (measured on Windows, error <= 0.5px@1x).

## Measured alignment (Windows, 2x output)

| Compared against | Metric | Result |
| --- | --- | --- |
| WPS COM column widths / row heights | per-column, per-row pixel conversion | 14/14 columns, 28/28 rows **identical** |
| Worksheet PNG exported by WPS itself (screen rendering) | glyph ink dx / dy | dx median +1px, dy median **0px** (<=0.5px@1x) |
| Old GDI build (same methodology) | dx / dy | dx 0px, dy +1px@2x |
| This prototype vs old GDI build | dx / dy | dx median 0px (<=1px), dy median -1px@2x |

See "Comparison scripts" below to reproduce.

## Features

- **Drag & drop to convert**: drop an .xlsx into the window -> a same-named .png appears next
  to it -> preview inside the window
- **Auto-fit preview**: the preview scales to the available area; switch to "original size" and
  zoom with +/- (scrollbars appear when it overflows)
- **Copy image**: writes the full-resolution RGBA image to the clipboard, so you can paste
  directly into chat apps or documents
- **Open image**: opens the generated PNG in the system default image viewer
- **Faithful worksheet reproduction**: merged cells, solid fills (including theme-color tint),
  fonts (size/bold/color), borders, horizontal/vertical alignment, number formats, built-in
  formula evaluation
- **Geometry matches Excel/WPS**
  - Column width: px = floor((256*w + floor(128/MDW)) / 256 * MDW), where MDW is the widest
    digit width (0-9) of the Normal style font
  - Row height: only a row height carrying customHeight counts; pt -> px floors
  - Theme colors: tint applied on HSL lightness
- **Bilingual UI**: switch between Chinese and English with the button at the top right;
  status messages, image info and the window title update instantly. You can also pick a
  language at startup with `--lang en` (or `--lang zh`)
- **Win11 Fluent UI**: a self-drawn title bar (minimize / maximize / close, all hand-drawn
  vector glyphs) over a light Mica body with the system accent color; the window is frameless
  yet keeps the Windows 11 system corner rounding, and has a drag grip at the bottom-right
  corner for resizing
- **Author badge**: the bottom-right of the window embeds the very same shields.io Bilibili badge
  used on this page (dark segment with the little TV icon + “Bilibili”, pink segment with
  “云樱梦海”); click it to open the profile
- **CLI** (no window, for batch jobs and scheduled tasks)
  - render mode: PNG + layout JSON (column bounds, row bounds, per-cell text positions)
  - selftest mode: image + clipboard + self-check JSON

## Build

Requires a Rust toolchain. On Windows this repository pins the **MSVC** toolchain (see
rust-toolchain.toml):

~~~powershell
cargo +stable-x86_64-pc-windows-msvc build --release --manifest-path <this directory>
~~~

> Why not the default gnu toolchain: gnu works on machines that have binutils installed, but
> on machines without it the build dies with "error calling dlltool" while compiling
> parking_lot_core - switching to MSVC fixes it.

Output: target/release/table2img-egui.exe (same name without extension on Linux/macOS).

## Usage

~~~powershell
# Window mode (optionally pass an xlsx path: converts and previews on startup)
./target/release/table2img-egui [book.xlsx]

# Headless render + layout JSON export
./target/release/table2img-egui --render book.xlsx --scale 2 --out out.png --layout out.json

# Self test: image + clipboard + JSON
./target/release/table2img-egui --selftest book.xlsx result.json
~~~

> Release builds on Windows are **GUI subsystem** binaries: double-clicking does not spawn a
> console window. The side effect is that stdout is unavailable, so every CLI mode writes its
> result to a file (next to the output file when no path is given).

## Comparison scripts (how the WPS alignment is verified)

| Script | Purpose |
| --- | --- |
| scripts/compare_wps_png.py | Compares glyph ink positions cell by cell against the **worksheet PNG exported by WPS itself** (screen rendering) - the recommended reference |
| scripts/compare_png.py | Compares two rendered images against each other (prototype vs old GDI build) |
| scripts/compare_wps.py | Compares against a WPS **print PDF** (printing rescales the page and draws borders inside the cells - reference only) |

~~~powershell
python scripts/compare_wps_png.py --ours egui.png --wps wps.png --layout layout.json --scale 2
~~~

## Download

The Releases page ships a ready-to-run Windows build (static CRT, no VC runtime required):

- **v0.3.0 (latest)**: https://github.com/yymhai/table2img-egui/releases/tag/v0.3.0 -- Win11 Fluent UI (light theme, system rounded corners, bilingual, embedded Bilibili badge)
  - table2img-egui.exe (4,596,224 bytes)
  - drag-drop-egui.bat (drag & drop batch conversion script)
- v0.2.0: https://github.com/yymhai/table2img-egui/releases/tag/v0.2.0 -- bilingual UI
- v0.1.0: https://github.com/yymhai/table2img-egui/releases/tag/v0.1.0 -- first Rust + egui prototype

> The repository is public and the release assets can be downloaded directly. SHA-256 of the
> v0.3.0 exe: e63296ba3d1b16bd3eb965c23c48e17204f6a135ba608d5535c1bfa4ab223acc

## Layout

~~~
src/main.rs        Rendering layer + CLI (calls the data layer, writes the PNG)
src/gui.rs         egui window: title bar / toolbar / status area / auto-fit preview / zoom bar
src/xlsx.rs        Pure-Rust data layer: zip/XML/styles/theme/worksheet/formula evaluation
                   (extracted from the Win32 build)
src/png.rs         PNG encoder (pure Rust, only depends on flate2)
scripts/           Cell-by-cell comparison scripts against WPS
examples/          Minimal reproductions (glyph bitmap debugging)
extract_core.py    Script that regenerates src/xlsx.rs from the old main.rs
~~~

## Known limitations

- .xlsx only (no .xls/.csv), and only the first worksheet is rendered
- Limited formula support: arithmetic, parentheses, cell references, SUM(range)
- Text always uses Microsoft YaHei (cosmic-text + fontdb loading msyh.ttc); macOS/Linux need a
  local CJK font instead
- cosmic-text advances text without hinting, so glyphs are about 1px@2x narrower than GDI/WPS;
  WPS clips overflowing text while this implementation shrinks the font size instead
- Only solid fills are reproduced; default grey gridlines are not drawn

## Release and distribution

- **Static CRT build** (no VC runtime, single-file distribution):
  ~~~powershell
  $env:RUSTFLAGS='-C target-feature=+crt-static'
  cargo +stable-x86_64-pc-windows-msvc build --release --manifest-path <this directory>
  ~~~
  About 4.5 MB (the dynamic-CRT build is 4.4 MB; rendered output is pixel-identical apart from
  fewer than 300 anti-aliased pixels).
- **Drag & drop batch conversion** (drop .xlsx files onto the bat icon): the script locates the
  exe with a wildcard so that a Chinese path inside the .bat cannot be garbled by a different
  code page; it passes --no-layout so no stray layout JSON is left next to the image.
- **Releases are GUI subsystem**: double-clicking opens no console window; all CLI results are
  written to files (stdout is unavailable).

## Author

[![Bilibili](https://img.shields.io/badge/Bilibili-%E4%BA%91%E6%A8%B1%E6%A2%A6%E6%B5%B7-FB7299?logo=bilibili&logoColor=white)](https://space.bilibili.com/385101157)

Bilibili profile: [云樱梦海](https://space.bilibili.com/385101157)
