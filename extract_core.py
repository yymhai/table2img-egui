import re, os
src = r"D:\抖店订单统计-接口版\表格转图片工具\rust\src\main.rs"
dst_dir = r"D:\抖店订单统计-接口版\表格转图片工具\egui-prototype\src"
lines = open(src, encoding="utf-8").read().splitlines()
def idx(pat):
    for i, l in enumerate(lines):
        if l.startswith(pat):
            return i
    raise SystemExit("not found: " + pat)
i_core = idx("// ======================= XLSX 读取")
i_render = idx("// ======================= 渲染 =======================")
core = lines[i_core:i_render]

out = []
struct_indent = None
for l in core:
    m = re.match(r"^(\s*)(pub )?struct (\w+)", l)
    if m:
        indent = m.group(1)
        l = indent + "pub " + l[len(indent):]
        struct_indent = len(indent)
        out.append(l)
        continue
    m = re.match(r"^(\s*)fn (\w+)", l)
    if m:
        indent = m.group(1)
        l = indent + "pub " + l[len(indent):]
        out.append(l)
        continue
    if struct_indent is not None:
        cur_indent = len(l) - len(l.lstrip())
        if l.strip() == "}" and cur_indent == struct_indent:
            struct_indent = None
            out.append(l)
            continue
        if cur_indent > struct_indent and not l.strip().startswith("//"):
            m2 = re.match(r"^(\s*)([a-z_][a-z_0-9]*)(\s*:.*)$", l)
            if m2 and not l.lstrip().startswith("pub "):
                l = m2.group(1) + "pub " + m2.group(2) + m2.group(3)
    out.append(l)

# 单行 struct：字段也加 pub
def fix_single(m):
    indent, name, body = m.group(1), m.group(2), m.group(3)
    parts = [x.strip() for x in body.split(",") if x.strip()]
    fixed = []
    for x in parts:
        mm = re.match(r"^([a-z_][a-z_0-9]*)(\s*:.*)$", x)
        fixed.append(("pub " + mm.group(1) + mm.group(2)) if (mm and not x.startswith("pub ")) else x)
    return indent + "pub struct " + name + " { " + ", ".join(fixed) + " }"

out = [fix_single(m) if (m := re.match(r"^(\s*)pub struct (\w+) \{ ([^{}]*) \}$", l)) else l for l in out]

header = """//! 纯 Rust 数据层：从 xlsx 读取 zip/XML、样式、主题、工作表与公式求值。
//! 由 table2img 的 main.rs 抽出，去掉了全部 Win32/GDI 绑定，可跨平台复用。

use std::collections::HashMap;
use std::fs;
use std::io::Read;

"""
open(os.path.join(dst_dir, "xlsx.rs"), "w", encoding="utf-8").write(header + "\n".join(out) + "\n")
print("core lines", len(core))
