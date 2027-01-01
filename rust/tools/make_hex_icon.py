#!/usr/bin/env python3
"""Procedurally render Tidewake's 3D hexagonal-prism app icon.

Each ICO size is rasterised on its own (supersampled, then boxed down) so the
16 px and 24 px frames stay readable instead of being a blurry shrink of 256.

Outputs (relative to the rust/ workspace):
  crates/tidewake/windows/tidewake.ico   multi-size Windows resource
  crates/tidewake/windows/tidewake.png   256 px runtime window icon
"""

from __future__ import annotations

import math
import struct
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
OUT_DIR = ROOT / "crates" / "tidewake" / "windows"
ICO_PATH = OUT_DIR / "tidewake.ico"
PNG_PATH = OUT_DIR / "tidewake.png"

SIZES = (16, 24, 32, 48, 64, 128, 256)

# Tidewake turf / loam, pushed a little so the three faces separate at a glance.
TOP = (0.52, 0.80, 0.38)
TOP_LIT = (0.70, 0.92, 0.52)
SIDE_LOAM = (0.62, 0.46, 0.32)
SIDE_DARK = (0.40, 0.28, 0.20)
OUTLINE = (0.16, 0.11, 0.08)
EDGE_HI = (0.86, 0.94, 0.70)

# Same isometric tilt as the inventory hex icons, nudged so two side faces read.
YAW = 0.52
PITCH = -0.62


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


def norm(v: tuple[float, float, float]) -> tuple[float, float, float]:
    l = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) or 1e-6
    return (v[0] / l, v[1] / l, v[2] / l)


def side_normal(a: tuple[float, float, float], b: tuple[float, float, float]) -> tuple[float, float, float]:
    ex = b[0] - a[0]
    ez = b[2] - a[2]
    length = math.hypot(ex, ez) or 1e-6
    n = (ez / length, 0.0, -ex / length)
    if n[0] * a[0] + n[2] * a[2] < 0.0:
        n = (-n[0], 0.0, -n[2])
    return n


def shade(albedo: tuple[float, float, float], n: tuple[float, float, float], top: bool) -> tuple[float, float, float]:
    key = norm((0.42, 0.84, 0.28))
    fill = norm((-0.55, 0.25, 0.40))
    ndk = max(0.0, n[0] * key[0] + n[1] * key[1] + n[2] * key[2])
    ndf = max(0.0, n[0] * fill[0] + n[1] * fill[1] + n[2] * fill[2])
    k = 0.38 + 0.56 * ndk + 0.16 * ndf
    if top:
        k = min(1.18, k + 0.10)
    return (
        min(1.0, albedo[0] * k),
        min(1.0, albedo[1] * k),
        min(1.0, albedo[2] * k),
    )


def edge(a: tuple[float, float, float], b: tuple[float, float, float], c: tuple[float, float, float]) -> float:
    return (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])


def fill_tri(
    color: list[float],
    depth: list[float],
    w: int,
    h: int,
    a: tuple[float, float, float],
    b: tuple[float, float, float],
    c: tuple[float, float, float],
    rgb: tuple[float, float, float],
) -> None:
    minx = max(0, int(math.floor(min(a[0], b[0], c[0]))))
    maxx = min(w - 1, int(math.ceil(max(a[0], b[0], c[0]))))
    miny = max(0, int(math.floor(min(a[1], b[1], c[1]))))
    maxy = min(h - 1, int(math.ceil(max(a[1], b[1], c[1]))))
    area = edge(a, b, c)
    if abs(area) < 1e-6:
        return
    r, g, bl = rgb
    for y in range(miny, maxy + 1):
        for x in range(minx, maxx + 1):
            p = (x + 0.5, y + 0.5, 0.0)
            w0 = edge(b, c, p) / area
            w1 = edge(c, a, p) / area
            w2 = edge(a, b, p) / area
            if w0 >= -0.002 and w1 >= -0.002 and w2 >= -0.002:
                z = a[2] * w0 + b[2] * w1 + c[2] * w2
                i = y * w + x
                if z < depth[i]:
                    depth[i] = z
                    o = i * 4
                    color[o] = r
                    color[o + 1] = g
                    color[o + 2] = bl
                    color[o + 3] = 1.0


def draw_line(
    color: list[float],
    w: int,
    h: int,
    a: tuple[float, float],
    b: tuple[float, float],
    rgb: tuple[float, float, float],
    thickness: float,
    alpha: float = 1.0,
) -> None:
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
                cover = 1.0
                # Soft edge of the stroke so outlines stay crisp after downsample.
                edge_d = rad - math.sqrt(d2)
                if edge_d < 0.85:
                    cover = max(0.0, edge_d / 0.85)
                src_a = alpha * cover
                if src_a <= 0.0:
                    continue
                o = (y * w + x) * 4
                da = color[o + 3]
                out_a = src_a + da * (1.0 - src_a)
                if out_a <= 0.0:
                    continue
                for c in range(3):
                    src = rgb[c]
                    dst = color[o + c]
                    color[o + c] = (src * src_a + dst * da * (1.0 - src_a)) / out_a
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
    # Small frames need a fatter prism and thicker ink so the hex still reads.
    if size <= 16:
        radius, y0, y1, pad = 0.58, -0.46, 0.40, 0.08
        outline_px, seam_px = 1.15, 0.70
    elif size <= 24:
        radius, y0, y1, pad = 0.56, -0.44, 0.40, 0.08
        outline_px, seam_px = 1.05, 0.65
    elif size <= 32:
        radius, y0, y1, pad = 0.54, -0.42, 0.42, 0.09
        outline_px, seam_px = 1.00, 0.60
    else:
        radius, y0, y1, pad = 0.52, -0.40, 0.42, 0.10
        outline_px, seam_px = 1.05, 0.65

    corners = hex_corners(radius)
    top = [(x, y1, z) for x, z in corners]
    bot = [(x, y0, z) for x, z in corners]
    crown = (0.0, y1, 0.0)

    # Fit the projected prism into the padded square.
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

    # Top cap: six triangles, lit as one face with a slight centre lift.
    top_rgb = shade(TOP_LIT, (0.0, 1.0, 0.0), True)
    pc = proj(crown)
    ptop = [proj(p) for p in top]
    for i in range(6):
        fill_tri(color, depth, hi, hi, pc, ptop[i], ptop[(i + 1) % 6], top_rgb)

    # Side faces, back to front by projected centre depth.
    pbot = [proj(p) for p in bot]
    faces = []
    for i in range(6):
        a, b = bot[i], bot[(i + 1) % 6]
        n = side_normal(a, b)
        # Camera looks toward -Z after the view transform; keep faces with n toward camera.
        view_n = project((n[0], n[1], n[2]), 1.0, 0.0, 0.0)
        # project() of a direction isn't a true normal transform, so use face centre z.
        mid = (
            (a[0] + b[0]) * 0.5,
            (y0 + y1) * 0.5,
            (a[2] + b[2]) * 0.5,
        )
        z = proj(mid)[2]
        faces.append((z, i, n, view_n))
    faces.sort(reverse=True)  # larger z is farther with this projector

    visible = []
    for z, i, n, _view_n in faces:
        # A face is visible when its outward normal points toward the camera.
        # After yaw/pitch the camera looks along +z of the projector (smaller z is closer).
        mid_top = proj(top[i])
        mid_top2 = proj(top[(i + 1) % 6])
        # Screen-space winding: visible sides face the camera if the quad is front-facing.
        pa, pb, pc2, pd = pbot[i], pbot[(i + 1) % 6], ptop[(i + 1) % 6], ptop[i]
        area = edge(pa, pd, pc2) + edge(pa, pc2, pb)
        if area >= 0.0:
            continue
        visible.append((z, i, n, pa, pb, pc2, pd))

    # Distinct mid vs dark: rank visible sides by lighting.
    lit = []
    for item in visible:
        n = item[2]
        key = norm((0.42, 0.84, 0.28))
        ndk = max(0.0, n[0] * key[0] + n[1] * key[1] + n[2] * key[2])
        lit.append((ndk, item))
    lit.sort(reverse=True)
    for rank, (_ndk, item) in enumerate(lit):
        _z, i, n, pa, pb, pc2, pd = item
        albedo = SIDE_LOAM if rank == 0 else SIDE_DARK
        rgb = shade(albedo, n, False)
        # Force a clearer split between the two front faces.
        if rank == 0:
            rgb = (min(1.0, rgb[0] * 1.06), min(1.0, rgb[1] * 1.04), min(1.0, rgb[2] * 1.02))
        else:
            rgb = (rgb[0] * 0.88, rgb[1] * 0.86, rgb[2] * 0.84)
        fill_tri(color, depth, hi, hi, pa, pd, pc2, rgb)
        fill_tri(color, depth, hi, hi, pa, pc2, pb, rgb)

    # Seams between faces, then a darker silhouette.
    seam_w = seam_px * ss
    out_w = outline_px * ss
    for i in range(6):
        draw_line(color, hi, hi, (ptop[i][0], ptop[i][1]), (ptop[(i + 1) % 6][0], ptop[(i + 1) % 6][1]), EDGE_HI, seam_w * 0.55, 0.55)
    for _z, i, _n, pa, pb, pc2, pd in visible:
        draw_line(color, hi, hi, (pd[0], pd[1]), (pc2[0], pc2[1]), OUTLINE, seam_w, 0.90)
        draw_line(color, hi, hi, (pa[0], pa[1]), (pd[0], pd[1]), OUTLINE, seam_w, 0.85)
        draw_line(color, hi, hi, (pb[0], pb[1]), (pc2[0], pc2[1]), OUTLINE, seam_w, 0.85)
        draw_line(color, hi, hi, (pa[0], pa[1]), (pb[0], pb[1]), OUTLINE, seam_w * 0.9, 0.80)

    # Silhouette: any opaque pixel next to empty gets a dark rim after downsample,
    # but drawing the projected hull now keeps 16 px edges solid.
    hull = silhouette_edges(ptop, pbot, visible)
    for a, b in hull:
        draw_line(color, hi, hi, a, b, OUTLINE, out_w, 1.0)

    lo = downsample(color, hi, size)
    if size <= 32:
        bolden_small(lo, size)
    img = Image.new("RGBA", (size, size))
    px = img.load()
    for y in range(size):
        for x in range(size):
            o = (y * size + x) * 4
            px[x, y] = (
                int(max(0, min(255, round(lo[o] * 255)))),
                int(max(0, min(255, round(lo[o + 1] * 255)))),
                int(max(0, min(255, round(lo[o + 2] * 255)))),
                int(max(0, min(255, round(lo[o + 3] * 255)))),
            )
    return img


def silhouette_edges(
    ptop: list[tuple[float, float, float]],
    pbot: list[tuple[float, float, float]],
    visible: list,
) -> list[tuple[tuple[float, float], tuple[float, float]]]:
    vis_idx = {item[1] for item in visible}
    edges: list[tuple[tuple[float, float], tuple[float, float]]] = []
    # Top outline is always on the silhouette.
    for i in range(6):
        a = (ptop[i][0], ptop[i][1])
        b = (ptop[(i + 1) % 6][0], ptop[(i + 1) % 6][1])
        edges.append((a, b))
    for i in vis_idx:
        a = (pbot[i][0], pbot[i][1])
        b = (pbot[(i + 1) % 6][0], pbot[(i + 1) % 6][1])
        edges.append((a, b))
        edges.append(((ptop[i][0], ptop[i][1]), (pbot[i][0], pbot[i][1])))
        edges.append(((ptop[(i + 1) % 6][0], ptop[(i + 1) % 6][1]), (pbot[(i + 1) % 6][0], pbot[(i + 1) % 6][1])))
    return edges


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
            a = acc[3] / n
            if acc[3] > 1e-6:
                dst[d] = acc[0] / acc[3]
                dst[d + 1] = acc[1] / acc[3]
                dst[d + 2] = acc[2] / acc[3]
            dst[d + 3] = a
    return dst


def bolden_small(px: list[float], size: int) -> None:
    """Keep the hex crisp at 16–32 px without painting the transparent margin."""
    src = px[:]
    for y in range(size):
        for x in range(size):
            i = (y * size + x) * 4
            a = src[i + 3]
            if a < 0.12:
                px[i] = px[i + 1] = px[i + 2] = px[i + 3] = 0.0
                continue
            # Snap fringe coverage so the silhouette stays solid on the taskbar.
            if a >= 0.40:
                px[i + 3] = min(1.0, a + 0.22)
            # Darken rim pixels that already belong to the prism.
            rim = False
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    if dx == 0 and dy == 0:
                        continue
                    sx, sy = x + dx, y + dy
                    if not (0 <= sx < size and 0 <= sy < size) or src[(sy * size + sx) * 4 + 3] < 0.12:
                        rim = True
            if rim and a >= 0.40:
                px[i] = px[i] * 0.45 + OUTLINE[0] * 0.55
                px[i + 1] = px[i + 1] * 0.45 + OUTLINE[1] * 0.55
                px[i + 2] = px[i + 2] * 0.45 + OUTLINE[2] * 0.55
                px[i + 3] = 1.0


def write_png(path: Path, img: Image.Image) -> bytes:
    img.save(path, format="PNG", optimize=True)
    return path.read_bytes()


def png_bytes(img: Image.Image) -> bytes:
    from io import BytesIO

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
        40,  # biSize
        w,
        h * 2,  # XOR + AND
        1,  # planes
        32,  # bit count
        0,  # BI_RGB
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
