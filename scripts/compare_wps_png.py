# -*- coding: utf-8 -*-
"""把原型渲染结果与 WPS 自己导出的工作表 PNG 逐格比对（屏幕渲染口径）。

用法：
    python compare_wps_png.py --ours egui.png --wps wps_export.png --layout layout.json --scale 2
"""
import argparse, json, statistics
from PIL import Image


def gray_small(img, step=4):
    g = img.convert("L")
    w, h = g.size
    return g.resize((w // step, h // step), Image.BILINEAR), step


def best_offset(a, b, rng=12, step=4):
    """找把 b 对齐到 a 的整数偏移 (dx, dy)，按平均绝对差最小。"""
    ga, _ = gray_small(a, step)
    gb, _ = gray_small(b, step)
    best = None
    for dy in range(-rng, rng + 1):
        for dx in range(-rng, rng + 1):
            tot, n = 0.0, 0
            for y in range(0, gb.size[1], 2):
                ay = y + dy
                if ay < 0 or ay >= ga.size[1]:
                    continue
                for x in range(0, gb.size[0], 2):
                    ax = x + dx
                    if ax < 0 or ax >= ga.size[0]:
                        continue
                    tot += abs(ga.getpixel((ax, ay)) - gb.getpixel((x, y)))
                    n += 1
            if n == 0:
                continue
            score = tot / n
            if best is None or score < best[0]:
                best = (score, dx * step, dy * step)
    return best


def ink_bbox(img, box, thresh=170):
    crop = img.crop(box).convert("L")
    px = crop.load()
    w, h = crop.size
    minx = miny = maxx = maxy = None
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


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ours", required=True)
    ap.add_argument("--wps", required=True)
    ap.add_argument("--layout", required=True)
    ap.add_argument("--scale", type=int, default=1)
    ap.add_argument("--out", default=None)
    args = ap.parse_args()

    lay = json.load(open(args.layout, encoding="utf-8"))
    s = args.scale
    ours = Image.open(args.ours).convert("RGB")
    wps = Image.open(args.wps).convert("RGB")
    print("ours", ours.size, "wps", wps.size)
    score, dx, dy = best_offset(ours, wps)
    print(f"best offset dx={dx} dy={dy} score={score:.2f}")

    xs, ys = lay["xs"], lay["ys"]
    ins = 3 * s
    rows = []
    for t in lay["texts"]:
        key = t["cell"]
        r = int("".join(ch for ch in key if ch.isdigit()))
        col = 0
        for ch in key:
            if ch.isalpha():
                col = col * 26 + (ord(ch.upper()) - 64)
        box_ours = (xs[col - 1] + ins, ys[r - 1] + ins, xs[col] - ins, ys[r] - ins)
        box_wps = (box_ours[0] - dx, box_ours[1] - dy, box_ours[2] - dx, box_ours[3] - dy)
        bo = ink_bbox(ours, box_ours)
        bw = ink_bbox(wps, box_wps)
        if bo is None or bw is None:
            rows.append({"cell": key, "text": t["text"], "skip": "no ink in one image"})
            continue
        rows.append({
            "cell": key,
            "text": t["text"],
            "dx": bo[0] - bw[0],
            "dy": bo[1] - bw[1],
            "dw": (bo[2] - bo[0]) - (bw[2] - bw[0]),
            "dh": (bo[3] - bo[1]) - (bw[3] - bw[1]),
        })

    report = {
        "ours": args.ours,
        "wps_png": args.wps,
        "offset": [dx, dy],
        "match_score": round(score, 3),
        "cells": len(rows),
        "dx": stat([r.get("dx") for r in rows]),
        "dy": stat([r.get("dy") for r in rows]),
        "dw": stat([r.get("dw") for r in rows]),
        "dh": stat([r.get("dh") for r in rows]),
        "detail": rows,
    }
    text = json.dumps(report, ensure_ascii=False, indent=2)
    if args.out:
        open(args.out, "w", encoding="utf-8").write(text)
    print(json.dumps({k: v for k, v in report.items() if k != "detail"}, ensure_ascii=False, indent=2))
    worst = sorted([r for r in rows if "dx" in r], key=lambda r: -abs(r["dx"]))[:8]
    print("worst:", json.dumps(worst, ensure_ascii=False))


if __name__ == "__main__":
    main()
