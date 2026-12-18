//! egui 窗口外壳：标题栏 / 工具条 / 状态区 / 等比自适应预览 / 缩放条。
//!
//! 预览默认「适应窗口」（按可用区域等比缩放，不裁切、不拉伸），
//! 也可以固定缩放百分比并滚动查看。

use std::path::Path;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    Stroke, Vec2, ViewportBuilder,
};

use crate::{image_to_rgba, render};

const BG: Color32 = Color32::from_rgb(238, 241, 246);
const CARD: Color32 = Color32::from_rgb(255, 255, 255);
const BORDER: Color32 = Color32::from_rgb(216, 224, 236);
const TEXT: Color32 = Color32::from_rgb(31, 45, 61);
const MUTED: Color32 = Color32::from_rgb(107, 119, 133);
const ACCENT: Color32 = Color32::from_rgb(47, 111, 237);
const OK: Color32 = Color32::from_rgb(31, 157, 85);
const ERR: Color32 = Color32::from_rgb(192, 57, 43);

#[derive(Clone, Copy, PartialEq)]
enum Zoom {
    /// 适应窗口：按可用区域等比缩放
    Fit,
    /// 固定缩放比例（可滚动查看）
    Fixed(f32),
}

pub struct App {
    path: String,
    status: String,
    status_err: bool,
    texture: Option<egui::TextureHandle>,
    rgba: Option<Vec<u8>>,
    meta: String,
    img_w: u32,
    img_h: u32,
    zoom: Zoom,
    zoom_pct: f32,
    out_png: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        install_fonts(&cc.egui_ctx);
        install_style(&cc.egui_ctx);
        App {
            path: std::env::args()
                .nth(1)
                .filter(|a| !a.starts_with("--"))
                .unwrap_or_default(),
            status: "把 .xlsx 拖进窗口，或在上方填路径后点「转换」".to_string(),
            status_err: false,
            texture: None,
            rgba: None,
            meta: String::new(),
            img_w: 0,
            img_h: 0,
            zoom: Zoom::Fit,
            zoom_pct: 1.0,
            out_png: None,
        }
    }

    fn convert(&mut self, ctx: &egui::Context, path: &str) {
        if path.is_empty() {
            self.status = "请先选择 xlsx 文件".to_string();
            self.status_err = true;
            return;
        }
        self.status = format!("正在转换 {} ...", path);
        self.status_err = false;
        match render(path, 2) {
            Ok((img, info)) => {
                let bytes = match crate::png::encode_png(&img) {
                    Ok(b) => b,
                    Err(e) => {
                        self.status = format!("PNG 编码失败: {}", e);
                        self.status_err = true;
                        return;
                    }
                };
                let out = Path::new(path)
                    .with_extension("png")
                    .to_string_lossy()
                    .to_string();
                if let Err(e) = std::fs::write(&out, &bytes) {
                    self.status = format!("写入 PNG 失败: {}", e);
                    self.status_err = true;
                    return;
                }
                let rgba = image_to_rgba(&img);
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.w as usize, img.h as usize], &rgba);
                self.texture = Some(ctx.load_texture("preview", ci, egui::TextureOptions::LINEAR));
                self.rgba = Some(rgba);
                self.img_w = img.w as u32;
                self.img_h = img.h as u32;
                self.zoom = Zoom::Fit;
                self.out_png = Some(out.clone());
                self.meta = format!(
                    "{} x {} px（2x 高清） · MDW {} · 字体 {}",
                    info.width, info.height, info.mdw, info.font_family
                );
                self.status = format!("已生成 {}", out);
                self.status_err = false;
            }
            Err(e) => {
                self.status = format!("转换失败: {}", e);
                self.status_err = true;
            }
        }
    }

    fn copy_image(&mut self) {
        let Some(bytes) = self.rgba.clone() else {
            self.status = "还没有可复制的图片".to_string();
            self.status_err = true;
            return;
        };
        let w = self.img_w as usize;
        let h = self.img_h as usize;
        match arboard::Clipboard::new() {
            Ok(mut cb) => {
                let data = arboard::ImageData {
                    width: w,
                    height: h,
                    bytes: std::borrow::Cow::Owned(bytes),
                };
                match cb.set_image(data) {
                    Ok(()) => {
                        self.status = "图片已复制到剪贴板（可直接 Ctrl+V 粘贴）".to_string();
                        self.status_err = false;
                    }
                    Err(e) => {
                        self.status = format!("复制失败: {}", e);
                        self.status_err = true;
                    }
                }
            }
            Err(e) => {
                self.status = format!("剪贴板不可用: {}", e);
                self.status_err = true;
            }
        }
    }

    fn open_image(&mut self) {
        let Some(p) = self.out_png.clone() else {
            self.status = "还没有可打开的图片".to_string();
            self.status_err = true;
            return;
        };
        let ok = open_with_default(&p);
        if !ok {
            self.status = "打开失败：系统没有可用的默认看图程序".to_string();
            self.status_err = true;
        }
    }

    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(18, 14)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("表格转图片工具").size(20.0).strong().color(TEXT));
                    ui.label(
                        RichText::new("Rust + egui 跨平台原型 · xlsx → 高清 PNG")
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("打开图片").clicked() {
                            self.open_image();
                        }
                        if ui.button("复制图片").clicked() {
                            self.copy_image();
                        }
                    });
                });
                ui.add_space(8.0);
                // 工具条（卡片）
                Frame::new()
                    .fill(CARD)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(14, 10))
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mut text = self.path.clone();
                            let btn_w = 64.0_f32;
                            let field_w = (ui.available_width() - btn_w - ui.spacing().item_spacing.x)
                                .max(160.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .desired_width(field_w)
                                    .hint_text("把 .xlsx 拖进来，或粘贴完整路径"),
                            );
                            if resp.changed() {
                                self.path = text.clone();
                            }
                            if ui.add_sized([btn_w, 26.0], egui::Button::new("转换")).clicked() {
                                let p = self.path.clone();
                                self.convert(ctx, &p);
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let dot = if self.status_err { ERR } else { OK };
                            ui.label(RichText::new("●").size(11.0).color(dot));
                            ui.label(RichText::new(&self.status).color(TEXT));
                        });
                        if !self.meta.is_empty() {
                            ui.label(RichText::new(&self.meta).size(12.0).color(MUTED));
                        }
                    });
            });
    }

    fn preview(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ctx, |ui| {
                let area = ui.available_rect_before_wrap();
                let (iw, ih) = (self.img_w, self.img_h);
                let fit = if iw > 0 && ih > 0 {
                    ((area.width() - 56.0) / iw as f32)
                        .min((area.height() - 48.0) / ih as f32)
                        .min(1.0)
                        .max(0.02)
                } else {
                    1.0
                };
                let scale = match self.zoom {
                    Zoom::Fit => fit,
                    Zoom::Fixed(z) => z,
                };
                self.zoom_pct = scale;
                let dw = iw as f32 * scale;
                let dh = ih as f32 * scale;
                let scrollable = dw > area.width() + 1.0 || dh > area.height() + 1.0;
                if scrollable {
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(dw, dh), egui::Sense::hover());
                            self.paint_preview(ui, rect);
                        });
                } else {
                    let rect = Rect::from_center_size(area.center(), Vec2::new(dw, dh));
                    self.paint_preview(ui, rect);
                }

                let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
                if hovering {
                    let hint = Rect::from_center_size(area.center(), Vec2::new(dw, dh));
                    let pts = [
                        hint.left_top(),
                        hint.right_top(),
                        hint.right_bottom(),
                        hint.left_bottom(),
                    ];
                    for seg in 0..4 {
                        let dashes = egui::epaint::Shape::dashed_line(
                            &[pts[seg], pts[(seg + 1) % 4]],
                            Stroke::new(2.0_f32, ACCENT),
                            10.0,
                            7.0,
                        );
                        for d in dashes {
                            ui.painter().add(d);
                        }
                    }
                    ui.painter().text(
                        area.center(),
                        Align2::CENTER_CENTER,
                        "松开鼠标即可转换",
                        FontId::new(18.0, egui::FontFamily::Proportional),
                        ACCENT,
                    );
                }
            });
    }

    /// 画预览卡片（阴影 + 白底 + 图像 + 边框）。
    fn paint_preview(&self, ui: &egui::Ui, rect: Rect) {
        ui.painter().rect_filled(
            rect.translate(Vec2::new(0.0, 4.0)),
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(0, 0, 0, 26),
        );
        ui.painter().rect_filled(rect, CornerRadius::same(8), CARD);
        match &self.texture {
            Some(tex) => {
                let sized = egui::load::SizedTexture::new(
                    tex.id(),
                    Vec2::new(rect.width(), rect.height()),
                );
                egui::Image::new(sized).paint_at(ui, rect);
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0_f32, BORDER),
                    egui::StrokeKind::Inside,
                );
            }
            None => {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "把 .xlsx 拖到这里，或在上方输入路径后点「转换」",
                    FontId::proportional(15.0),
                    MUTED,
                );
            }
        }
    }

    fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("footer")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(18, 10)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(self.zoom == Zoom::Fit, "适应窗口").clicked() {
                        self.zoom = Zoom::Fit;
                    }
                    if ui.selectable_label(
                        matches!(self.zoom, Zoom::Fixed(z) if (z - 1.0).abs() < 0.001),
                        "原始大小",
                    )
                    .clicked()
                    {
                        self.zoom = Zoom::Fixed(1.0);
                    }
                    if ui.button("－").clicked() {
                        let cur = self.zoom_pct;
                        self.zoom = Zoom::Fixed((cur - 0.1).max(0.05));
                    }
                    if ui.button("＋").clicked() {
                        let cur = self.zoom_pct;
                        self.zoom = Zoom::Fixed((cur + 0.1).min(8.0));
                    }
                    ui.label(
                        RichText::new(format!("缩放 {:.0}%", self.zoom_pct * 100.0))
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("拖入 xlsx 即可转换 · 同目录生成同名 PNG")
                                .size(12.0)
                                .color(MUTED),
                        );
                    });
                });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dropped: Vec<egui::DroppedFile> = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let Some(path_buf) = f.path.clone() else { continue };
            let p = path_buf.to_string_lossy().to_string();
            if p.to_lowercase().ends_with(".xlsx") {
                self.path = p.clone();
                self.convert(ctx, &p);
            }
        }
        self.header(ctx);
        // 先建底栏再画中央面板：egui 按面板创建顺序布局，否则中央区会被底栏压住
        self.footer(ctx);
        self.preview(ctx);
    }
}

/// 界面中文字体：egui 自带字体没有 CJK，挂一个系统 CJK 字体。
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, path) in [
        ("cjk", "C:/Windows/Fonts/simhei.ttf"),
        ("cjk2", "C:/Windows/Fonts/msyh.ttc"),
    ] {
        if let Ok(data) = std::fs::read(path) {
            fonts.font_data.insert(
                name.to_string(),
                std::sync::Arc::new(
                    egui::FontData::from_owned(data).tweak(egui::FontTweak {
                        scale: 1.0,
                        ..Default::default()
                    }),
                ),
            );
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.push(name.to_string());
            }
        }
    }
    ctx.set_fonts(fonts);
}

/// 整体视觉：浅色卡片风。
fn install_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = BG;
    style.visuals.window_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.noninteractive.bg_fill = CARD;
    style.visuals.widgets.noninteractive.weak_bg_fill = CARD;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    style.visuals.widgets.inactive.bg_fill = CARD;
    style.visuals.widgets.inactive.weak_bg_fill = CARD;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(240, 245, 255);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(240, 245, 255);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(226, 236, 255);
    style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(226, 236, 255);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(6);
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(20.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(14.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(14.0, egui::FontFamily::Proportional),
    );
    ctx.set_style(style);
}

/// 用系统默认程序打开图片。
fn open_with_default(path: &str) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/c", "start", "", path])
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn().is_ok()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(path).spawn().is_ok()
    }
}

/// 启动窗口。
pub fn run() {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1080.0, 780.0])
            .with_min_inner_size([560.0, 420.0])
            .with_title("表格转图片工具（egui 跨平台原型）"),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "表格转图片工具（egui 跨平台原型）",
        options,
        Box::new(move |cc| {
            let mut app = App::new(cc);
            if !app.path.is_empty() {
                let p = app.path.clone();
                app.convert(&cc.egui_ctx, &p);
            }
            Ok(Box::new(app))
        }),
    ) {
        eprintln!("窗口启动失败: {}", e);
    }
}
