# -*- coding: utf-8 -*-
"""把 egui 原型的渲染结果与 WPS 导出的 PDF 比对（打印坐标系已校准）。

坐标系校准（关键）：
  * WPS 打印 PDF 时会整体缩放（打印机不可打印边距导致），本例实测缩放 k≈0.9733；
  * WPS 把单元格边框画在「格内」，所以 PDF 里的线中心 = 真实边界 ∓ 半线宽(0.64px)；
  * 因此先把 PDF 坐标换算回「96dpi 的 1x 像素」坐标，再和原型布局逐格比。

用法：
    python compare_wps.py --xlsx 抖店统计模版.xlsx --layout layout.json [--scale 2] [--out report.json]
"""
import argparse, json, os, statistics, unicodedata
from collections import defaultdict

PT2PX = 96.0 / 72.0
HALF_BORDER = 0.64  # WPS 线宽 1.28px 的一半


def export_pdf(xlsx, pdf):
    import win32com.client as win32
    app = win32.DispatchEx("ket.Application")
    app.Visible = False
    wb = app.Workbooks.Open(xlsx, ReadOnly=True)
    ws = wb.Sheets(1)
    ps = ws.PageSetup
    ps.Zoom = 100
    ps.FitToPagesWide = False
    ps.FitToPagesTall = False
    ps.Orientation = 2
    ps.LeftMargin = 0
    ps.RightMargin = 0
    ps.TopMargin = 0
    ps.BottomMargin = 0
    ws.ExportAsFixedFormat(0, pdf)
    wb.Close(False)
    app.Quit()


def pdf_lines(page):
    """PDF 里的线中心坐标（像素）：矩形按两条边合并，正交线段直接取。"""
    xs, ys = set(), set()
    for d in page.get_drawings():
        for it in d.get("items", []):
            if it[0] == "l":
                p1, p2 = it[1], it[2]
                if abs(p1.x - p2.x) < 0.6:
                    xs.add(round(p1.x * PT2PX, 2))
                if abs(p1.y - p2.y) < 0.6:
                    ys.add(round(p1.y * PT2PX, 2))
            elif it[0] == "re":
                r = it[1]
                xs.add(round(r.x0 * PT2PX, 2))
                xs.add(round(r.x1 * PT2PX, 2))
                ys.add(round(r.y0 * PT2PX, 2))
                ys.add(round(r.y1 * PT2PX, 2))
    return cluster(xs), cluster(ys)


def cluster(vals, span=2.0):
    out = []
    for v in sorted(vals):
        if out and v - out[-1][0] <= span:
            out[-1].append(v)
        else:
            out.append([v])
    return [round(sum(g) / len(g), 2) for g in out]


def stat(vals):
    vals = [v for v in vals if isinstance(v, (int, float))]
    if not vals:
        return {"n": 0}
    return {
        "n": len(vals),
        "min": round(min(vals), 2),
        "median": round(statistics.median(vals), 2),
        "max": round(max(vals), 2),
        "mean_abs": round(sum(abs(v) for v in vals) / len(vals), 2),
    }


def norm(s):
    return unicodedata.normalize("NFKC", s).replace(" ", "").replace("\u00a0", "")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--xlsx", required=True)
    ap.add_argument("--layout", required=True)
    ap.add_argument("--scale", type=int, default=1)
    ap.add_argument("--out", default=None)
    ap.add_argument("--pdf", default=None)
    args = ap.parse_args()

    pdf = args.pdf or os.path.join(os.path.dirname(os.path.abspath(args.layout)), "wps_ref.pdf")
    export_pdf(args.xlsx, pdf)

    import pymupdf
    doc = pymupdf.open(pdf)
    page = doc[0]

    lay = json.load(open(args.layout, encoding="utf-8"))
    s = args.scale
    margin = 16 * s
    our_xs = [(v - margin) / s for v in lay["xs"]]
    our_ys = [(v - margin) / s for v in lay["ys"]]
    pdf_xs, pdf_ys = pdf_lines(page)

    # 打印缩放 k：用相邻行间距的比值中位数（行高是精确值，最可靠）
    ratios = []
    for i in range(len(pdf_ys) - 1):
        dy_pdf = pdf_ys[i + 1] - pdf_ys[i]
        for j in range(len(our_ys) - 1):
            dy_our = our_ys[j + 1] - our_ys[j]
            if abs(dy_our - dy_pdf / 0.9733) < 1.2 and dy_our > 0:
                ratios.append(dy_pdf / dy_our)
                break
    k = statistics.median(ratios) if ratios else 1.0

    # 真实边界 = 线中心 ∓ 半线宽（边框画在格内）
    def to_our_x(x):
        return (x - (pdf_xs[0] - HALF_BORDER)) / k

    def to_our_y(y):
        return (y - (pdf_ys[0] - HALF_BORDER)) / k

    cells = defaultdict(list)
    d = page.get_text("rawdict")
    for b in d["blocks"]:
        if b.get("type") != 0:
            continue
        for l in b.get("lines", []):
            for sp in l.get("spans", []):
                for ch in sp.get("chars", []):
                    if not ch.get("c", "").strip():
                        continue
                    bb = ch["bbox"]
                    cx = to_our_x((bb[0] + bb[2]) / 2 * PT2PX)
                    cy = to_our_y((bb[1] + bb[3]) / 2 * PT2PX)
                    col = row = None
                    for i in range(len(our_xs) - 1):
                        if our_xs[i] <= cx < our_xs[i + 1]:
                            col = i + 1
                            break
                    for i in range(len(our_ys) - 1):
                        if our_ys[i] <= cy < our_ys[i + 1]:
                            row = i + 1
                            break
                    if col is None or row is None:
                        continue
                    letters = ""
                    n = col
                    while n > 0:
                        letters = chr(ord("A") + (n - 1) % 26) + letters
                        n = (n - 1) // 26
                    cells[f"{letters}{row}"].append({
                        "c": ch["c"],
                        "x0": to_our_x(bb[0] * PT2PX),
                        "y0": to_our_y(bb[1] * PT2PX),
                        "x1": to_our_x(bb[2] * PT2PX),
                        "y1": to_our_y(bb[3] * PT2PX),
                    })

    ours_by_cell = {t["cell"]: t for t in lay["texts"]}
    matched, mismatch, missing = [], [], []
    for key, chars in sorted(cells.items()):
        chars.sort(key=lambda ch: (round(ch["y0"], 1), ch["x0"]))
        text = "".join(ch["c"] for ch in chars)
        t = ours_by_cell.get(key)
        if t is None:
            missing.append({"cell": key, "pdf_text": text})
            continue
        if norm(text) != norm(t["text"]):
            mismatch.append({"cell": key, "pdf_text": text, "our_text": t["text"]})
            continue
        x0 = min(ch["x0"] for ch in chars)
        y1 = max(ch["y1"] for ch in chars)
        # 单元格内相对位置（去掉打印坐标系的累计漂移）
        import re as _re
        col_letters = _re.match(r"([A-Z]+)(\d+)", key)
        col_idx = 0
        for ch in col_letters.group(1):
            col_idx = col_idx * 26 + (ord(ch) - 64)
        row_idx = int(col_letters.group(2))
        cell_left = our_xs[col_idx - 1]
        cell_bottom = our_ys[row_idx]
        matched.append({
            "cell": key,
            "text": text,
            "dx_abs": round((t["x"] - margin) / s - x0, 2),
            "d_baseline_abs": round((t["baseline"] - margin) / s - y1, 2),
            "dx_in_cell": round(((t["x"] - margin) / s - cell_left) - (x0 - cell_left), 2),
            "d_base_in_cell": round(((t["baseline"] - margin) / s - cell_bottom) - (y1 - cell_bottom), 2),
            "w_pdf": round(max(ch["x1"] for ch in chars) - x0, 2),
            "w_ours": round(t["w"] / s, 2),
        })

    report = {
        "xlsx": args.xlsx,
        "pdf": pdf,
        "print_scale_k": round(k, 5),
        "page_size_pt": [round(page.rect.width, 2), round(page.rect.height, 2)],
        "our_size_px": [lay["width"], lay["height"]],
        "mdw": lay["mdw"],
        "mdw_raw": lay["mdw_raw"],
        "font_family": lay["font_family"],
        "text": {
            "pdf_cells": len(cells),
            "matched": len(matched),
            "text_mismatch": len(mismatch),
            "not_in_ours": len(missing),
            "dx_abs": stat([r["dx_abs"] for r in matched]),
            "d_baseline_abs": stat([r["d_baseline_abs"] for r in matched]),
            "dx_in_cell": stat([r["dx_in_cell"] for r in matched]),
            "d_base_in_cell": stat([r["d_base_in_cell"] for r in matched]),
            "width_delta": stat([r["w_ours"] - r["w_pdf"] for r in matched]),
            "rows": matched,
            "mismatch": mismatch[:30],
            "missing": missing[:30],
        },
    }
    text = json.dumps(report, ensure_ascii=False, indent=2)
    if args.out:
        open(args.out, "w", encoding="utf-8").write(text)
    summary = {k: v for k, v in report.items() if k != "text"}
    summary["text"] = {k: v for k, v in report["text"].items() if k not in ("rows", "mismatch", "missing")}
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    print("sample rows:", json.dumps(matched[:12], ensure_ascii=False))
    print("mismatch sample:", json.dumps(mismatch[:8], ensure_ascii=False))


if __name__ == "__main__":
    main()
