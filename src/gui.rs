//! egui 窗口外壳（Win11 Fluent 风格）：自绘标题栏 / 命令栏 / 状态条 / 预览区 / 底栏。
//!
//! 视觉参考 designs/table2img-egui-fluent/index.html（Fluent 高保真稿）：
//! 深色 Mica 主体、Acrylic 标题栏、系统蓝强调色、GitHub 同款 B 站徽章。
//!
//! 窗口无系统边框（decorations=false），因此自带标题栏与三枚窗口按钮，
//! 右下角另有拖拽把手用于调整窗口大小。

use std::path::Path;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    Stroke, Vec2, ViewportBuilder,
};

use crate::i18n::{fill, t, Lang};
use crate::png_decode::decode_png;
use crate::{image_to_rgba, render};

// ---- Fluent 令牌（浅色） ----
const MICA: Color32 = Color32::from_rgb(243, 243, 243); // 主体底色（Mica 浅色）
const CARD: Color32 = Color32::from_rgb(255, 255, 255); // 浮层卡片
const CARD_HI: Color32 = Color32::from_rgb(238, 238, 238);
const FIELD: Color32 = Color32::from_rgb(250, 250, 250); // 输入框底色
const STROKE: Color32 = Color32::from_rgb(226, 226, 226);
const STROKE_HI: Color32 = Color32::from_rgb(203, 203, 203);
const TEXT: Color32 = Color32::from_rgb(26, 26, 26);
const TEXT_2: Color32 = Color32::from_rgb(90, 90, 90);
const TEXT_3: Color32 = Color32::from_rgb(135, 135, 135);
const ACCENT: Color32 = Color32::from_rgb(0, 103, 192); // 系统强调色（浅色）
const ACCENT_INK: Color32 = Color32::WHITE;
const OK: Color32 = Color32::from_rgb(16, 124, 16);
const ERR: Color32 = Color32::from_rgb(196, 43, 28);
const CLOSE_HOVER: Color32 = Color32::from_rgb(196, 43, 28);

/// GitHub 同款 shields.io 徽章（2x PNG，运行时用内置解码器解开）。
const BADGE_PNG: &[u8] = include_bytes!("../assets/bilibili-badge.png");
const BADGE_URL: &str = "https://space.bilibili.com/385101157";

#[derive(Clone, Copy, PartialEq)]
enum Zoom {
    Fit,
    Fixed(f32),
}

/// 状态行内容：保存结构化数据，绘制时按当前语言渲染。
enum Status {
    Hint,
    NeedFile,
    Converting(String),
    PngErr(String),
    WriteErr(String),
    Generated(String),
    ConvertErr(String),
    NoCopy,
    Copied,
    CopyErr(String),
    ClipErr(String),
    NoOpen,
    OpenErr,
}

impl Status {
    fn text(&self, lang: Lang) -> String {
        match self {
            Status::Hint => t(lang, "status_hint").to_string(),
            Status::NeedFile => t(lang, "status_need_file").to_string(),
            Status::Converting(p) => fill(lang, "status_converting", &[p]),
            Status::PngErr(e) => fill(lang, "status_png_err", &[e]),
            Status::WriteErr(e) => fill(lang, "status_write_err", &[e]),
            Status::Generated(p) => fill(lang, "status_generated", &[p]),
            Status::ConvertErr(e) => fill(lang, "status_convert_err", &[e]),
            Status::NoCopy => t(lang, "status_no_copy").to_string(),
            Status::Copied => t(lang, "status_copied").to_string(),
            Status::CopyErr(e) => fill(lang, "status_copy_err", &[e]),
            Status::ClipErr(e) => fill(lang, "status_clip_err", &[e]),
            Status::NoOpen => t(lang, "status_no_open").to_string(),
            Status::OpenErr => t(lang, "status_open_err").to_string(),
        }
    }

    fn is_err(&self) -> bool {
        matches!(
            self,
            Status::NeedFile
                | Status::PngErr(_)
                | Status::WriteErr(_)
                | Status::ConvertErr(_)
                | Status::NoCopy
                | Status::CopyErr(_)
                | Status::ClipErr(_)
                | Status::NoOpen
                | Status::OpenErr
        )
    }
}

pub struct App {
    path: String,
    lang: Lang,
    status: Status,
    texture: Option<egui::TextureHandle>,
    rgba: Option<Vec<u8>>,
    meta: Option<(String, String, String, String)>,
    img_w: u32,
    img_h: u32,
    zoom: Zoom,
    zoom_pct: f32,
    out_png: Option<String>,
    badge: Option<egui::TextureHandle>,
    badge_px: Vec2,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        install_fonts(&cc.egui_ctx);
        install_style(&cc.egui_ctx);
        apply_rounded_corners(cc);
        let args: Vec<String> = std::env::args().collect();
        let lang = args
            .iter()
            .position(|a| a == "--lang")
            .and_then(|i| args.get(i + 1))
            .map(|v| Lang::parse(v))
            .unwrap_or(Lang::Zh);
        let path = args
            .get(1)
            .filter(|a| !a.starts_with("--"))
            .cloned()
            .unwrap_or_default();

        let (badge, badge_px) = match decode_png(BADGE_PNG) {
            Ok(img) => {
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [img.w as usize, img.h as usize],
                    &img.rgba,
                );
                let tex = cc.egui_ctx.load_texture(
                    "bilibili-badge",
                    ci,
                    egui::TextureOptions::LINEAR,
                );
                // 2x 素材按逻辑尺寸 115x20 显示
                (Some(tex), Vec2::new(img.w as f32 / 2.0, img.h as f32 / 2.0))
            }
            Err(_) => (None, Vec2::new(115.0, 20.0)),
        };

        App {
            path,
            lang,
            status: Status::Hint,
            texture: None,
            rgba: None,
            meta: None,
            img_w: 0,
            img_h: 0,
            zoom: Zoom::Fit,
            zoom_pct: 1.0,
            out_png: None,
            badge,
            badge_px,
        }
    }

    fn convert(&mut self, ctx: &egui::Context, path: &str) {
        if path.is_empty() {
            self.status = Status::NeedFile;
            return;
        }
        self.status = Status::Converting(path.to_string());
        match render(path, 2) {
            Ok((img, info)) => {
                let bytes = match crate::png::encode_png(&img) {
                    Ok(b) => b,
                    Err(e) => {
                        self.status = Status::PngErr(e.to_string());
                        return;
                    }
                };
                let out = Path::new(path)
                    .with_extension("png")
                    .to_string_lossy()
                    .to_string();
                if let Err(e) = std::fs::write(&out, &bytes) {
                    self.status = Status::WriteErr(e.to_string());
                    return;
                }
                let rgba = image_to_rgba(&img);
                let ci =
                    egui::ColorImage::from_rgba_unmultiplied([img.w as usize, img.h as usize], &rgba);
                self.texture = Some(ctx.load_texture("preview", ci, egui::TextureOptions::LINEAR));
                self.rgba = Some(rgba);
                self.img_w = img.w as u32;
                self.img_h = img.h as u32;
                self.zoom = Zoom::Fit;
                self.out_png = Some(out.clone());
                self.meta = Some((
                    format!("{}", info.width),
                    format!("{}", info.height),
                    format!("{}", info.mdw),
                    info.font_family.clone(),
                ));
                self.status = Status::Generated(out);
            }
            Err(e) => {
                self.status = Status::ConvertErr(e.to_string());
            }
        }
    }

    fn copy_image(&mut self) {
        let Some(bytes) = self.rgba.clone() else {
            self.status = Status::NoCopy;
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
                    Ok(()) => self.status = Status::Copied,
                    Err(e) => self.status = Status::CopyErr(e.to_string()),
                }
            }
            Err(e) => self.status = Status::ClipErr(e.to_string()),
        }
    }

    fn open_image(&mut self) {
        let Some(p) = self.out_png.clone() else {
            self.status = Status::NoOpen;
            return;
        };
        if !open_with_default(&p) {
            self.status = Status::OpenErr;
        }
    }

    /// 自绘标题栏（Acrylic）：左侧标题区可拖动移动窗口，右侧三枚窗口按钮。
    fn titlebar(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        egui::TopBottomPanel::top("titlebar")
            .exact_height(48.0)
            .frame(Frame::new().fill(MICA).inner_margin(Margin { left: 10, top: 0, right: 4, bottom: 0 }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // 标题区（可拖动）
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(330.0, 48.0), egui::Sense::click_and_drag());
                    if resp.dragged() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    let p = ui.painter();
                    p.rect_filled(
                        Rect::from_min_size(rect.left_top() + Vec2::new(4.0, 13.0), Vec2::new(22.0, 22.0)),
                        CornerRadius::same(5),
                        ACCENT,
                    );
                    p.text(
                        rect.left_top() + Vec2::new(15.0, 24.0),
                        Align2::CENTER_CENTER,
                        "T2I",
                        FontId::proportional(10.0),
                        ACCENT_INK,
                    );
                    p.text(
                        rect.left_top() + Vec2::new(34.0, 24.0),
                        Align2::LEFT_CENTER,
                        t(lang, "app_title"),
                        FontId::proportional(13.5),
                        TEXT,
                    );
                    let title_fid = FontId::proportional(13.5);
                    let title_w: f32 = ctx
                        .fonts(|f| t(lang, "app_title").chars().map(|c| f.glyph_width(&title_fid, c)).sum());
                    p.text(
                        rect.left_top() + Vec2::new(42.0 + title_w, 24.0),
                        Align2::LEFT_CENTER,
                        t(lang, "app_subtitle"),
                        FontId::proportional(12.0),
                        TEXT_3,
                    );

                    // 窗口按钮
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if caption_button(ui, CapKind::Close, t(lang, "cap_close")) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        let max_kind = if maximized { CapKind::Restore } else { CapKind::Max };
                        let max_tip = if maximized { t(lang, "cap_restore") } else { t(lang, "cap_max") };
                        if caption_button(ui, max_kind, max_tip) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                        }
                        if caption_button(ui, CapKind::Min, t(lang, "cap_min")) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });
    }

    /// 命令栏卡片：路径框 + 转换 + 复制/打开 + 语言切换。
    fn commandbar(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        egui::TopBottomPanel::top("cmdbar")
            .frame(Frame::new().fill(MICA).inner_margin(Margin::symmetric(14, 0)))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(CARD)
                    .corner_radius(CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, STROKE))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // 路径输入框
                            // 右侧固定区：转换(72) + 复制(84) + 打开(84) + 语言切换(~80) + 间距
                            let field_w = (ui.available_width() - 390.0).max(160.0);
                            Frame::new()
                                .fill(FIELD)
                                .corner_radius(CornerRadius::same(6))
                                .stroke(Stroke::new(1.0_f32, STROKE_HI))
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    let mut text = self.path.clone();
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut text)
                                            .frame(false)
                                            .desired_width(field_w)
                                            .hint_text(t(lang, "hint_path")),
                                    );
                                    if resp.changed() {
                                        self.path = text.clone();
                                    }
                                });

                            // 主按钮
                            if ui
                                .add_sized(
                                    [72.0, 32.0],
                                    egui::Button::new(
                                        RichText::new(t(lang, "btn_convert")).color(ACCENT_INK),
                                    )
                                    .fill(ACCENT)
                                    .stroke(Stroke::new(0.0_f32, Color32::TRANSPARENT)),
                                )
                                .clicked()
                            {
                                let p = self.path.clone();
                                self.convert(ctx, &p);
                            }

                            if ui
                                .add_sized(
                                    [84.0, 32.0],
                                    egui::Button::new(RichText::new(t(lang, "btn_copy")).color(TEXT_2))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::new(0.0_f32, Color32::TRANSPARENT)),
                                )
                                .clicked()
                            {
                                self.copy_image();
                            }
                            if ui
                                .add_sized(
                                    [84.0, 32.0],
                                    egui::Button::new(RichText::new(t(lang, "btn_open")).color(TEXT_2))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::new(0.0_f32, Color32::TRANSPARENT)),
                                )
                                .clicked()
                            {
                                self.open_image();
                            }

                            // 语言切换
                            Frame::new()
                                .fill(FIELD)
                                .corner_radius(CornerRadius::same(6))
                                .stroke(Stroke::new(1.0_f32, STROKE))
                                .inner_margin(Margin::symmetric(3, 3))
                                .show(ui, |ui| {
                                    for (label, v) in [("中", Lang::Zh), ("EN", Lang::En)] {
                                        let on = self.lang == v;
                                        let color = if on { TEXT } else { TEXT_3 };
                                        if ui
                                            .add_sized(
                                                [34.0, 24.0],
                                                egui::Button::new(
                                                    RichText::new(label).color(color).size(12.0),
                                                )
                                                .fill(if on { CARD_HI } else { Color32::TRANSPARENT })
                                                .stroke(Stroke::new(0.0_f32, Color32::TRANSPARENT)),
                                            )
                                            .clicked()
                                        {
                                            self.lang = v;
                                            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                                                t(v, "win_title").to_string(),
                                            ));
                                        }
                                    }
                                });
                        });
                    });
            });
    }

    /// 状态条：绿/红点 + 状态文案 + 右侧元信息胶囊。
    fn statusbar(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        egui::TopBottomPanel::top("statusbar")
            .exact_height(30.0)
            .frame(Frame::new().fill(MICA).inner_margin(Margin::symmetric(16, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let dot = if self.status.is_err() { ERR } else { OK };
                    ui.label(RichText::new("\u{25CF}").size(9.0).color(dot));
                    ui.label(RichText::new(self.status.text(lang)).color(TEXT_2).size(12.5));
                    if let Some((w, h, mdw, font)) = &self.meta {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(fill(lang, "meta_line", &[w, h, mdw, font]))
                                    .color(TEXT_3)
                                    .size(11.5),
                            );
                        });
                    }
                });
            });
    }

    fn preview(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(MICA).inner_margin(Margin::symmetric(14, 0)))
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
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(dw, dh), egui::Sense::hover());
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
                        t(lang, "drop_hint"),
                        FontId::new(18.0, egui::FontFamily::Proportional),
                        ACCENT,
                    );
                }

                // 右下角拖拽把手（无系统边框时用它调窗口大小）
                let size = ctx.input(|i| {
                    i.viewport()
                        .inner_rect
                        .map(|r| r.size())
                        .unwrap_or(Vec2::new(1080.0, 780.0))
                });
                let grip = Rect::from_min_size(
                    area.right_bottom() - Vec2::new(20.0, 20.0),
                    Vec2::new(20.0, 20.0),
                );
                let resp = ui.allocate_rect(grip, egui::Sense::drag());
                let p = ui.painter();
                for k in 0..3 {
                    let o = k as f32 * 4.0;
                    p.line_segment(
                        [
                            grip.right_bottom() - Vec2::new(4.0 + o, 2.0),
                            grip.right_bottom() - Vec2::new(2.0, 4.0 + o),
                        ],
                        Stroke::new(1.0_f32, TEXT_3),
                    );
                }
                if resp.dragged() {
                    let d = resp.drag_delta();
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                        (size.x + d.x).max(560.0),
                        (size.y + d.y).max(420.0),
                    )));
                }
            });
    }

    fn paint_preview(&self, ui: &egui::Ui, rect: Rect) {
        // 阴影
        ui.painter().rect_filled(
            rect.translate(Vec2::new(0.0, 6.0)),
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(0, 0, 0, 70),
        );
        ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::WHITE);
        match &self.texture {
            Some(tex) => {
                let sized = egui::load::SizedTexture::new(
                    tex.id(),
                    Vec2::new(rect.width(), rect.height()),
                );
                egui::Image::new(sized).paint_at(ui, rect);
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 40)),
                    egui::StrokeKind::Inside,
                );
            }
            None => {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    t(self.lang, "empty_hint"),
                    FontId::proportional(15.0),
                    TEXT_3,
                );
            }
        }
    }

    /// 底栏：缩放控制 + 右侧 B 站徽章。
    fn footer(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        egui::TopBottomPanel::bottom("footer")
            .exact_height(46.0)
            .frame(Frame::new().fill(MICA).inner_margin(Margin::symmetric(14, 0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    Frame::new()
                        .fill(FIELD)
                        .corner_radius(CornerRadius::same(6))
                        .stroke(Stroke::new(1.0_f32, STROKE))
                        .inner_margin(Margin::symmetric(3, 3))
                        .show(ui, |ui| {
                            for (label, zoom) in [
                                (t(lang, "zoom_fit"), Zoom::Fit),
                                (t(lang, "zoom_original"), Zoom::Fixed(1.0)),
                            ] {
                                let on = match (self.zoom, zoom) {
                                    (Zoom::Fit, Zoom::Fit) => true,
                                    (Zoom::Fixed(a), Zoom::Fixed(b)) => (a - b).abs() < 0.001,
                                    _ => false,
                                };
                                let color = if on { TEXT } else { TEXT_3 };
                                let btn = egui::Button::new(
                                    RichText::new(label).color(color).size(12.0),
                                )
                                .fill(if on { CARD_HI } else { Color32::TRANSPARENT })
                                .stroke(Stroke::new(0.0_f32, Color32::TRANSPARENT));
                                if ui.add_sized([76.0, 26.0], btn).clicked() {
                                    self.zoom = zoom;
                                }
                            }
                        });
                    if ui
                        .add_sized(
                            [26.0, 26.0],
                            egui::Button::new(RichText::new("\u{2212}").color(TEXT_2))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(0.0_f32, Color32::TRANSPARENT)),
                        )
                        .clicked()
                    {
                        let cur = self.zoom_pct;
                        self.zoom = Zoom::Fixed((cur - 0.1).max(0.05));
                    }
                    if ui
                        .add_sized(
                            [26.0, 26.0],
                            egui::Button::new(RichText::new("+").color(TEXT_2))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(0.0_f32, Color32::TRANSPARENT)),
                        )
                        .clicked()
                    {
                        let cur = self.zoom_pct;
                        self.zoom = Zoom::Fixed((cur + 0.1).min(8.0));
                    }
                    ui.label(
                        RichText::new(fill(lang, "zoom_label", &[&format!("{:.0}", self.zoom_pct * 100.0)]))
                            .size(12.0)
                            .color(TEXT_3),
                    );

                    // B 站徽章（GitHub 同款 shields.io 图）
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(tex) = &self.badge {
                            let sized = egui::load::SizedTexture::new(tex.id(), self.badge_px);
                            let resp = ui.add(
                                egui::Image::new(sized).sense(egui::Sense::click()),
                            );
                            if resp.clicked() {
                                open_with_default(BADGE_URL);
                            }
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                        }
                        ui.label(
                            RichText::new(t(lang, "footer_hint")).size(12.0).color(TEXT_3),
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
        self.titlebar(ctx);
        self.commandbar(ctx);
        self.statusbar(ctx);
        // 先建底栏再画中央面板：egui 按面板创建顺序布局，否则中央区会被底栏压住
        self.footer(ctx);
        self.preview(ctx);
    }
}

/// 标题栏窗口按钮的种类（图形全部手绘，不用字体字形，避免不同字体下大小不一）。
#[derive(Clone, Copy)]
enum CapKind {
    Min,
    Max,
    Restore,
    Close,
}

/// 标题栏上的窗口按钮：46x32，hover 时铺底色，图标用线段/矩形手绘。
fn caption_button(ui: &mut egui::Ui, kind: CapKind, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(46.0, 32.0), egui::Sense::click());
    let hovered = resp.hovered();
    let is_close = matches!(kind, CapKind::Close);
    if hovered {
        let bg = if is_close { CLOSE_HOVER } else { CARD_HI };
        ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    }
    let color = if hovered && is_close {
        Color32::WHITE
    } else {
        TEXT_2
    };
    let p = ui.painter();
    let c = rect.center();
    let line = Stroke::new(1.0_f32, color);
    match kind {
        CapKind::Min => {
            p.line_segment([c - Vec2::new(5.0, 1.0), c + Vec2::new(5.0, 1.0)], line);
        }
        CapKind::Max => {
            let r = Rect::from_center_size(c - Vec2::new(0.5, 0.5), Vec2::new(9.0, 9.0));
            p.rect_stroke(r, CornerRadius::ZERO, line, egui::StrokeKind::Middle);
        }
        CapKind::Restore => {
            let back = Rect::from_center_size(c + Vec2::new(1.5, -1.5), Vec2::new(8.0, 8.0));
            let front = Rect::from_center_size(c - Vec2::new(1.5, 1.5), Vec2::new(8.0, 8.0));
            p.rect_stroke(back, CornerRadius::ZERO, line, egui::StrokeKind::Middle);
            p.rect_filled(front, CornerRadius::ZERO, MICA);
            p.rect_stroke(front, CornerRadius::ZERO, line, egui::StrokeKind::Middle);
        }
        CapKind::Close => {
            p.line_segment(
                [c - Vec2::new(4.5, 4.5), c + Vec2::new(4.5, 4.5)],
                line,
            );
            p.line_segment(
                [c - Vec2::new(4.5, -4.5), c + Vec2::new(4.5, -4.5)],
                line,
            );
        }
    }
    let clicked = resp.clicked();
    resp.on_hover_text(tip);
    clicked
}

/// Win11 圆角窗口：DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE = 圆角)。
#[cfg(windows)]
fn apply_rounded_corners(cc: &eframe::CreationContext) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut std::ffi::c_void,
            attr: u32,
            value: *const std::ffi::c_void,
            size: u32,
        ) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: i32 = 2;

    let Ok(handle) = cc.window_handle() else {
        return;
    };
    if let RawWindowHandle::Win32(w) = handle.as_raw() {
        unsafe {
            DwmSetWindowAttribute(
                w.hwnd.get() as *mut std::ffi::c_void,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &DWMWCP_ROUND as *const i32 as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

#[cfg(not(windows))]
fn apply_rounded_corners(_cc: &eframe::CreationContext) {}

/// 界面字体：Segoe UI（拉丁）+ 微软雅黑（中文）。
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, path) in [
        ("segoe", "C:/Windows/Fonts/segoeui.ttf"),
        ("seguisb", "C:/Windows/Fonts/seguisb.ttf"),
        ("cjk", "C:/Windows/Fonts/msyh.ttc"),
        ("cjk2", "C:/Windows/Fonts/simhei.ttf"),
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

/// 整体视觉：Fluent 深色。
fn install_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals.panel_fill = MICA;
    style.visuals.window_fill = MICA;
    style.visuals.window_stroke = Stroke::new(1.0_f32, STROKE);
    style.visuals.widgets.noninteractive.bg_fill = CARD;
    style.visuals.widgets.noninteractive.weak_bg_fill = CARD;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, STROKE);
    style.visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    style.visuals.widgets.inactive.bg_fill = CARD;
    style.visuals.widgets.inactive.weak_bg_fill = CARD;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, STROKE);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    style.visuals.widgets.hovered.bg_fill = CARD_HI;
    style.visuals.widgets.hovered.weak_bg_fill = CARD_HI;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, STROKE_HI);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    style.visuals.widgets.active.bg_fill = CARD_HI;
    style.visuals.widgets.active.weak_bg_fill = CARD_HI;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(6);
    style.visuals.selection.bg_fill = ACCENT;
    style.visuals.hyperlink_color = ACCENT;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(20.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(13.5, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(13.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(12.0, egui::FontFamily::Proportional),
    );
    ctx.set_style(style);
}

/// 用系统默认程序打开文件或链接。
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
            .with_decorations(false)
            .with_inner_size([1080.0, 780.0])
            .with_min_inner_size([560.0, 420.0])
            .with_title("Table to Image (egui cross-platform prototype)"),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "Table to Image (egui cross-platform prototype)",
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
        eprintln!("Failed to start window: {}", e);
    }
}