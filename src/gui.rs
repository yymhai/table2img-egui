//! egui 窗口外壳：标题栏 / 工具条 / 状态区 / 等比自适应预览 / 缩放条。
//!
//! 预览默认「适应窗口」（按可用区域等比缩放，不裁切、不拉伸），
//! 也可以固定缩放百分比并滚动查看。
//!
//! 界面文案中英双语：标题栏右侧按钮切换，语言存 App::lang；
//! 状态行与图片信息在绘制时按当前语言渲染，所以切换后立即生效。

use std::path::Path;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    Stroke, Vec2, ViewportBuilder,
};

use crate::i18n::{fill, t, Lang};
use crate::{image_to_rgba, render};

const BG: Color32 = Color32::from_rgb(238, 241, 246);
const CARD: Color32 = Color32::from_rgb(255, 255, 255);
const BORDER: Color32 = Color32::from_rgb(216, 224, 236);
const TEXT: Color32 = Color32::from_rgb(31, 45, 61);
const MUTED: Color32 = Color32::from_rgb(107, 119, 133);
const ACCENT: Color32 = Color32::from_rgb(47, 111, 237);
const OK: Color32 = Color32::from_rgb(31, 157, 85);
const ERR: Color32 = Color32::from_rgb(192, 57, 43);

/// 作者 B 站主页（底栏徽章点击后用系统默认浏览器打开）。
const BILIBILI_URL: &str = "https://space.bilibili.com/385101157";

#[derive(Clone, Copy, PartialEq)]
enum Zoom {
    /// 适应窗口：按可用区域等比缩放
    Fit,
    /// 固定缩放比例（可滚动查看）
    Fixed(f32),
}

/// 状态行内容：保存结构化数据，绘制时按当前语言渲染（切换语言立即生效）。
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
}

pub struct App {
    path: String,
    lang: Lang,
    status: Status,
    texture: Option<egui::TextureHandle>,
    rgba: Option<Vec<u8>>,
    /// 图片信息：(宽, 高, MDW, 字体名)，绘制时按语言格式化。
    meta: Option<(String, String, String, String)>,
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
                    Ok(()) => {
                        self.status = Status::Copied;
                    }
                    Err(e) => {
                        self.status = Status::CopyErr(e.to_string());
                    }
                }
            }
            Err(e) => {
                self.status = Status::ClipErr(e.to_string());
            }
        }
    }

    fn open_image(&mut self) {
        let Some(p) = self.out_png.clone() else {
            self.status = Status::NoOpen;
            return;
        };
        let ok = open_with_default(&p);
        if !ok {
            self.status = Status::OpenErr;
        }
    }

    fn header(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        egui::TopBottomPanel::top("header")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(18, 14)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t(lang, "app_title")).size(20.0).strong().color(TEXT));
                    ui.label(
                        RichText::new(t(lang, "app_subtitle"))
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(lang.switch_label()).clicked() {
                            self.lang = lang.toggle();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                                t(self.lang, "win_title").to_string(),
                            ));
                        }
                        if ui.button(t(self.lang, "btn_open")).clicked() {
                            self.open_image();
                        }
                        if ui.button(t(self.lang, "btn_copy")).clicked() {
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
                                    .hint_text(t(self.lang, "hint_path")),
                            );
                            if resp.changed() {
                                self.path = text.clone();
                            }
                            if ui
                                .add_sized(
                                    [btn_w, 26.0],
                                    egui::Button::new(t(self.lang, "btn_convert")),
                                )
                                .clicked()
                            {
                                let p = self.path.clone();
                                self.convert(ctx, &p);
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let err = matches!(
                                self.status,
                                Status::NeedFile
                                    | Status::PngErr(_)
                                    | Status::WriteErr(_)
                                    | Status::ConvertErr(_)
                                    | Status::NoCopy
                                    | Status::CopyErr(_)
                                    | Status::ClipErr(_)
                                    | Status::NoOpen
                                    | Status::OpenErr
                            );
                            let dot = if err { ERR } else { OK };
                            ui.label(RichText::new("●").size(11.0).color(dot));
                            ui.label(RichText::new(self.status.text(self.lang)).color(TEXT));
                        });
                        if let Some((w, h, mdw, font)) = &self.meta {
                            ui.label(
                                RichText::new(fill(
                                    self.lang,
                                    "meta_line",
                                    &[w, h, mdw, font],
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                        }
                    });
            });
    }

    fn preview(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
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
                    t(self.lang, "empty_hint"),
                    FontId::proportional(15.0),
                    MUTED,
                );
            }
        }
    }

    fn footer(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        egui::TopBottomPanel::bottom("footer")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(18, 10)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.zoom == Zoom::Fit, t(lang, "zoom_fit"))
                        .clicked()
                    {
                        self.zoom = Zoom::Fit;
                    }
                    if ui
                        .selectable_label(
                            matches!(self.zoom, Zoom::Fixed(z) if (z - 1.0).abs() < 0.001),
                            t(lang, "zoom_original"),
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
                        RichText::new(fill(
                            lang,
                            "zoom_label",
                            &[&format!("{:.0}", self.zoom_pct * 100.0)],
                        ))
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // 作者 B 站徽章（点击用系统默认浏览器打开主页）
                        if bilibili_badge(ui).clicked() {
                            open_with_default(BILIBILI_URL);
                        }
                        ui.label(
                            RichText::new(t(lang, "footer_hint")).size(12.0).color(MUTED),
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

/// B 站徽章（对齐 shields.io 样式）：左段深灰 = 白色小电视图标 + "Bilibili"，
/// 右段粉色 = "云樱梦海"；悬停变亮，点击打开个人主页。
fn bilibili_badge(ui: &mut egui::Ui) -> egui::Response {
    const H: f32 = 24.0;
    const W_LEFT: f32 = 88.0;
    const W_RIGHT: f32 = 64.0;
    const W: f32 = W_LEFT + W_RIGHT;
    const DARK: Color32 = Color32::from_rgb(60, 60, 60);
    const DARK_HOVER: Color32 = Color32::from_rgb(76, 76, 76);
    const PINK: Color32 = Color32::from_rgb(251, 114, 153);
    const PINK_HOVER: Color32 = Color32::from_rgb(255, 133, 170);

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(W, H), egui::Sense::click());
    let (dark, pink) = if resp.hovered() {
        (DARK_HOVER, PINK_HOVER)
    } else {
        (DARK, PINK)
    };
    let p = ui.painter();
    let r = H / 2.0;
    const RR: u8 = 12; // CornerRadius 用 u8（H/2 = 12px）

    // 左段（深灰）：整段圆角，再用方块把右端补成直角
    let left = Rect::from_min_size(rect.left_top(), Vec2::new(W_LEFT, H));
    p.rect_filled(left, CornerRadius::same(RR), dark);
    p.rect_filled(
        Rect::from_min_size(
            left.right_top() - Vec2::new(r, 0.0),
            Vec2::new(r, H),
        ),
        CornerRadius::ZERO,
        dark,
    );

    // 右段（粉色）：整段圆角，再用方块把左端补成直角
    let right = Rect::from_min_size(
        rect.left_top() + Vec2::new(W_LEFT, 0.0),
        Vec2::new(W_RIGHT, H),
    );
    p.rect_filled(right, CornerRadius::same(RR), pink);
    p.rect_filled(
        Rect::from_min_size(right.left_top(), Vec2::new(r, H)),
        CornerRadius::ZERO,
        pink,
    );

    // 白色小电视图标：天线 + 机身轮廓 + 两只眼睛
    let icon = Rect::from_min_size(
        rect.left_top() + Vec2::new(9.0, 8.0),
        Vec2::new(14.0, 11.0),
    );
    p.line_segment(
        [icon.left_top(), icon.left_top() + Vec2::new(-2.5, -3.5)],
        Stroke::new(1.5_f32, Color32::WHITE),
    );
    p.line_segment(
        [icon.right_top(), icon.right_top() + Vec2::new(2.5, -3.5)],
        Stroke::new(1.5_f32, Color32::WHITE),
    );
    p.rect_stroke(
        icon,
        CornerRadius::same(2),
        Stroke::new(1.6_f32, Color32::WHITE),
        egui::StrokeKind::Middle,
    );
    p.circle_filled(icon.center() - Vec2::new(2.6, 0.0), 1.15, Color32::WHITE);
    p.circle_filled(icon.center() + Vec2::new(2.6, 0.0), 1.15, Color32::WHITE);

    // 左段文字
    p.text(
        rect.left_top() + Vec2::new(29.0, H / 2.0),
        Align2::LEFT_CENTER,
        "Bilibili",
        FontId::proportional(12.0),
        Color32::WHITE,
    );
    // 右段文字
    p.text(
        rect.left_top() + Vec2::new(W_LEFT + 8.0, H / 2.0),
        Align2::LEFT_CENTER,
        "云樱梦海",
        FontId::proportional(12.0),
        Color32::WHITE,
    );
    resp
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
