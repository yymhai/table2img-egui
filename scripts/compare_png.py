#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""逐格比对两张渲染图（默认：egui 原型 vs 已对齐 WPS 的 GDI 版）的文字墨迹位置。

用法：
    python compare_png.py --ours ours.png --theirs gdi.png --layout layout.json [--scale 2]
"""
import argparse, json, statistics
from PIL import Image


def ink_bbox(img, box, thresh=170):
    """在给定区域里找深色像素（文字墨迹）的外接框。"""
    crop = img.crop(box).convert("L")
    px = crop.load()
    w, h = crop.size
    minx, miny, maxx, maxy = None, None, None, None
    for y in range(h):
        for x in range(w):
            if px[x, y] < thresh:
                if minx is None or x < minx:
                    minx = x
                if maxx is None or x > maxx:
                    maxx = x
                if miny is None or y < miny:
                    miny = y
                if maxy is None or y > maxy:
                    maxy = y
    if minx is None:
        return None
    return (minx, miny, maxx, maxy)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ours", required=True)
    ap.add_argument("--theirs", required=True)
    ap.add_argument("--layout", required=True)
    ap.add_argument("--scale", type=int, default=1)
    ap.add_argument("--out", default=None)
    ap.add_argument("--inset", type=int, default=3, help="单元格内缩（1x 像素），避开边框线")
    args = ap.parse_args()

    lay = json.load(open(args.layout, encoding="utf-8"))
    s = args.scale
    ins = args.inset * s
    ours = Image.open(args.ours).convert("RGB")
    theirs = Image.open(args.theirs).convert("RGB")
    print("size ours", ours.size, "theirs", theirs.size)

    xs = lay["xs"]
    ys = lay["ys"]
    cells = []
    for t in lay["texts"]:
        key = t["cell"]
        r = int("".join(ch for ch in key if ch.isdigit()))
        col = 0
        for ch in key:
            if ch.isalpha():
                col = col * 26 + (ord(ch.upper()) - 64)
        box = (xs[col - 1] + ins, ys[r - 1] + ins, xs[col] - ins, ys[r] - ins)
        if box[2] <= box[0] or box[3] <= box[1]:
            continue
        bo = ink_bbox(ours, box)
        bt = ink_bbox(theirs, box)
        if bo is None or bt is None:
            cells.append({"cell": key, "text": t["text"], "skip": "no ink in one image"})
            continue
        cells.append({
            "cell": key,
            "text": t["text"],
            "dx": bo[0] - bt[0],
            "dy": bo[1] - bt[1],
            "dw": (bo[2] - bo[0]) - (bt[2] - bt[0]),
            "dh": (bo[3] - bo[1]) - (bt[3] - bt[1]),
        })

    def stat(vals):
        vals = [v for v in vals if isinstance(v, (int, float))]
        if not vals:
            return {"n": 0}
        return {
            "n": len(vals),
            "min": min(vals),
            "median": statistics.median(vals),
            "max": max(vals),
            "mean_abs": round(sum(abs(v) for v in vals) / len(vals), 2),
        }

    report = {
        "ours": args.ours,
        "theirs": args.theirs,
        "scale": s,
        "cells_total": len(cells),
        "dx": stat([c.get("dx") for c in cells]),
        "dy": stat([c.get("dy") for c in cells]),
        "dw": stat([c.get("dw") for c in cells]),
        "dh": stat([c.get("dh") for c in cells]),
        "cells": cells,
    }
    text = json.dumps(report, ensure_ascii=False, indent=2)
    if args.out:
        open(args.out, "w", encoding="utf-8").write(text)
    summary = {k: v for k, v in report.items() if k != "cells"}
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    worst = sorted([c for c in cells if "dx" in c], key=lambda c: -abs(c["dx"]))[:10]
    print("worst dx:", json.dumps(worst, ensure_ascii=False, indent=2))
    print("sample:", json.dumps([c for c in cells if "dx" in c][:12], ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
