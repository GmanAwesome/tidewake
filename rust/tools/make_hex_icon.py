#!/usr/bin/env python3
"""Procedurally render Tidewake's Lumen Shard hexagonal-prism app icon.

Each ICO size is rasterised on its own (supersampled, then boxed down) so the
16 px and 24 px frames stay readable instead of being a blurry shrink of 256.
Every size gets a solid dark-violet outline so the pale crystal still reads on
a light Windows taskbar. At 16, 24 and 32 px that outline is a crisp, fully
opaque 1 px rim.

Outputs (relative to the rust/ workspace):
  crates/tidewake/windows/tidewake.ico   multi-size Windows resource
  crates/tidewake/windows/tidewake.png   256 px runtime window icon
"""

from __future__ import annotations

import math
import struct
from io import BytesIO
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
OUT_DIR = ROOT / "crates" / "tidewake" / "windows"
ICO_PATH = OUT_DIR / "tidewake.ico"
PNG_PATH = OUT_DIR / "tidewake.png"

SIZES = (16, 24, 32, 48, 64, 128, 256)

# Lumen Shard colours from tidewake-core/src/materials.rs, style only.
TOP = (0.800, 0.680, 1.000)
SIDE = (0.720, 0.600, 0.980)
EMIT = 0.900
VEIN = (0.94, 0.86, 1.00)
FLECK = (1.00, 0.96, 1.00)
EDGE_HI = (0.96, 0.92, 1.00)
# Dark violet, opaque, so the shard does not wash out on a light taskbar.
OUTLINE = (0.20, 0.10, 0.34)

# Corner-on view: top, left and right faces stay distinct.
YAW = 1.05
PITCH = -0.58


def hex_corners(radius: float) -> list[tuple[float, float]]:
    """Pointy-top corners matching tidewake_core::hex::corners."""
    dirs = ((1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1))
    sq3 = math.sqrt(3.0)
    angles = []
    for q, r in dirs:
        x = sq3 * (q + r * 0.5)
        z = 1.5 * r
        angles.append(math.atan2(z, x))
    corners = []
    for a in angles:
        a = a + math.radians(30.0)
        corners.append((radius * math.cos(a), radius * math.sin(a)))
    return corners


def project(p: tuple[float, float, float], scale: float, cx: float, cy: float) -> tuple[float, float, float]:
    x, y, z = p
    x1 = x * math.cos(YAW) + z * math.sin(YAW)
    z1 = -x * math.sin(YAW) + z * math.cos(YAW)
    y2 = y * math.cos(PITCH) - z1 * math.sin(PITCH)
    z2 = y * math.sin(PITCH) + z1 * math.cos(PITCH)
    return (cx + x1 * scale, cy - y2 * scale, z2)


def edge(a: tuple[float, float, float], b: tuple[float, float, float], c: tuple[float, float, float]) -> float:
    return (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])


def hash3(x: float, y: float, z: float) -> float:
    n = math.sin(x * 127.1 + y * 311.7 + z * 74.7) * 43758.5453
    return abs(n - math.floor(n))


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return lo if v < lo else hi if v > hi else v


def mix(a: tuple[float, float, float], b: tuple[float, float, float], t: float) -> tuple[float, float, float]:
    return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t)


def mul(c: tuple[float, float, float], k: float) -> tuple[float, float, float]:
    return (clamp(c[0] * k), clamp(c[1] * k), clamp(c[2] * k))


def add(c: tuple[float, float, float], d: tuple[float, float, float]) -> tuple[float, float, float]:
    return (clamp(c[0] + d[0]), clamp(c[1] + d[1]), clamp(c[2] + d[2]))


def lift_floor(c: tuple[float, float, float], floor: float = 0.32) -> tuple[float, float, float]:
    m = max(c)
    if m >= floor:
        return c
    if m < 1e-5:
        return (floor, floor, floor)
    s = floor / m
    return (clamp(c[0] * s), clamp(c[1] * s), clamp(c[2] * s))


def crystal_surface(wx: float, wy: float, wz: float, size: int) -> tuple[float, tuple[float, float, float], float, bool]:
    n3 = hash3(wx * 9.0 - 1.7, wy * 13.0, wz * 21.0)
    detail = 1.0 if size >= 48 else 0.55 if size >= 32 else 0.28
    facet = math.floor((wx * 3.4 + wz * 2.2 + wy * 1.6) * 2.0) % 3
    crack = abs(math.sin(wx * 12.0 + wz * 9.0) * math.cos(wy * 8.0 + wx * 3.0))
    cx, cy, cz = math.floor(wx * 6.0), math.floor(wy * 6.0), math.floor(wz * 6.0)
    hx = hash3(cx + 2.2, cy, cz)
    fx = wx * 6.0 - cx - 0.5
    fy = wy * 6.0 - cy - 0.5
    fz = wz * 6.0 - cz - 0.5
    fleck = hx > 0.80 and (fx * fx + fy * fy + fz * fz) < 0.03
    tint = (0.0, 0.0, 0.0)
    glow = 0.0
    if facet == 0:
        tint = (0.08, 0.05, 0.12)
        glow = 0.18 + 0.16 * detail
    elif facet == 2:
        tint = (0.10, 0.08, 0.14)
        glow = 0.28 + 0.20 * detail
    if crack > 0.93 and detail > 0.35:
        tint = (tint[0] + 0.12, tint[1] + 0.10, tint[2] + 0.14)
        glow += 0.16
    grain = 0.94 + 0.08 * n3
    return grain, tint, glow, fleck


def fill_tri(color, depth, w, h, pa, pb, pc, wa, wb, wc, shade_fn) -> None:
    minx = max(0, int(math.floor(min(pa[0], pb[0], pc[0]))))
    maxx = min(w - 1, int(math.ceil(max(pa[0], pb[0], pc[0]))))
    miny = max(0, int(math.floor(min(pa[1], pb[1], pc[1]))))
    maxy = min(h - 1, int(math.ceil(max(pa[1], pb[1], pc[1]))))
    area = edge(pa, pb, pc)
    if abs(area) < 1e-6:
        return
    for y in range(miny, maxy + 1):
        for x in range(minx, maxx + 1):
            p = (x + 0.5, y + 0.5, 0.0)
            w0 = edge(pb, pc, p) / area
            w1 = edge(pc, pa, p) / area
            w2 = edge(pa, pb, p) / area
            if w0 >= -0.002 and w1 >= -0.002 and w2 >= -0.002:
                z = pa[2] * w0 + pb[2] * w1 + pc[2] * w2
                i = y * w + x
                if z < depth[i]:
                    depth[i] = z
                    wx = wa[0] * w0 + wb[0] * w1 + wc[0] * w2
                    wy = wa[1] * w0 + wb[1] * w1 + wc[1] * w2
                    wz = wa[2] * w0 + wb[2] * w1 + wc[2] * w2
                    rgb = shade_fn(wx, wy, wz, min(w0, w1, w2))
                    o = i * 4
                    color[o] = rgb[0]
                    color[o + 1] = rgb[1]
                    color[o + 2] = rgb[2]
                    color[o + 3] = 1.0


def draw_line(color, w, h, a, b, rgb, thickness, alpha=1.0) -> None:
    x0, y0 = a
    x1, y1 = b
    dx = x1 - x0
    dy = y1 - y0
    length = math.hypot(dx, dy) or 1e-6
    rad = thickness * 0.5
    r2 = rad * rad
    minx = max(0, int(math.floor(min(x0, x1) - rad - 1)))
    maxx = min(w - 1, int(math.ceil(max(x0, x1) + rad + 1)))
    miny = max(0, int(math.floor(min(y0, y1) - rad - 1)))
    maxy = min(h - 1, int(math.ceil(max(y0, y1) + rad + 1)))
    inv = 1.0 / length
    ux, uy = dx * inv, dy * inv
    for y in range(miny, maxy + 1):
        for x in range(minx, maxx + 1):
            px = x + 0.5 - x0
            py = y + 0.5 - y0
            t = max(0.0, min(length, px * ux + py * uy))
            qx = px - ux * t
            qy = py - uy * t
            d2 = qx * qx + qy * qy
            if d2 <= r2:
                edge_d = rad - math.sqrt(d2)
                cover = 1.0 if edge_d >= 0.85 else max(0.0, edge_d / 0.85)
                src_a = alpha * cover
                if src_a <= 0.0:
                    continue
                o = (y * w + x) * 4
                da = color[o + 3]
                out_a = src_a + da * (1.0 - src_a)
                if out_a <= 0.0:
                    continue
                for c in range(3):
                    color[o + c] = (rgb[c] * src_a + color[o + c] * da * (1.0 - src_a)) / out_a
                color[o + 3] = out_a


def ssaa_factor(size: int) -> int:
    if size <= 24:
        return 8
    if size <= 48:
        return 6
    if size <= 128:
        return 4
    return 3


def render_size(size: int) -> Image.Image:
    ss = ssaa_factor(size)
    hi = size * ss
    if size <= 16:
        radius, y0, y1, pad = 0.58, -0.46, 0.40, 0.08
        seam_px = 0.55
    elif size <= 24:
        radius, y0, y1, pad = 0.56, -0.44, 0.40, 0.08
        seam_px = 0.55
    elif size <= 32:
        radius, y0, y1, pad = 0.54, -0.42, 0.42, 0.09
        seam_px = 0.55
    else:
        radius, y0, y1, pad = 0.52, -0.40, 0.42, 0.10
        seam_px = 0.62

    corners = hex_corners(radius)
    top = [(x, y1, z) for x, z in corners]
    bot = [(x, y0, z) for x, z in corners]
    crown = (0.0, y1, 0.0)

    probes = top + bot
    raw = [project(p, 1.0, 0.0, 0.0) for p in probes]
    minx = min(p[0] for p in raw)
    maxx = max(p[0] for p in raw)
    miny = min(p[1] for p in raw)
    maxy = max(p[1] for p in raw)
    span = max(maxx - minx, maxy - miny)
    usable = hi * (1.0 - 2.0 * pad)
    scale = usable / span
    cx = hi * 0.5 - (minx + maxx) * 0.5 * scale
    cy = hi * 0.5 - (miny + maxy) * 0.5 * scale

    def proj(p: tuple[float, float, float]) -> tuple[float, float, float]:
        return project(p, scale, cx, cy)

    color = [0.0] * (hi * hi * 4)
    depth = [1.0e9] * (hi * hi)
    ptop = [proj(p) for p in top]
    pbot = [proj(p) for p in bot]
    pcrown = proj(crown)

    visible = []
    for i in range(6):
        pa, pb, pc2, pd = pbot[i], pbot[(i + 1) % 6], ptop[(i + 1) % 6], ptop[i]
        area = edge(pa, pd, pc2) + edge(pa, pc2, pb)
        if area >= 0.0:
            continue
        mid = proj(
            (
                (bot[i][0] + bot[(i + 1) % 6][0]) * 0.5,
                (y0 + y1) * 0.5,
                (bot[i][2] + bot[(i + 1) % 6][2]) * 0.5,
            )
        )
        visible.append((mid[0], i, pa, pb, pc2, pd, abs(area)))
    ranked = sorted(visible, key=lambda item: item[6], reverse=True)
    main = ranked[:2]
    main.sort(key=lambda item: item[0])
    right_i = main[-1][1] if main else -1

    def make_shader(albedo: tuple[float, float, float], k: float):
        def shade_fn(wx, wy, wz, rim):
            grain, tint, glow, fleck = crystal_surface(wx, wy, wz, size)
            rgb = mul(albedo, grain)
            rgb = add(rgb, tint)
            if fleck and size >= 24:
                rgb = mix(rgb, FLECK, 0.45)
            rgb = mul(rgb, k)
            if glow:
                rgb = add(rgb, mul(VEIN, glow * (0.55 + 0.45 * EMIT)))
            if rim < 0.07:
                rgb = mix(rgb, EDGE_HI, 0.28)
            return lift_floor(rgb, 0.32)

        return shade_fn

    top_shader = make_shader(TOP, 1.06)
    for i in range(6):
        fill_tri(color, depth, hi, hi, pcrown, ptop[i], ptop[(i + 1) % 6], crown, top[i], top[(i + 1) % 6], top_shader)

    side_base = mix(SIDE, TOP, 0.28)
    for _sx, i, pa, pb, pc2, pd, _area in visible:
        k = 0.68 if i == right_i else 0.92
        shader = make_shader(side_base, k)
        fill_tri(color, depth, hi, hi, pa, pd, pc2, bot[i], top[i], top[(i + 1) % 6], shader)
        fill_tri(color, depth, hi, hi, pa, pc2, pb, bot[i], top[(i + 1) % 6], bot[(i + 1) % 6], shader)

    seam_w = seam_px * ss
    for i in range(6):
        draw_line(
            color,
            hi,
            hi,
            (ptop[i][0], ptop[i][1]),
            (ptop[(i + 1) % 6][0], ptop[(i + 1) % 6][1]),
            EDGE_HI,
            seam_w * 0.50,
            0.50,
        )
    for _sx, i, pa, pb, pc2, pd, _area in visible:
        draw_line(color, hi, hi, (pd[0], pd[1]), (pc2[0], pc2[1]), OUTLINE, seam_w, 0.70)
        draw_line(color, hi, hi, (pa[0], pa[1]), (pd[0], pd[1]), OUTLINE, seam_w, 0.65)
        draw_line(color, hi, hi, (pb[0], pb[1]), (pc2[0], pc2[1]), OUTLINE, seam_w, 0.65)

    lo = downsample(color, hi, size)
    stamp_outline(lo, size)
    img = Image.new("RGBA", (size, size))
    px = img.load()
    for y in range(size):
        for x in range(size):
            o = (y * size + x) * 4
            px[x, y] = (
                int(clamp(round(lo[o] * 255), 0, 255)),
                int(clamp(round(lo[o + 1] * 255), 0, 255)),
                int(clamp(round(lo[o + 2] * 255), 0, 255)),
                int(clamp(round(lo[o + 3] * 255), 0, 255)),
            )
    return img


def downsample(src: list[float], hi: int, size: int) -> list[float]:
    ss = hi // size
    dst = [0.0] * (size * size * 4)
    n = float(ss * ss)
    for y in range(size):
        for x in range(size):
            acc = [0.0, 0.0, 0.0, 0.0]
            for dy in range(ss):
                for dx in range(ss):
                    o = ((y * ss + dy) * hi + (x * ss + dx)) * 4
                    a = src[o + 3]
                    acc[0] += src[o] * a
                    acc[1] += src[o + 1] * a
                    acc[2] += src[o + 2] * a
                    acc[3] += a
            d = (y * size + x) * 4
            if acc[3] > 1e-6:
                dst[d] = acc[0] / acc[3]
                dst[d + 1] = acc[1] / acc[3]
                dst[d + 2] = acc[2] / acc[3]
            dst[d + 3] = acc[3] / n
    return dst


def stamp_outline(px: list[float], size: int) -> None:
    """Snap a solid dark-violet silhouette. Small sizes get a crisp 1 px rim."""
    src = px[:]
    thresh = 0.38 if size <= 32 else 0.28
    mask = [src[(y * size + x) * 4 + 3] >= thresh for y in range(size) for x in range(size)]

    def occupied(x: int, y: int) -> bool:
        return 0 <= x < size and 0 <= y < size and mask[y * size + x]

    outline_w = 1 if size <= 64 else 2
    for y in range(size):
        for x in range(size):
            i = (y * size + x) * 4
            if not occupied(x, y):
                px[i] = px[i + 1] = px[i + 2] = px[i + 3] = 0.0
                continue
            rim = False
            for dy in range(-outline_w, outline_w + 1):
                for dx in range(-outline_w, outline_w + 1):
                    if dx == 0 and dy == 0:
                        continue
                    if max(abs(dx), abs(dy)) > outline_w:
                        continue
                    if not occupied(x + dx, y + dy):
                        rim = True
            if rim:
                px[i] = OUTLINE[0]
                px[i + 1] = OUTLINE[1]
                px[i + 2] = OUTLINE[2]
                px[i + 3] = 1.0
            else:
                px[i + 3] = 1.0


def write_png(path: Path, img: Image.Image) -> None:
    img.save(path, format="PNG", optimize=True)


def png_bytes(img: Image.Image) -> bytes:
    buf = BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def bmp_icon_dib(img: Image.Image) -> bytes:
    """32-bit BGRA DIB plus AND mask, as stored inside an .ico."""
    w, h = img.size
    pixels = img.load()
    xor = bytearray()
    for y in range(h - 1, -1, -1):
        for x in range(w):
            r, g, b, a = pixels[x, y]
            xor += bytes((b, g, r, a))
    row_bytes = ((w + 31) // 32) * 4
    mask = bytearray()
    for y in range(h - 1, -1, -1):
        row = bytearray(row_bytes)
        for x in range(w):
            if pixels[x, y][3] < 128:
                row[x // 8] |= 0x80 >> (x % 8)
        mask += row
    header = struct.pack(
        "<IIIHHIIIIII",
        40,
        w,
        h * 2,
        1,
        32,
        0,
        len(xor),
        0,
        0,
        0,
        0,
    )
    return header + xor + mask


def write_ico(path: Path, images: dict[int, Image.Image]) -> None:
    entries = []
    blobs = []
    offset = 6 + 16 * len(SIZES)
    for size in SIZES:
        img = images[size]
        blob = png_bytes(img) if size >= 256 else bmp_icon_dib(img)
        entries.append((size, blob, offset))
        blobs.append(blob)
        offset += len(blob)
    out = bytearray()
    out += struct.pack("<HHH", 0, 1, len(SIZES))
    for size, blob, off in entries:
        wb = 0 if size >= 256 else size
        out += struct.pack("<BBBBHHII", wb, wb, 0, 0, 1, 32, len(blob), off)
    for blob in blobs:
        out += blob
    path.write_bytes(out)


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    images = {size: render_size(size) for size in SIZES}
    write_png(PNG_PATH, images[256])
    write_ico(ICO_PATH, images)
    print(f"wrote {ICO_PATH} ({ICO_PATH.stat().st_size} bytes)")
    print(f"wrote {PNG_PATH} ({PNG_PATH.stat().st_size} bytes)")
    for size in SIZES:
        print(f"  {size}x{size}")


if __name__ == "__main__":
    main()
