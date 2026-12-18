//! 跨平台原型：egui/eframe 外壳 + tiny-skia 矩形渲染 + cosmic-text 文本排版。
//!
//! 目的：验证 Windows 下「中文表格渲染是否与 WPS 对齐」（列宽 / 行高 / 文本位置）。
//! 数据层复用 table2img 的 core（src/xlsx.rs，已去掉 Win32/GDI 绑定）。
//!
//! 用法：
//!   table2img-egui                              打开窗口（拖入 xlsx 即可转换）
//!   table2img-egui --render <xlsx> [--scale N] [--layout out.json]   无窗口渲染
//!   table2img-egui --selftest <xlsx> [out.json]  自检：出图 + 写剪贴板 + 写 JSON
//!
//! release 构建在 Windows 上是 GUI 子系统（双击不弹 cmd 窗口）；
//! 因此 release 下 stdout 不可用，CLI 模式请用 --layout / --out 指定输出文件。

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod gui;
mod i18n;
mod png;
mod png_decode;
mod xlsx;

use std::borrow::Cow;
use std::path::Path;

use png::{encode_png, write_png, Image};
use xlsx::*;

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use tiny_skia::{Color as SkColor, Paint, Pixmap, Rect, Shader, Transform};

// ======================= 字体与排版引擎 =======================

/// 字体候选：Windows 下优先微软雅黑；macOS/Linux 由同名家族（PingFang SC / Noto Sans CJK）兜底。
const FONT_FILES: &[&str] = &[
    "C:/Windows/Fonts/msyh.ttc",
    "C:/Windows/Fonts/msyhbd.ttc",
    "C:/Windows/Fonts/msyhl.ttc",
    "C:/Windows/Fonts/simhei.ttf",
    "C:/Windows/Fonts/simsun.ttc",
];

fn pick_family(db: &fontdb::Database) -> String {
    for face in db.faces() {
        for (fam, _) in &face.families {
            if fam == "Microsoft YaHei" || fam == "微软雅黑" {
                return fam.clone();
            }
        }
    }
    "Microsoft YaHei".to_string()
}

/// 文本引擎：字体库 + 栅格化缓存。
struct Engine {
    fs: FontSystem,
    cache: SwashCache,
    family: Family<'static>,
    family_name: String,
    loaded: Vec<String>,
}

impl Engine {
    fn new() -> Result<Engine, String> {
        let mut db = fontdb::Database::new();
        let mut loaded = Vec::new();
        for f in FONT_FILES {
            if Path::new(f).exists() {
                match db.load_font_file(f) {
                    Ok(_) => loaded.push(format!("{} ok", f)),
                    Err(e) => loaded.push(format!("{} ERR {}", f, e)),
                }
            }
        }
        let family_name = pick_family(&db);
        let fs = FontSystem::new_with_locale_and_db("zh-CN".to_string(), db);
        Ok(Engine {
            fs,
            cache: SwashCache::new(),
            family: Family::Name(Box::leak(family_name.clone().into_boxed_str())),
            family_name,
            loaded,
        })
    }

    /// 单行排版：返回缓冲、推进宽度与上/下伸部（像素）。
    fn prepare(&mut self, text: &str, size_px: f32, bold: bool) -> Prepared {
        let metrics = Metrics::new(size_px, size_px * 1.2);
        let mut buf = Buffer::new(&mut self.fs, metrics);
        buf.set_size(&mut self.fs, None, None);
        let attrs = Attrs::new()
            .family(self.family.clone())
            .metrics(Metrics::new(size_px, size_px * 1.2))
            .weight(if bold { Weight::BOLD } else { Weight::NORMAL });
        buf.set_text(&mut self.fs, text, &attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut self.fs, true);

        let (w, ascent, descent) = match buf.layout_runs().next() {
            Some(run) => {
                let fid = run.glyphs.first().map(|g| g.font_id);
                let (a, d) = match fid {
                    Some(fid) => self.vmetrics(fid, size_px),
                    None => (size_px * 0.8, size_px * 0.2),
                };
                (run.line_w, a, d)
            }
            None => (0.0, size_px * 0.8, size_px * 0.2),
        };
        Prepared { buf, w, ascent, descent }
    }

    /// 字体垂直度量（ascent / descent，像素）。
    fn vmetrics(&mut self, font_id: fontdb::ID, size_px: f32) -> (f32, f32) {
        let fallback = (size_px * 0.8, size_px * 0.2);
        let Some(font) = self.fs.get_font(font_id) else {
            return fallback;
        };
        let m = font.as_swash().metrics(&[]);
        let upem = m.units_per_em as f32;
        if upem <= 0.0 {
            return fallback;
        }
        (m.ascent / upem * size_px, m.descent / upem * size_px)
    }

    /// MDW（Normal 字体 0-9 的最大数字宽，像素）——Excel/WPS 列宽换算的基准。
    fn measure_mdw(&mut self, sz: f64) -> (f64, f64) {
        let px = ((sz * 96.0 / 72.0).round() as f32).max(6.0);
        let mut maxw = 0f32;
        for ch in "0123456789".chars() {
            let p = self.prepare(&ch.to_string(), px, false);
            maxw = maxw.max(p.w);
        }
        ((maxw.round() as f64).max(1.0), maxw as f64)
    }
}

/// 已排好版的文本。
struct Prepared {
    buf: Buffer,
    w: f32,
    ascent: f32,
    descent: f32,
}

// ======================= 渲染 =======================

#[derive(Clone)]
pub struct TextInfo {
    pub cell: String,
    pub text: String,
    pub x: f64,
    pub baseline: f64,
    pub w: f64,
    pub ascent: f64,
    pub descent: f64,
    pub size: f64,
}

pub struct LayoutInfo {
    pub width: i32,
    pub height: i32,
    pub mdw: f64,
    pub mdw_raw: f64,
    pub normal_font: String,
    pub normal_size: f64,
    pub font_family: String,
    pub fonts_loaded: Vec<String>,
    pub xs: Vec<i32>,
    pub ys: Vec<i32>,
    pub texts: Vec<TextInfo>,
}

fn col_letter(mut c: u32) -> String {
    let mut s = String::new();
    while c > 0 {
        let rem = (c - 1) % 26;
        s.insert(0, (b'A' + rem as u8) as char);
        c = (c - 1) / 26;
    }
    s
}

fn col_width(sheet: &Sheet, c: u32) -> f64 {
    for (mi, ma, w) in &sheet.col_ranges {
        if c >= *mi && c <= *ma {
            return *w;
        }
    }
    sheet.default_col_w
}

fn fill_rect(pix: &mut Pixmap, x0: i32, y0: i32, x1: i32, y1: i32, rgb: u32) {
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let color = SkColor::from_rgba8(
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
        255,
    );
    let Some(rect) = Rect::from_xywh(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32) else {
        return;
    };
    let paint = Paint {
        shader: Shader::SolidColor(color),
        anti_alias: false,
        ..Default::default()
    };
    pix.fill_rect(rect, &paint, Transform::identity(), None);
}

/// 把一段文本的位图混到画布上（alpha 混合）。
fn blit_text(
    pix: &mut Pixmap,
    engine: &mut Engine,
    prepared: &Prepared,
    pen_x: f32,
    baseline: f32,
    rgb: u32,
) {
    let (r, g, b) = (
        ((rgb >> 16) & 0xFF) as u32,
        ((rgb >> 8) & 0xFF) as u32,
        (rgb & 0xFF) as u32,
    );
    let (pw, ph) = (pix.width() as i32, pix.height() as i32);
    for run in prepared.buf.layout_runs() {
        for glyph in run.glyphs.iter() {
            let phys = glyph.physical((pen_x, baseline), 1.0);
            let img = match engine.cache.get_image(&mut engine.fs, phys.cache_key) {
                Some(i) => i.clone(),
                None => continue,
            };
            let pl = img.placement;
            let bw = pl.width as usize;
            if bw == 0 {
                continue;
            }
            let bh = img.data.len() / bw;
            let ox = phys.x + pl.left;
            // swash 的 placement.top 以基线向上为正，屏幕坐标向下，所以取负
            let oy = phys.y - pl.top;
            let data = pix.data_mut();
            for row in 0..bh as i32 {
                let y = oy + row;
                if y < 0 || y >= ph {
                    continue;
                }
                for col in 0..bw as i32 {
                    let x = ox + col;
                    if x < 0 || x >= pw {
                        continue;
                    }
                    let a = img.data[row as usize * bw + col as usize] as u32;
                    if a == 0 {
                        continue;
                    }
                    let idx = ((y as usize) * (pw as usize) + x as usize) * 4;
                    let ia = 255 - a;
                    let dr = data[idx] as u32;
                    let dg = data[idx + 1] as u32;
                    let db = data[idx + 2] as u32;
                    data[idx] = ((r * a + dr * ia) / 255).min(255) as u8;
                    data[idx + 1] = ((g * a + dg * ia) / 255).min(255) as u8;
                    data[idx + 2] = ((b * a + db * ia) / 255).min(255) as u8;
                    data[idx + 3] = 255;
                }
            }
        }
    }
}

fn pixmap_to_image(pix: &Pixmap) -> Image {
    let data = pix.data();
    let mut px = Vec::with_capacity(data.len() / 4);
    for chunk in data.chunks_exact(4) {
        px.push(((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32));
    }
    Image {
        w: pix.width() as i32,
        h: pix.height() as i32,
        px,
    }
}

/// 图片转 RGBA 字节（剪贴板 / 预览用）。
pub fn image_to_rgba(img: &Image) -> Vec<u8> {
    let mut out = Vec::with_capacity((img.w * img.h * 4) as usize);
    for p in &img.px {
        out.push(((p >> 16) & 0xFF) as u8);
        out.push(((p >> 8) & 0xFF) as u8);
        out.push((p & 0xFF) as u8);
        out.push(255);
    }
    out
}

/// 渲染 xlsx 第一张工作表为图片（与 table2img 的 GDI 版同口径）。
pub fn render(xlsx_path: &str, scale: i32) -> Result<(Image, LayoutInfo), String> {
    let s = scale.max(1);
    let zip = ZipData::open(xlsx_path)?;
    let theme = load_theme(&zip);
    let styles = load_styles(&zip, &theme);
    let shared = load_shared(&zip);
    let sheet = load_sheet(&zip)?;
    let wb = Wb {
        sheet,
        styles,
        shared,
    };

    let mut engine = Engine::new()?;
    let (mdw, mdw_raw) = engine.measure_mdw(wb.styles.normal_sz);

    let max_r = wb.sheet.max_r.max(1);
    let max_c = wb.sheet.max_c.max(1);
    let mut xs: Vec<i32> = vec![16 * s];
    for c in 1..=max_c {
        let w = col_width(&wb.sheet, c);
        // Excel/WPS: px = floor((256*w + floor(128/MDW)) / 256 * MDW)
        let px = ((256.0 * w + (128.0 / mdw).floor()) / 256.0 * mdw).floor() as i32;
        xs.push(xs.last().unwrap() + px.max(1) * s);
    }
    let mut ys: Vec<i32> = vec![16 * s];
    for r in 1..=max_r {
        let h = wb.sheet
            .row_heights
            .get(&r)
            .copied()
            .unwrap_or(wb.sheet.default_row_h);
        ys.push(
            ys.last().unwrap()
                + (h * 96.0 / 72.0 + 1e-6).floor() as i32 * s,
        );
    }
    let wpx = *xs.last().unwrap() + 16 * s;
    let hpx = *ys.last().unwrap() + 16 * s;

    let mut pix = Pixmap::new(wpx as u32, hpx as u32).ok_or("canvas creation failed")?;
    fill_rect(&mut pix, 0, 0, wpx, hpx, 0xFFFFFF);

    // 合并 map
    let mut anchor_of: std::collections::HashMap<(u32, u32), (u32, u32)> =
        std::collections::HashMap::new();
    let mut merge_ext: std::collections::HashMap<(u32, u32), (u32, u32)> =
        std::collections::HashMap::new();
    for &(r1, c1, r2, c2) in &wb.sheet.merges {
        merge_ext.insert((r1, c1), (r2, c2));
        for rr in r1..=r2 {
            for cc in c1..=c2 {
                anchor_of.insert((rr, cc), (r1, c1));
            }
        }
    }
    let is_anchor = |r: u32, c: u32| -> bool {
        anchor_of.get(&(r, c)).map(|a| *a == (r, c)).unwrap_or(true)
    };

    // 1) 填充
    for (&(r, c), cell) in &wb.sheet.cells {
        if !is_anchor(r, c) {
            continue;
        }
        if let Some(xf) = wb.xf(cell) {
            if let Some(Some(rgb)) = wb.styles.fills.get(xf.fill).copied() {
                let (r2, c2) = merge_ext.get(&(r, c)).copied().unwrap_or((r, c));
                fill_rect(
                    &mut pix,
                    xs[(c - 1) as usize],
                    ys[(r - 1) as usize],
                    xs[c2 as usize],
                    ys[r2 as usize],
                    rgb,
                );
            }
        }
    }

    // 2) 边框
    for (&(r, c), cell) in &wb.sheet.cells {
        if !is_anchor(r, c) {
            continue;
        }
        let Some(xf) = wb.xf(cell) else { continue };
        let Some(bd) = wb.styles.borders.get(xf.border).copied() else {
            continue;
        };
        let (r2, c2) = merge_ext.get(&(r, c)).copied().unwrap_or((r, c));
        let x0 = xs[(c - 1) as usize];
        let y0 = ys[(r - 1) as usize];
        let x1 = xs[c2 as usize] - 1;
        let y1 = ys[r2 as usize] - 1;
        if let Some(col) = bd.top {
            fill_rect(&mut pix, x0, y0, x1 + 1, y0 + s, col);
        }
        if let Some(col) = bd.bottom {
            fill_rect(&mut pix, x0, y1, x1 + 1, y1 + s, col);
        }
        if let Some(col) = bd.left {
            fill_rect(&mut pix, x0, y0, x0 + s, y1 + 1, col);
        }
        if let Some(col) = bd.right {
            fill_rect(&mut pix, x1, y0, x1 + s, y1 + 1, col);
        }
    }

    // 3) 文本
    let mut texts: Vec<TextInfo> = Vec::new();
    let mut keys: Vec<(u32, u32)> = wb.sheet.cells.keys().cloned().collect();
    keys.sort();
    for (r, c) in keys {
        if !is_anchor(r, c) {
            continue;
        }
        let cell = &wb.sheet.cells[&(r, c)];
        let text = wb.fmt_value(r, c);
        if text.is_empty() {
            continue;
        }
        let (r2, c2) = merge_ext.get(&(r, c)).copied().unwrap_or((r, c));
        let x0 = xs[(c - 1) as usize];
        let y0 = ys[(r - 1) as usize];
        let x1 = xs[c2 as usize];
        let y1 = ys[r2 as usize];
        let fd = wb.font(cell);
        let mut size = (((fd.sz * 96.0 / 72.0) * s as f64).round() as f32).max(9.0 * s as f32);
        let rw = x1 - x0;
        let rh = y1 - y0;
        let avail = rw - 6 * s;
        let xf = wb.xf(cell);
        let hal = xf.and_then(|x| x.halign.clone()).unwrap_or_default();
        let val = xf.and_then(|x| x.valign.clone()).unwrap_or_default();
        let is_num = wb.is_formula_or_num(cell);
        let h = if hal == "center" {
            "center"
        } else if (hal.is_empty() || hal == "right") && is_num {
            "right"
        } else {
            "left"
        };
        let v = match val.as_str() {
            "center" => "center",
            "top" => "top",
            _ => "bottom",
        };

        // 放不下就按 1px 步长缩小字号（与 GDI 版同策略）
        let mut prepared = engine.prepare(&text, size, fd.bold);
        while prepared.w > avail as f32 && size > 7.0 * s as f32 {
            size -= 1.0;
            prepared = engine.prepare(&text, size, fd.bold);
        }

        let text_h = prepared.ascent + prepared.descent;
        let pen_x = match h {
            "center" => x0 as f32 + (rw as f32 - prepared.w) / 2.0,
            "right" => x0 as f32 + rw as f32 - 3.0 * s as f32 - prepared.w,
            _ => x0 as f32 + 3.0 * s as f32,
        };
        let top = match v {
            "center" => y0 as f32 + (rh as f32 - text_h) / 2.0,
            "top" => y0 as f32 + 2.0 * s as f32,
            _ => y0 as f32 + rh as f32 - 2.0 * s as f32 - text_h,
        };
        let baseline = top + prepared.ascent;

        texts.push(TextInfo {
            cell: format!("{}{}", col_letter(c), r),
            text: text.clone(),
            x: pen_x as f64,
            baseline: baseline as f64,
            w: prepared.w as f64,
            ascent: prepared.ascent as f64,
            descent: prepared.descent as f64,
            size: size as f64,
        });

        blit_text(&mut pix, &mut engine, &prepared, pen_x, baseline, fd.color);
    }

    let info = LayoutInfo {
        width: wpx,
        height: hpx,
        mdw,
        mdw_raw,
        normal_font: wb.styles.normal_name.clone(),
        normal_size: wb.styles.normal_sz,
        font_family: engine.family_name.clone(),
        fonts_loaded: engine.loaded.clone(),
        xs,
        ys,
        texts,
    };
    Ok((pixmap_to_image(&pix), info))
}

// ======================= JSON 输出 =======================

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn layout_json(info: &LayoutInfo) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str(&format!("  \"width\": {},\n", info.width));
    s.push_str(&format!("  \"height\": {},\n", info.height));
    s.push_str(&format!("  \"mdw\": {},\n", info.mdw));
    s.push_str(&format!("  \"mdw_raw\": {},\n", info.mdw_raw));
    s.push_str(&format!(
        "  \"normal_font\": \"{}\",\n",
        json_escape(&info.normal_font)
    ));
    s.push_str(&format!("  \"normal_size\": {},\n", info.normal_size));
    s.push_str(&format!(
        "  \"font_family\": \"{}\",\n",
        json_escape(&info.font_family)
    ));
    s.push_str("  \"fonts_loaded\": [");
    for (i, f) in info.fonts_loaded.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!("\"{}\"", json_escape(f)));
    }
    s.push_str("],\n");
    s.push_str("  \"xs\": [");
    for (i, v) in info.xs.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&v.to_string());
    }
    s.push_str("],\n");
    s.push_str("  \"ys\": [");
    for (i, v) in info.ys.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&v.to_string());
    }
    s.push_str("],\n");
    s.push_str("  \"texts\": [\n");
    for (i, t) in info.texts.iter().enumerate() {
        s.push_str(&format!(
            "    {{\"cell\":\"{}\",\"text\":\"{}\",\"x\":{:.2},\"baseline\":{:.2},\"w\":{:.2},\"ascent\":{:.2},\"descent\":{:.2},\"size\":{}}}",
            t.cell,
            json_escape(&t.text),
            t.x,
            t.baseline,
            t.w,
            t.ascent,
            t.descent,
            t.size
        ));
        if i + 1 < info.texts.len() {
            s.push(',');
        }
        s.push('\n');
    }
    s.push_str("  ]\n}\n");
    s
}

// ======================= 入口 =======================

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--render" {
        let path = args.get(2).cloned().unwrap_or_default();
        let mut scale = 2;
        if let Some(i) = args.iter().position(|a| a == "--scale") {
            if let Some(v) = args.get(i + 1) {
                scale = v.parse().unwrap_or(2);
            }
        }
        match render(&path, scale) {
            Ok((img, info)) => {
                let out = args
                    .iter()
                    .position(|a| a == "--out")
                    .and_then(|i| args.get(i + 1))
                    .cloned()
                    .unwrap_or_else(|| {
                        Path::new(&path)
                            .with_extension(format!("egui_{}x.png", scale))
                            .to_string_lossy()
                            .to_string()
                    });
                if let Err(e) = write_png(&out, &img) {
                    eprintln!("write failed: {}", e);
                    std::process::exit(2);
                }
                let json = layout_json(&info);
                if !args.iter().any(|a| a == "--no-layout") {
                    let lj = args
                        .iter()
                        .position(|a| a == "--layout")
                        .and_then(|i| args.get(i + 1))
                        .cloned()
                        .unwrap_or_else(|| {
                            Path::new(&out)
                                .with_extension("layout.json")
                                .to_string_lossy()
                                .to_string()
                        });
                    let _ = std::fs::write(&lj, &json);
                }
                // release 是 GUI 子系统，stdout 不可用；debug 下照旧打印
                if cfg!(debug_assertions) {
                    println!("{}", json);
                }
            }
            Err(e) => {
                eprintln!("render failed: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }
    if args.len() > 1 && args[1] == "--selftest" {
        let path = args.get(2).cloned().unwrap_or_default();
        match render(&path, 2) {
            Ok((img, info)) => {
                let bytes = encode_png(&img).unwrap_or_default();
                let out = Path::new(&path)
                    .with_extension("png")
                    .to_string_lossy()
                    .to_string();
                let _ = std::fs::write(&out, &bytes);
                let rgba = image_to_rgba(&img);
                let w = img.w as usize;
                let h = img.h as usize;
                let mut clip_ok = false;
                let mut clip_err = String::new();
                match arboard::Clipboard::new() {
                    Ok(mut cb) => {
                        let data = arboard::ImageData {
                            width: w,
                            height: h,
                            bytes: Cow::Owned(rgba),
                        };
                        match cb.set_image(data) {
                            Ok(()) => clip_ok = true,
                            Err(e) => clip_err = e.to_string(),
                        }
                    }
                    Err(e) => clip_err = e.to_string(),
                }
                let json = format!(
                    "{{\"ok\":true,\"out\":\"{}\",\"w\":{},\"h\":{},\"mdw\":{},\"clipboard\":{},\"clip_err\":\"{}\"}}",
                    out,
                    img.w,
                    img.h,
                    info.mdw,
                    clip_ok,
                    json_escape(&clip_err)
                );
                let out_json = args
                    .get(3)
                    .cloned()
                    .unwrap_or_else(|| {
                        Path::new(&out)
                            .with_extension("selftest.json")
                            .to_string_lossy()
                            .to_string()
                    });
                let _ = std::fs::write(&out_json, &json);
                if cfg!(debug_assertions) {
                    println!("{}", json);
                }
            }
            Err(e) => {
                eprintln!("render failed: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    gui::run();
}
