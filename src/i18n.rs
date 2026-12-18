//! 界面文案表：中英双语。
//!
//! 键名固定，`t(lang, key)` 返回对应语言的静态字符串；
//! 带参数的文案用 `{}` 占位，调用方直接 `format!(t(lang, key), args...)`。

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    /// 切换按钮上显示的目标语言（当前是中文就显示 EN，反之显示「中文」）。
    pub fn switch_label(self) -> &'static str {
        match self {
            Lang::Zh => "EN",
            Lang::En => "中文",
        }
    }

    pub fn toggle(self) -> Lang {
        match self {
            Lang::Zh => Lang::En,
            Lang::En => Lang::Zh,
        }
    }

    pub fn parse(s: &str) -> Lang {
        if s.eq_ignore_ascii_case("en") || s.eq_ignore_ascii_case("english") {
            Lang::En
        } else {
            Lang::Zh
        }
    }
}

const ZH: &[(&str, &str)] = &[
    ("app_title", "表格转图片工具"),
    ("app_subtitle", "xlsx → 高清 PNG"),
    ("win_title", "表格转图片工具（egui 跨平台原型）"),
    ("btn_open", "打开图片"),
    ("btn_copy", "复制图片"),
    ("btn_convert", "转换"),
    ("hint_path", "把 .xlsx 拖进来，或粘贴完整路径"),
    ("status_hint", "把 .xlsx 拖进窗口，或在上方填路径后点「转换」"),
    ("status_need_file", "请先选择 xlsx 文件"),
    ("status_converting", "正在转换 {} ..."),
    ("status_png_err", "PNG 编码失败: {}"),
    ("status_write_err", "写入 PNG 失败: {}"),
    ("status_generated", "已生成 {}"),
    ("status_convert_err", "转换失败: {}"),
    ("status_no_copy", "还没有可复制的图片"),
    ("status_copied", "图片已复制到剪贴板（可直接 Ctrl+V 粘贴）"),
    ("status_copy_err", "复制失败: {}"),
    ("status_clip_err", "剪贴板不可用: {}"),
    ("status_no_open", "还没有可打开的图片"),
    ("status_open_err", "打开失败：系统没有可用的默认看图程序"),
    ("drop_hint", "松开鼠标即可转换"),
    ("empty_hint", "把 .xlsx 拖到这里，或在上方输入路径后点「转换」"),
    ("zoom_fit", "适应窗口"),
    ("zoom_original", "原始大小"),
    ("zoom_label", "缩放 {}%"),
    ("footer_hint", "拖入 xlsx 即可转换 · 同目录生成同名 PNG"),
    ("meta_line", "{} x {} px（2x 高清） · MDW {} · 字体 {}"),
    ("startup_err", "窗口启动失败: {}"),
    ("cap_min", "最小化"),
    ("cap_max", "最大化"),
    ("cap_restore", "向下还原"),
    ("cap_close", "关闭"),
];

const EN: &[(&str, &str)] = &[
    ("app_title", "Table to Image"),
    ("app_subtitle", "xlsx → high-res PNG"),
    ("win_title", "Table to Image (egui cross-platform prototype)"),
    ("btn_open", "Open image"),
    ("btn_copy", "Copy image"),
    ("btn_convert", "Convert"),
    ("hint_path", "Drop an .xlsx here, or paste the full path"),
    ("status_hint", "Drop an .xlsx into the window, or enter a path and press Convert"),
    ("status_need_file", "Please choose an .xlsx file first"),
    ("status_converting", "Converting {} ..."),
    ("status_png_err", "PNG encoding failed: {}"),
    ("status_write_err", "Failed to write PNG: {}"),
    ("status_generated", "Generated {}"),
    ("status_convert_err", "Conversion failed: {}"),
    ("status_no_copy", "There is no image to copy yet"),
    ("status_copied", "Image copied to clipboard (Ctrl+V to paste)"),
    ("status_copy_err", "Copy failed: {}"),
    ("status_clip_err", "Clipboard unavailable: {}"),
    ("status_no_open", "There is no image to open yet"),
    ("status_open_err", "Failed to open: no default image viewer available"),
    ("drop_hint", "Release the mouse to convert"),
    ("empty_hint", "Drop an .xlsx here, or enter a path above and press Convert"),
    ("zoom_fit", "Fit to window"),
    ("zoom_original", "Original size"),
    ("zoom_label", "Zoom {}%"),
    ("footer_hint", "Drop an xlsx to convert · the PNG is saved next to it"),
    ("meta_line", "{} x {} px (2x high-res) · MDW {} · font {}"),
    ("startup_err", "Failed to start window: {}"),
    ("cap_min", "Minimize"),
    ("cap_max", "Maximize"),
    ("cap_restore", "Restore"),
    ("cap_close", "Close"),
];

/// 取文案；键不存在时返回空串（不 panic，便于加语言时漏键仍能编译运行）。
pub fn t(lang: Lang, key: &str) -> &'static str {
    let table = match lang {
        Lang::Zh => ZH,
        Lang::En => EN,
    };
    table
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
        .unwrap_or("")
}

/// 把文案里的 `{}` 占位依次替换成给定参数。
///
/// 之所以不用 `format!`：`format!` 的格式串必须是字面量，而这里的模板来自运行时
/// 的语言表，只能是 `&'static str`。
pub fn fill(lang: Lang, key: &str, args: &[&str]) -> String {
    let mut s = t(lang, key).to_string();
    for a in args {
        s = s.replacen("{}", a, 1);
    }
    s
}
