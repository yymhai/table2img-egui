//! 纯 Rust 数据层：从 xlsx 读取 zip/XML、样式、主题、工作表与公式求值。
//! 由 table2img 的 main.rs 抽出，去掉了全部 Win32/GDI 绑定，可跨平台复用。

use std::collections::HashMap;
use std::fs;
use std::io::Read;

// ======================= XLSX 读取 =======================
pub struct ZipData { pub data: Vec<u8>, pub entries: Vec<(String, u16, u32, u32)> }

impl ZipData {
    pub fn open(path: &str) -> Result<ZipData, String> {
        let data = fs::read(path).map_err(|e| format!("读取失败: {}", e))?;
        if data.len() < 22 { return Err("不是有效的 xlsx 文件".into()); }
        let mut eocd: Option<usize> = None;
        let start = data.len().saturating_sub(65557);
        let mut i = data.len() - 22;
        loop {
            if data[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] { eocd = Some(i); break; }
            if i == start { break; }
            i -= 1;
        }
        let e = eocd.ok_or_else(|| "不是有效的 xlsx 文件".to_string())?;
        let total = u16::from_le_bytes([data[e + 10], data[e + 11]]) as usize;
        let mut p = u32::from_le_bytes([data[e + 16], data[e + 17], data[e + 18], data[e + 19]]) as usize;
        let mut entries = Vec::new();
        for _ in 0..total {
            if p + 46 > data.len() || data[p..p + 4] != [0x50, 0x4b, 0x01, 0x02] { break; }
            let method = u16::from_le_bytes([data[p + 10], data[p + 11]]);
            let csize = u32::from_le_bytes([data[p + 20], data[p + 21], data[p + 22], data[p + 23]]);
            let nlen = u16::from_le_bytes([data[p + 28], data[p + 29]]) as usize;
            let elen = u16::from_le_bytes([data[p + 30], data[p + 31]]) as usize;
            let clen = u16::from_le_bytes([data[p + 32], data[p + 33]]) as usize;
            let loff = u32::from_le_bytes([data[p + 42], data[p + 43], data[p + 44], data[p + 45]]);
            let name = String::from_utf8_lossy(&data[p + 46..p + 46 + nlen]).to_string();
            entries.push((name, method, csize, loff));
            p += 46 + nlen + elen + clen;
        }
        Ok(ZipData { data, entries })
    }

    pub fn get(&self, name: &str) -> Option<Vec<u8>> {
        let ent = self.entries.iter().find(|e| e.0 == name)?.clone();
        let d = &self.data;
        let p = ent.3 as usize;
        if p + 30 > d.len() { return None; }
        let nlen = u16::from_le_bytes([d[p + 26], d[p + 27]]) as usize;
        let elen = u16::from_le_bytes([d[p + 28], d[p + 29]]) as usize;
        let ds = p + 30 + nlen + elen;
        let de = ds + ent.2 as usize;
        if de > d.len() { return None; }
        let raw = &d[ds..de];
        if ent.1 == 0 {
            Some(raw.to_vec())
        } else if ent.1 == 8 {
            let mut dec = flate2::read::DeflateDecoder::new(raw);
            let mut out = Vec::new();
            dec.read_to_end(&mut out).ok()?;
            Some(out)
        } else {
            None
        }
    }

    pub fn get_str(&self, name: &str) -> Option<String> {
        self.get(name).map(|b| String::from_utf8_lossy(&b).to_string())
    }
}

// ---------- 极简 XML DOM ----------
#[derive(Debug, Clone)]
pub struct XNode {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<XNode>,
    pub text: String,
}
pub fn local(n: &str) -> &str { n.rsplit(':').next().unwrap_or(n) }
impl XNode {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
    pub fn child<'a>(&'a self, name: &str) -> Option<&'a XNode> {
        self.children.iter().find(|c| local(&c.name) == name)
    }
    pub fn kids<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XNode> {
        self.children.iter().filter(move |c| local(&c.name) == name)
    }
    pub fn all_text<'a>(&'a self, out: &mut Vec<&'a str>) {
        if local(&self.name) == "t" { out.push(self.text.as_str()); }
        for c in &self.children { c.all_text(out); }
    }
}
pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') { return s.to_string(); }
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let b = s.as_bytes();
    while i < b.len() {
        if b[i] == b'&' {
            if let Some(rel) = s[i..].find(';') {
                let ent = &s[i + 1..i + rel];
                let rep: Option<char> = match ent {
                    "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'),
                    "quot" => Some('"'), "apos" => Some('\''),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
                    _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                    _ => None,
                };
                if let Some(ch) = rep { out.push(ch); i += rel + 1; continue; }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}
pub fn parse_xml(s: &str) -> XNode {
    let b = s.as_bytes();
    let len = b.len();
    let mut i = 0usize;
    let mut stack: Vec<XNode> = vec![XNode { name: "#doc".into(), attrs: Vec::new(), children: Vec::new(), text: String::new() }];
    while i < len {
        if b[i] == b'<' {
            if i + 1 < len && b[i + 1] == b'!' {
                if s[i..].starts_with("<!--") {
                    if let Some(e) = s[i + 4..].find("-->") { i += 4 + e + 3; continue; }
                }
                if s[i..].starts_with("<![CDATA[") {
                    if let Some(e) = s[i + 9..].find("]]>") { i += 9 + e + 3; continue; }
                }
                if let Some(e) = s[i..].find('>') { i += e + 1; continue; } else { break; }
            }
            if i + 1 < len && b[i + 1] == b'?' {
                if let Some(e) = s[i..].find("?>") { i += e + 2; continue; } else { break; }
            }
            if i + 1 < len && b[i + 1] == b'/' {
                if let Some(e) = s[i..].find('>') {
                    if stack.len() > 1 { let n = stack.pop().unwrap(); stack.last_mut().unwrap().children.push(n); }
                    i += e + 1; continue;
                } else { break; }
            }
            let start = i + 1;
            let mut j = start;
            let mut quote = 0u8;
            while j < len {
                let ch = b[j];
                if quote != 0 { if ch == quote { quote = 0; } }
                else if ch == b'"' || ch == b'\'' { quote = ch; }
                else if ch == b'>' { break; }
                j += 1;
            }
            if j >= len { break; }
            let mut inner = &s[start..j];
            let self_close = inner.ends_with('/');
            if self_close { inner = &inner[..inner.len() - 1]; }
            let ib = inner.as_bytes();
            let il = ib.len();
            let mut k = 0usize;
            while k < il && !ib[k].is_ascii_whitespace() { k += 1; }
            let name = inner[..k].to_string();
            let mut attrs = Vec::new();
            while k < il {
                while k < il && ib[k].is_ascii_whitespace() { k += 1; }
                if k >= il { break; }
                let ns = k;
                while k < il && ib[k] != b'=' && !ib[k].is_ascii_whitespace() { k += 1; }
                let an = inner[ns..k].to_string();
                while k < il && ib[k].is_ascii_whitespace() { k += 1; }
                if k < il && ib[k] == b'=' { k += 1; }
                while k < il && ib[k].is_ascii_whitespace() { k += 1; }
                let av;
                if k < il && (ib[k] == b'"' || ib[k] == b'\'') {
                    let q = ib[k];
                    k += 1;
                    let vs = k;
                    while k < il && ib[k] != q { k += 1; }
                    av = decode_entities(&inner[vs..k]);
                    if k < il { k += 1; }
                } else {
                    let vs = k;
                    while k < il && !ib[k].is_ascii_whitespace() { k += 1; }
                    av = decode_entities(&inner[vs..k]);
                }
                attrs.push((an, av));
            }
            let node = XNode { name, attrs, children: Vec::new(), text: String::new() };
            if self_close { stack.last_mut().unwrap().children.push(node); }
            else { stack.push(node); }
            i = j + 1;
        } else {
            let start = i;
            while i < len && b[i] != b'<' { i += 1; }
            let raw = &s[start..i];
            if !raw.trim().is_empty() {
                let t = decode_entities(raw);
                stack.last_mut().unwrap().text.push_str(&t);
            }
        }
    }
    while stack.len() > 1 { let n = stack.pop().unwrap(); stack.last_mut().unwrap().children.push(n); }
    let mut doc = stack.pop().unwrap();
    if doc.children.len() == 1 { doc.children.remove(0) } else { doc }
}

// ---------- 样式解析 ----------
#[derive(Clone)]
pub struct FontDef { pub name: String, pub sz: f64, pub bold: bool, pub color: u32 }
#[derive(Clone, Copy, Default)]
pub struct BorderDef { pub left: Option<u32>, pub right: Option<u32>, pub top: Option<u32>, pub bottom: Option<u32> }
#[derive(Clone)]
pub struct XfDef { pub num_fmt: u32, pub font: usize, pub fill: usize, pub border: usize, pub halign: Option<String>, pub valign: Option<String> }
pub struct Styles {
    pub num_fmts: HashMap<u32, String>,
    pub fonts: Vec<FontDef>,
    pub fills: Vec<Option<u32>>,
    pub borders: Vec<BorderDef>,
    pub xfs: Vec<XfDef>,
    pub normal_name: String,
    pub normal_sz: f64,
}

pub fn hls_to_rgb(h: f64, l: f64, s: f64) -> (f64, f64, f64) {
    if s == 0.0 { return (l, l, l); }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hk = |mut t: f64| -> f64 {
        if t < 0.0 { t += 1.0; }
        if t > 1.0 { t -= 1.0; }
        if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t }
        else if t < 0.5 { q }
        else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 }
        else { p }
    };
    (hk(h + 1.0 / 3.0), hk(h), hk(h - 1.0 / 3.0))
}

pub fn apply_tint(rgb: u32, tint: f64) -> u32 {
    if tint == 0.0 { return rgb; }
    let r = ((rgb >> 16) & 0xFF) as f64 / 255.0;
    let g = ((rgb >> 8) & 0xFF) as f64 / 255.0;
    let b = (rgb & 0xFF) as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let (h, s);
    if max == min { h = 0.0; s = 0.0; }
    else {
        let d = max - min;
        s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
        h = if max == r { ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0 }
            else if max == g { ((b - r) / d + 2.0) / 6.0 }
            else { ((r - g) / d + 4.0) / 6.0 };
    }
    let l2 = if tint < 0.0 { l * (1.0 + tint) } else { l * (1.0 - tint) + tint };
    let l2 = l2.max(0.0).min(1.0);
    let (r2, g2, b2) = hls_to_rgb(h, l2, s);
    let cv = |x: f64| -> u32 { (x * 255.0).round().max(0.0).min(255.0) as u32 };
    (cv(r2) << 16) | (cv(g2) << 8) | cv(b2)
}

pub fn resolve_color(n: &XNode, theme: &[u32; 12]) -> Option<u32> {
    let tint = n.attr("tint").and_then(|t| t.trim().parse::<f64>().ok()).unwrap_or(0.0);
    if let Some(rgb) = n.attr("rgb") {
        let s = rgb.trim();
        if s.len() >= 6 {
            if let Ok(v) = u32::from_str_radix(&s[s.len() - 6..], 16) { return Some(apply_tint(v, tint)); }
        }
    }
    if let Some(t) = n.attr("theme") {
        if let Ok(idx) = t.trim().parse::<usize>() {
            if idx < 12 { return Some(apply_tint(theme[idx], tint)); }
        }
    }
    if n.attr("auto").is_some() { return Some(0x000000); }
    None
}

pub fn load_theme(zip: &ZipData) -> [u32; 12] {
    let mut theme: [u32; 12] = [0xFFFFFF, 0x000000, 0xE7E6E6, 0x44546A, 0x5B9BD5, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x4472C4, 0x70AD47, 0x0563C1, 0x954F72];
    if let Some(s) = zip.get_str("xl/theme/theme1.xml") {
        let root = parse_xml(&s);
        let mut scheme: Option<&XNode> = None;
        pub fn find<'a>(n: &'a XNode, out: &mut Option<&'a XNode>) {
            if local(&n.name) == "clrScheme" && out.is_none() { *out = Some(n); }
            for c in &n.children { find(c, out); }
        }
        find(&root, &mut scheme);
        if let Some(sc) = scheme {
            let order = ["lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
            for (idx, nm) in order.iter().enumerate() {
                if let Some(child) = sc.children.iter().find(|c| local(&c.name) == *nm) {
                    for cc in &child.children {
                        let l = local(&cc.name);
                        if l == "srgbClr" {
                            if let Some(v) = cc.attr("val") {
                                if v.len() == 6 { if let Ok(x) = u32::from_str_radix(v, 16) { theme[idx] = x; } }
                            }
                        } else if l == "sysClr" {
                            if let Some(v) = cc.attr("lastClr") {
                                if v.len() == 6 { if let Ok(x) = u32::from_str_radix(v, 16) { theme[idx] = x; } }
                            }
                        }
                    }
                }
            }
        }
    }
    theme
}

pub fn load_styles(zip: &ZipData, theme: &[u32; 12]) -> Styles {
    let mut st = Styles { num_fmts: HashMap::new(), fonts: Vec::new(), fills: Vec::new(), borders: Vec::new(), xfs: Vec::new(), normal_name: "Calibri".into(), normal_sz: 11.0 };
    st.num_fmts.insert(9, "0%".into());
    st.num_fmts.insert(10, "0.00%".into());
    let s = match zip.get_str("xl/styles.xml") { Some(s) => s, None => return st };
    let root = parse_xml(&s);
    if let Some(nfs) = root.child("numFmts") {
        for nf in nfs.kids("numFmt") {
            if let (Some(id), Some(code)) = (nf.attr("numFmtId"), nf.attr("formatCode")) {
                if let Ok(idv) = id.parse::<u32>() { st.num_fmts.insert(idv, code.to_string()); }
            }
        }
    }
    if let Some(fonts) = root.child("fonts") {
        for f in fonts.kids("font") {
            let mut fd = FontDef { name: f.child("name").and_then(|n| n.attr("val")).unwrap_or("Calibri").to_string(), sz: 11.0, bold: false, color: 0x000000 };
            if let Some(sz) = f.child("sz") { if let Some(v) = sz.attr("val") { if let Ok(x) = v.parse::<f64>() { fd.sz = x; } } }
            if let Some(bb) = f.child("b") { let v = bb.attr("val").unwrap_or("1"); fd.bold = v != "0" && v != "false"; }
            if let Some(c) = f.child("color") { if let Some(rgb) = resolve_color(c, theme) { fd.color = rgb; } }
            st.fonts.push(fd);
        }
    }
    if let Some(fills) = root.child("fills") {
        for f in fills.kids("fill") {
            let mut solid = None;
            if let Some(pf) = f.child("patternFill") {
                if pf.attr("patternType") == Some("solid") {
                    if let Some(fg) = pf.child("fgColor") { solid = resolve_color(fg, theme); }
                }
            }
            st.fills.push(solid);
        }
    }
    if let Some(borders) = root.child("borders") {
        for b in borders.kids("border") {
            let mut bd = BorderDef::default();
            let side = |nm: &str| -> Option<u32> {
                let el = b.child(nm)?;
                if el.attr("style").is_none() { return None; }
                Some(el.child("color").and_then(|c| resolve_color(c, theme)).unwrap_or(0x000000))
            };
            bd.left = side("left"); bd.right = side("right"); bd.top = side("top"); bd.bottom = side("bottom");
            st.borders.push(bd);
        }
    }
    // Normal 样式字体（列宽 MDW 基准）
    let mut xfid = 0usize;
    if let Some(cs) = root.child("cellStyles") {
        for c in cs.kids("cellStyle") {
            if c.attr("name") == Some("Normal") {
                xfid = c.attr("xfId").and_then(|v| v.parse().ok()).unwrap_or(0);
            }
        }
    }
    if let Some(csx) = root.child("cellStyleXfs") {
        if let Some(x) = csx.kids("xf").nth(xfid) {
            if let Some(fi) = x.attr("fontId").and_then(|v| v.parse::<usize>().ok()) {
                if let Some(fd) = st.fonts.get(fi) {
                    st.normal_name = fd.name.clone();
                    st.normal_sz = fd.sz;
                }
            }
        }
    }
    if let Some(xfs) = root.child("cellXfs") {
        for xf in xfs.kids("xf") {
            let gi = |k: &str| -> usize { xf.attr(k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0) };
            let mut hal = None;
            let mut val = None;
            if let Some(al) = xf.child("alignment") {
                hal = al.attr("horizontal").map(|s| s.to_string());
                val = al.attr("vertical").map(|s| s.to_string());
            }
            st.xfs.push(XfDef { num_fmt: gi("numFmtId") as u32, font: gi("fontId"), fill: gi("fillId"), border: gi("borderId"), halign: hal, valign: val });
        }
    }
    st
}

// ---------- 工作表解析 ----------
#[derive(Clone)]
pub struct RawCell { pub style: usize, pub t: String, pub v: Option<String>, pub f: Option<String>, pub is_text: Option<String> }
pub struct Sheet {
    pub cells: HashMap<(u32, u32), RawCell>,
    pub merges: Vec<(u32, u32, u32, u32)>,
    pub col_ranges: Vec<(u32, u32, f64)>,
    pub default_col_w: f64,
    pub row_heights: HashMap<u32, f64>,
    pub default_row_h: f64,
    pub max_r: u32,
    pub max_c: u32,
}

pub fn parse_ref(s: &str) -> Option<(u32, u32)> {
    let mut col: u32 = 0;
    let mut i = 0usize;
    let b = s.as_bytes();
    while i < b.len() && b[i].is_ascii_alphabetic() {
        let ch = b[i].to_ascii_uppercase();
        col = col * 26 + (ch - b'A' + 1) as u32;
        i += 1;
    }
    if i == 0 || i >= b.len() { return None; }
    let row: u32 = s[i..].parse().ok()?;
    Some((row, col))
}

pub fn load_sheet(zip: &ZipData) -> Result<Sheet, String> {
    // 找第一个工作表路径（优先通过 workbook.xml.rels 映射）
    let mut sheet_path: Option<String> = None;
    if let (Some(wb), Some(rels)) = (zip.get_str("xl/workbook.xml"), zip.get_str("xl/_rels/workbook.xml.rels")) {
        let wbroot = parse_xml(&wb);
        let relroot = parse_xml(&rels);
        let mut rid = None;
        if let Some(sheets) = wbroot.child("sheets") {
            if let Some(sh) = sheets.kids("sheet").next() {
                rid = sh.attr("r:id").map(|s| s.to_string()).or_else(|| sh.attr("id").map(|s| s.to_string()));
            }
        }
        if let Some(rid) = rid {
            for r in relroot.kids("Relationship") {
                if r.attr("Id") == Some(rid.as_str()) {
                    if let Some(t) = r.attr("Target") {
                        let t = t.trim_start_matches('/');
                        let p = if let Some(rest) = t.strip_prefix("xl/") { format!("xl/{}", rest) } else { format!("xl/{}", t) };
                        if zip.entries.iter().any(|e| e.0 == p) { sheet_path = Some(p); }
                    }
                }
            }
        }
    }
    if sheet_path.is_none() {
        let mut cands: Vec<&String> = zip.entries.iter().map(|e| &e.0).filter(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")).collect();
        cands.sort();
        if let Some(c) = cands.first() { sheet_path = Some((*c).clone()); }
    }
    let sp = sheet_path.ok_or_else(|| "xlsx 中没有找到工作表".to_string())?;
    let s = zip.get_str(&sp).ok_or_else(|| "读取工作表失败".to_string())?;
    let root = parse_xml(&s);

    let mut sheet = Sheet {
        cells: HashMap::new(), merges: Vec::new(), col_ranges: Vec::new(),
        default_col_w: 8.43, row_heights: HashMap::new(), default_row_h: 16.5, max_r: 0, max_c: 0,
    };
    if let Some(sfp) = root.child("sheetFormatPr") {
        if let Some(v) = sfp.attr("defaultColWidth") { if let Ok(x) = v.parse::<f64>() { sheet.default_col_w = x; } }
        if let Some(v) = sfp.attr("defaultRowHeight") { if let Ok(x) = v.parse::<f64>() { sheet.default_row_h = x; } }
    }
    if let Some(cols) = root.child("cols") {
        for c in cols.kids("col") {
            let (mi, ma, w) = match (c.attr("min"), c.attr("max"), c.attr("width")) {
                (Some(a), Some(b), Some(w)) => (a.parse::<u32>().unwrap_or(0), b.parse::<u32>().unwrap_or(0), w.parse::<f64>().unwrap_or(8.43)),
                _ => continue,
            };
            if mi > 0 && ma >= mi {
                sheet.col_ranges.push((mi, ma.min(1024), w));
            }
        }
    }
    if let Some(sd) = root.child("sheetData") {
        for row in sd.kids("row") {
            let r: u32 = row.attr("r").and_then(|v| v.parse().ok()).unwrap_or(0);
            if r == 0 { continue; }
            let custom = matches!(row.attr("customHeight"), Some("1") | Some("true"));
            if custom {
                if let Some(ht) = row.attr("ht") {
                    if let Ok(h) = ht.parse::<f64>() { sheet.row_heights.insert(r, h); }
                }
            }
            for c in row.kids("c") {
                let cr = c.attr("r").unwrap_or("");
                let (rr, cc) = parse_ref(cr).unwrap_or((r, 0));
                if cc == 0 { continue; }
                let style: usize = c.attr("s").and_then(|v| v.parse().ok()).unwrap_or(0);
                let t = c.attr("t").unwrap_or("").to_string();
                let mut v: Option<String> = None;
                let mut f: Option<String> = None;
                let mut is_text: Option<String> = None;
                if let Some(fn_) = c.child("f") { f = Some(fn_.text.trim().to_string()); }
                if let Some(vn) = c.child("v") { v = Some(vn.text.trim().to_string()); }
                if let Some(isn) = c.child("is") {
                    let mut ts: Vec<&str> = Vec::new();
                    isn.all_text(&mut ts);
                    is_text = Some(ts.join(""));
                }
                if let Some(inner) = c.child("is") {
                    if is_text.is_none() { let mut ts: Vec<&str> = Vec::new(); inner.all_text(&mut ts); is_text = Some(ts.join("")); }
                }
                if rr > sheet.max_r { sheet.max_r = rr; }
                if cc > sheet.max_c { sheet.max_c = cc; }
                sheet.cells.insert((rr, cc), RawCell { style, t, v, f, is_text });
            }
        }
    }
    if let Some(mcs) = root.child("mergeCells") {
        for mc in mcs.kids("mergeCell") {
            if let Some(rf) = mc.attr("ref") {
                if let Some((a, b)) = rf.split_once(':') {
                    if let (Some((r1, c1)), Some((r2, c2))) = (parse_ref(a), parse_ref(b)) {
                        sheet.merges.push((r1, c1, r2, c2));
                        if r2 > sheet.max_r { sheet.max_r = r2; }
                        if c2 > sheet.max_c { sheet.max_c = c2; }
                    }
                }
            }
        }
    }
    Ok(sheet)
}

pub fn load_shared(zip: &ZipData) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(s) = zip.get_str("xl/sharedStrings.xml") {
        let root = parse_xml(&s);
        for si in root.kids("si") {
            let mut ts: Vec<&str> = Vec::new();
            si.all_text(&mut ts);
            out.push(ts.join(""));
        }
    }
    out
}

// ======================= 公式求值 + 数字格式 =======================
pub struct Wb {
    pub sheet: Sheet,
    pub styles: Styles,
    pub shared: Vec<String>,
}

impl Wb {
    pub fn xf(&self, cell: &RawCell) -> Option<&XfDef> {
        if self.styles.xfs.is_empty() { None } else { Some(&self.styles.xfs[cell.style.min(self.styles.xfs.len() - 1)]) }
    }
    pub fn font(&self, cell: &RawCell) -> FontDef {
        self.xf(cell).and_then(|x| self.styles.fonts.get(x.font)).cloned().unwrap_or(FontDef { name: "Calibri".into(), sz: 10.0, bold: false, color: 0 })
    }
    pub fn num_fmt_code(&self, cell: &RawCell) -> String {
        let id = self.xf(cell).map(|x| x.num_fmt).unwrap_or(0);
        self.styles.num_fmts.get(&id).cloned().unwrap_or_else(|| if id == 0 { "General".to_string() } else { "General".to_string() })
    }
    pub fn is_formula_or_num(&self, cell: &RawCell) -> bool {
        if cell.f.is_some() { return true; }
        if cell.is_text.is_some() { return false; }
        matches!(cell.t.as_str(), "" | "n")
    }

    pub fn cell_num(&self, r: u32, c: u32, memo: &mut HashMap<(u32, u32), f64>, depth: u32) -> f64 {
        if depth > 60 { return 0.0; }
        if let Some(v) = memo.get(&(r, c)) { return *v; }
        let cell = match self.sheet.cells.get(&(r, c)) { Some(c) => c, None => return 0.0 };
        let val = if let Some(f) = &cell.f {
            let mut p = Parser { b: f.as_bytes(), i: 0, wb: self, memo, depth: depth + 1 };
            let v = p.expr();
            v
        } else if let Some(vs) = &cell.v {
            vs.trim().parse::<f64>().unwrap_or(0.0)
        } else { 0.0 };
        memo.insert((r, c), val);
        val
    }

    pub fn fmt_value(&self, r: u32, c: u32) -> String {
        let cell = match self.sheet.cells.get(&(r, c)) { Some(c) => c, None => return String::new() };
        let code = self.num_fmt_code(cell);
        match cell.t.as_str() {
            "inlineStr" => return cell.is_text.clone().unwrap_or_default(),
            "s" => {
                if let Some(v) = &cell.v {
                    if let Ok(idx) = v.parse::<usize>() { return self.shared.get(idx).cloned().unwrap_or_default(); }
                }
                return cell.is_text.clone().unwrap_or_default();
            }
            "str" => return cell.v.clone().unwrap_or_default(),
            "b" => return if cell.v.as_deref() == Some("1") { "TRUE".into() } else { "FALSE".into() },
            _ => {}
        }
        if let Some(ftxt) = &cell.f {
            let _ = ftxt;
            let mut memo: HashMap<(u32, u32), f64> = HashMap::new();
            let v = self.cell_num(r, c, &mut memo, 0);
            return fmt_num(v, &code);
        }
        if let Some(vs) = &cell.v {
            if vs.is_empty() { return String::new(); }
            if let Ok(n) = vs.parse::<f64>() { return fmt_num(n, &code); }
            return vs.clone();
        }
        if let Some(t) = &cell.is_text { return t.clone(); }
        String::new()
    }
}

pub fn fmt_num(v: f64, code: &str) -> String {
    let lc = code.to_ascii_lowercase();
    if code.contains('%') {
        let d = decimals(code);
        return format!("{:.*}%", d, v * 100.0);
    }
    if lc.contains("general") || code.is_empty() {
        if v.fract() == 0.0 && v.abs() < 1e15 { return format!("{}", v as i64); }
        let s = format!("{:.10}", v);
        let s = s.trim_end_matches('0').trim_end_matches('.');
        return s.to_string();
    }
    let d = decimals(code);
    format!("{:.*}", d, v)
}
pub fn decimals(code: &str) -> usize {
    if let Some(dot) = code.find('.') {
        let rest = &code[dot + 1..];
        let n = rest.chars().take_while(|c| *c == '0').count();
        n.min(8)
    } else { 0 }
}

pub struct Parser<'a> {
    pub b: &'a [u8],
    pub i: usize,
    pub wb: &'a Wb,
    pub memo: &'a mut HashMap<(u32, u32), f64>,
    pub depth: u32,
}
impl<'a> Parser<'a> {
    pub fn skip(&mut self) {
        while self.i < self.b.len() && (self.b[self.i] == b' ' || self.b[self.i] == b'\n' || self.b[self.i] == b'\r' || self.b[self.i] == b'\t') { self.i += 1; }
    }
    pub fn expr(&mut self) -> f64 {
        let mut v = self.term();
        loop {
            self.skip();
            if self.i >= self.b.len() { break; }
            match self.b[self.i] {
                b'+' => { self.i += 1; v += self.term(); }
                b'-' => { self.i += 1; v -= self.term(); }
                _ => break,
            }
        }
        v
    }
    pub fn term(&mut self) -> f64 {
        let mut v = self.factor();
        loop {
            self.skip();
            if self.i >= self.b.len() { break; }
            match self.b[self.i] {
                b'*' => { self.i += 1; v *= self.factor(); }
                b'/' => { self.i += 1; let d = self.factor(); v = if d != 0.0 { v / d } else { 0.0 }; }
                _ => break,
            }
        }
        v
    }
    pub fn parse_ref_tok(&mut self) -> Option<(u32, u32)> {
        self.skip();
        let st = self.i;
        while self.i < self.b.len() && (self.b[self.i].is_ascii_alphanumeric() || self.b[self.i] == b'$') { self.i += 1; }
        if self.i == st { return None; }
        let w = std::str::from_utf8(&self.b[st..self.i]).ok()?.replace('$', "");
        parse_ref(&w)
    }
    pub fn factor(&mut self) -> f64 {
        self.skip();
        if self.i >= self.b.len() { return 0.0; }
        let ch = self.b[self.i];
        if ch == b'+' { self.i += 1; return self.factor(); }
        if ch == b'-' { self.i += 1; return -self.factor(); }
        if ch == b'(' {
            self.i += 1;
            let v = self.expr();
            self.skip();
            if self.i < self.b.len() && self.b[self.i] == b')' { self.i += 1; }
            return v;
        }
        if ch.is_ascii_digit() || ch == b'.' {
            let st = self.i;
            while self.i < self.b.len() && (self.b[self.i].is_ascii_digit() || self.b[self.i] == b'.') { self.i += 1; }
            return std::str::from_utf8(&self.b[st..self.i]).ok().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
        }
        if ch.is_ascii_alphabetic() || ch == b'$' {
            let st = self.i;
            while self.i < self.b.len() && (self.b[self.i].is_ascii_alphanumeric() || self.b[self.i] == b'$') { self.i += 1; }
            let word = std::str::from_utf8(&self.b[st..self.i]).unwrap_or("").to_string();
            self.skip();
            if self.i < self.b.len() && self.b[self.i] == b'(' {
                self.i += 1;
                let mut sum = 0.0;
                if word.eq_ignore_ascii_case("SUM") {
                    loop {
                        self.skip();
                        if self.i >= self.b.len() { break; }
                        if self.b[self.i] == b')' { self.i += 1; break; }
                        let r1 = self.parse_ref_tok();
                        if let Some((rr, cc)) = r1 {
                            self.skip();
                            if self.i < self.b.len() && self.b[self.i] == b':' {
                                self.i += 1;
                                if let Some((rr2, cc2)) = self.parse_ref_tok() {
                                    for r in rr..=rr2 {
                                        for c in cc..=cc2 {
                                            sum += self.wb.cell_num(r, c, self.memo, self.depth + 1);
                                        }
                                    }
                                }
                            } else {
                                sum += self.wb.cell_num(rr, cc, self.memo, self.depth + 1);
                            }
                        }
                        self.skip();
                        if self.i < self.b.len() && self.b[self.i] == b',' { self.i += 1; }
                        else if self.i < self.b.len() && self.b[self.i] == b')' { self.i += 1; break; }
                        else if self.i >= self.b.len() { break; }
                    }
                    return sum;
                } else {
                    while self.i < self.b.len() && self.b[self.i] != b')' { self.i += 1; }
                    if self.i < self.b.len() { self.i += 1; }
                    return 0.0;
                }
            }
            let clean = word.replace('$', "");
            if let Some((rr, cc)) = parse_ref(&clean) {
                return self.wb.cell_num(rr, cc, self.memo, self.depth + 1);
            }
            return 0.0;
        }
        self.i += 1;
        0.0
    }
}

