# table2img · 跨平台原型（Rust + egui）

把 .xlsx 工作表**原样**渲染成高清 PNG 的小工具。本仓库是 Windows 版 table2img
（原生 Win32/GDI，exe 约 423 KB）的**跨平台原型**：数据层复用同一套纯 Rust 代码，
渲染层换成 **tiny-skia（矩形/边框）+ cosmic-text（文本排版与栅格化）**，
外壳换成 **egui/eframe（窗口、拖放、预览）+ arboard（剪贴板图片）**。

![preview](docs/preview.png)

## 为什么做这个

原版绑定 Win32/GDI，只能在 Windows 上跑；调研结论是「继续用 Rust，GUI 首选 egui/eframe」。
这个原型先回答一个关键问题：**换了渲染栈之后，中文表格的还原度还能和 WPS 对齐吗？**

答案：**能**（Windows 实测，误差 ≤ 0.5px@1x）。

## 实测对齐数据（Windows，2 倍输出）

| 比对对象 | 指标 | 结果 |
| --- | --- | --- |
| WPS COM 列宽/行高 | 逐列逐行换算像素 | 14/14 列、28/28 行**全等** |
| WPS 自己导出的工作表 PNG（屏幕渲染） | 文字墨迹 dx / dy | dx 中位 +1px、dy 中位 **0px**（≤0.5px@1x） |
| 旧 GDI 版（同口径对照） | dx / dy | dx 0px、dy +1px@2x |
| 本原型 vs 旧 GDI 版 | dx / dy | dx 中位 0px（≤1px）、dy 中位 −1px@2x |

复现命令见下方「比对脚本」。

## 功能

- **拖放即转**：把 .xlsx 拖进窗口 → 同目录生成同名 .png → 窗口内预览
- **自动适配窗口**：预览按可用区域等比缩放，可切「原始大小」并用 ± 缩放（超出即出滚动条）
- **复制图片**：原分辨率 RGBA 写入剪贴板，可直接 Ctrl+V 粘贴到聊天/文档
- **打开图片**：用系统默认看图程序打开生成的 PNG
- **原样还原工作表**：合并单元格、纯色填充（含主题色 tint）、字体（字号/粗体/颜色）、
  边框、水平/垂直对齐、数字格式、公式内置求值
- **渲染口径与 Excel/WPS 一致**
  - 列宽：px = floor((256*w + floor(128/MDW)) / 256 * MDW)，MDW 取 Normal 字体 0-9 的最大数字宽
  - 行高：只认带 customHeight 的 ht，pt → px 向下取整
  - 主题色：在 HSL 亮度上应用 tint
- **CLI**（无窗口，便于批处理/定时任务）
  - render 模式：出 PNG + 布局 JSON（列边界、行边界、每格文字位置）
  - selftest 模式：出图 + 写剪贴板 + 自检 JSON

## 构建

依赖 Rust 工具链。Windows 上本仓库固定用 **MSVC** 工具链（见 rust-toolchain.toml）：

~~~powershell
cargo +stable-x86_64-pc-windows-msvc build --release --manifest-path <本目录>
~~~

> 为什么不用默认的 gnu 工具链：装了 binutils 的机器上 gnu 也能编；没装的机器会在
> parking_lot_core 阶段报 error calling dlltool，换 MSVC 即可。

产物：target/release/table2img-egui.exe（Linux/macOS 同名无后缀）。

## 用法

~~~powershell
# 窗口模式（可带 xlsx 路径，启动即转换并预览）
./target/release/table2img-egui [book.xlsx]

# 无窗口渲染 + 导出布局 JSON
./target/release/table2img-egui --render book.xlsx --scale 2 --out out.png --layout out.json

# 自检：出图 + 剪贴板 + JSON
./target/release/table2img-egui --selftest book.xlsx result.json
~~~

> release 构建在 Windows 上是 **GUI 子系统**：双击不会弹 cmd 窗口；副作用是 stdout 不可用，
> 所以 CLI 模式的结果都写文件（不指定路径时写在输出文件旁边）。

## 比对脚本（怎么验证与 WPS 对齐）

| 脚本 | 用途 |
| --- | --- |
| scripts/compare_wps_png.py | 与 **WPS 自己导出的工作表 PNG**（屏幕渲染）逐格比对文字墨迹位置 —— 推荐口径 |
| scripts/compare_png.py | 两张渲染图互比（原型 vs 旧 GDI 版） |
| scripts/compare_wps.py | 与 WPS **打印 PDF** 比对（打印会整体缩放且边框画在格内，仅作参考） |

~~~powershell
python scripts/compare_wps_png.py --ours egui.png --wps wps.png --layout layout.json --scale 2
~~~

## 下载

Releases 页有可直接运行的 Windows 版（静态 CRT，免装 VC 运行库）：

- v0.1.0：https://github.com/yymhai/table2img-egui/releases/tag/v0.1.0
  - table2img-egui.exe（4,549,632 字节）
  - drag-drop-egui.bat（拖放批量转换脚本）

> 仓库为公开仓库，Release 附件可直接下载。exe 的 SHA-256：
> 9d213b0b9de02beb27f5db0f551cfdb13bb8c31e8b4e52a84ac0cd4bb80c4db3

## 目录

~~~
src/main.rs        渲染层 + CLI（调用数据层、输出 PNG）
src/gui.rs         egui 窗口：标题栏 / 工具条 / 状态区 / 自适应预览 / 缩放条
src/xlsx.rs        纯 Rust 数据层：zip/XML/样式/主题/工作表/公式求值（自 Win32 版抽出）
src/png.rs         PNG 编码（纯 Rust，只依赖 flate2）
scripts/           与 WPS 的逐格比对脚本
examples/          最小复现（字形位图调试）
extract_core.py    由旧版 main.rs 重新生成 src/xlsx.rs 的脚本
~~~

## 已知限制

- 只支持 .xlsx（不支持 .xls/.csv），只渲染第一个工作表
- 公式支持有限：四则运算、括号、单元格引用、SUM(区域)
- 文本统一用微软雅黑（cosmic-text + fontdb 加载 msyh.ttc）；macOS/Linux 需换成当地中文字体
- cosmic-text 的推进宽度无 hinting，文本比 GDI/WPS 窄约 1px@2x；WPS 会裁切溢出文本，本实现改为缩小字号
- 只还原纯色填充，不绘制默认灰色网格线

## 发布与分发

- **静态 CRT 构建**（免装 VC 运行库，单文件可分发）：
  ~~~powershell
  $env:RUSTFLAGS='-C target-feature=+crt-static'
  cargo +stable-x86_64-pc-windows-msvc build --release --manifest-path <本目录>
  ~~~
  产物约 4.5 MB（动态 CRT 版 4.4 MB，渲染输出逐像素一致，差异 < 300 个抗锯齿像素）。
- **拖放批量转换**（把 .xlsx 拖到 bat 图标上）：脚本用通配符定位 exe，避免 bat 内出现中文路径导致不同代码页乱码；
  转换用 --no-layout，不会在图片旁边留下多余的布局 JSON。
- **release 是 GUI 子系统**：双击不弹 cmd 窗口；CLI 结果一律写文件（stdout 不可用）。

---

# table2img · Cross-platform prototype (Rust + egui)

A small tool that renders an .xlsx worksheet **pixel-faithfully** into a high-resolution PNG.
This repository is the **cross-platform prototype** of the Windows-only table2img
(native Win32/GDI, ~423 KB exe): the data layer is the same pure-Rust code, while the
rendering stack becomes **tiny-skia (rectangles/borders) + cosmic-text (text layout and
rasterization)**, and the shell becomes **egui/eframe (window, drag & drop, preview) +
arboard (clipboard image)**.

![preview](docs/preview.png)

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

- v0.1.0: https://github.com/yymhai/table2img-egui/releases/tag/v0.1.0
  - table2img-egui.exe (4,549,632 bytes)
  - drag-drop-egui.bat (drag & drop batch conversion script)

> The repository is public and the release assets can be downloaded directly. SHA-256 of the
> exe: 9d213b0b9de02beb27f5db0f551cfdb13bb8c31e8b4e52a84ac0cd4bb80c4db3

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
