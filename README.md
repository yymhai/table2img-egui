# table2img · 跨平台原型（Rust + egui）

> 语言 / Language: **[简体中文](README.md)** · [English](README_en.md)

[![Bilibili](https://img.shields.io/badge/Bilibili-%E4%BA%91%E6%A8%B1%E6%A2%A6%E6%B5%B7-FB7299?logo=bilibili&logoColor=white)](https://space.bilibili.com/385101157)

把 .xlsx 工作表**原样**渲染成高清 PNG 的小工具。本仓库是 Windows 版 table2img
（原生 Win32/GDI，exe 约 423 KB）的**跨平台原型**：数据层复用同一套纯 Rust 代码，
渲染层换成 **tiny-skia（矩形/边框）+ cosmic-text（文本排版与栅格化）**，
外壳换成 **egui/eframe（窗口、拖放、预览）+ arboard（剪贴板图片）**。

![preview](docs/preview.png)

> Win11 Fluent 界面（自绘标题栏 + 浅色 Mica + 系统圆角）。设计稿：[docs/design/table2img-egui-fluent.html](docs/design/table2img-egui-fluent.html) · [整页截图](docs/design/preview.png)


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
- **界面中英双语**：标题栏右侧按钮一键切换（中文 / EN），状态提示、图片信息、窗口标题随语言即时更新；
  也可在启动时用 `--lang en`（或 `--lang zh`）指定语言
- **Win11 Fluent 界面**：自绘标题栏（最小化 / 最大化 / 关闭，图形手绘）+ 浅色 Mica 主体 + 系统蓝强调色；无系统边框但保留 Windows 11 系统圆角，右下角拖拽把手可调窗口大小
- **作者徽章**：窗口底栏右侧直接嵌 GitHub 同款 shields.io B 站徽章（左深灰「小电视 + Bilibili」/ 右粉色「云樱梦海」），点击打开个人主页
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

- **v0.3.0（最新）**：https://github.com/yymhai/table2img-egui/releases/tag/v0.3.0 —— Win11 Fluent 界面（浅色、系统圆角、中英双语、内嵌 B 站徽章）
  - table2img-egui.exe（4,596,224 字节）
  - drag-drop-egui.bat（拖放批量转换脚本）
- v0.2.0：https://github.com/yymhai/table2img-egui/releases/tag/v0.2.0 —— 中英双语界面
- v0.1.0：https://github.com/yymhai/table2img-egui/releases/tag/v0.1.0 —— 首个 Rust + egui 原型

> 仓库为公开仓库，Release 附件可直接下载。v0.3.0 exe 的 SHA-256：
> e63296ba3d1b16bd3eb965c23c48e17204f6a135ba608d5535c1bfa4ab223acc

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

## 作者 / Author

[![Bilibili](https://img.shields.io/badge/Bilibili-%E4%BA%91%E6%A8%B1%E6%A2%A6%E6%B5%B7-FB7299?logo=bilibili&logoColor=white)](https://space.bilibili.com/385101157)

B 站主页：[云樱梦海](https://space.bilibili.com/385101157)
