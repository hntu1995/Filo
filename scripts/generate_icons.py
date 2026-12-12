"""Generate crisp RGBA PNG and ICO icons for Filo using only Python stdlib."""
import math
import os
import struct
import zlib


def make_png(width: int, height: int, rgba_bytes: bytes) -> bytes:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw_rows = bytearray()
    stride = width * 4
    for y in range(height):
        raw_rows.append(0)
        raw_rows.extend(rgba_bytes[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw_rows), 9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", idat)
        + chunk(b"IEND", b"")
    )


def blend(dst: list[float], r: float, g: float, b: float, a: float) -> None:
    if a <= 0.0:
        return
    inv = 1.0 - a
    dst[0] = r * a + dst[0] * inv
    dst[1] = g * a + dst[1] * inv
    dst[2] = b * a + dst[2] * inv
    dst[3] = a + dst[3] * inv


def sd_rounded_rect(px: float, py: float, cx: float, cy: float, hw: float, hh: float, r: float) -> float:
    dx = abs(px - cx) - hw + r
    dy = abs(py - cy) - hh + r
    return math.hypot(max(dx, 0.0), max(dy, 0.0)) + min(max(dx, dy), 0.0) - r


def render_icon(size: int) -> bytes:
    buf = bytearray(size * size * 4)
    for y in range(size):
        for x in range(size):
            # Normalized coordinates in [0, 1]
            u = (x + 0.5) / size
            v = (y + 0.5) / size
            px = [0.0, 0.0, 0.0, 0.0]

            # Background rounded square
            d_bg = sd_rounded_rect(u, v, 0.5, 0.5, 0.44, 0.44, 0.14)
            aa_bg = max(0.0, min(1.0, 0.5 - d_bg * size * 0.9))
            if aa_bg > 0.0:
                t = (u * 0.5 + v * 0.8) / 1.3
                r = 30 + t * 18
                g = 41 + t * 24
                b = 88 + t * 65
                blend(px, r, g, b, aa_bg)

            # Folder back tab
            d_tab = sd_rounded_rect(u, v, 0.34, 0.33, 0.16, 0.08, 0.035)
            aa_tab = max(0.0, min(1.0, 0.5 - d_tab * size * 0.9))
            if aa_tab > 0.0:
                blend(px, 99, 102, 241, aa_tab)

            # Folder body
            d_body = sd_rounded_rect(u, v, 0.50, 0.55, 0.31, 0.21, 0.055)
            aa_body = max(0.0, min(1.0, 0.5 - d_body * size * 0.9))
            if aa_body > 0.0:
                # Indigo-to-teal gradient
                t = (u - 0.19) / 0.62
                t = max(0.0, min(1.0, t))
                r = 99 * (1 - t) + 20 * t
                g = 102 * (1 - t) + 184 * t
                b = 241 * (1 - t) + 166 * t
                blend(px, r, g, b, aa_body)

            # Crisp rule lines inside folder
            for line_y, line_hw, line_cx in [(0.50, 0.17, 0.45), (0.59, 0.13, 0.41)]:
                d_line = sd_rounded_rect(u, v, line_cx, line_y, line_hw, 0.022, 0.015)
                aa_line = max(0.0, min(1.0, 0.5 - d_line * size * 0.9))
                if aa_line > 0.0:
                    blend(px, 240, 249, 255, aa_line * 0.92)

            # Small sparkle diamond on top-right
            sx = abs(u - 0.72)
            sy = abs(v - 0.31)
            d_spark = (sx ** 0.7 + sy ** 0.7) - (0.095 ** 0.7)
            aa_spark = max(0.0, min(1.0, 0.5 - d_spark * size * 1.1))
            if aa_spark > 0.0:
                blend(px, 251, 191, 36, aa_spark)

            idx = (y * size + x) * 4
            buf[idx] = int(max(0, min(255, round(px[0]))))
            buf[idx + 1] = int(max(0, min(255, round(px[1]))))
            buf[idx + 2] = int(max(0, min(255, round(px[2]))))
            buf[idx + 3] = int(max(0, min(255, round(px[3] * 255))))
    return bytes(buf)


def render_rect_tile(width: int, height: int) -> bytes:
    """Render a dark canvas tile (#0B0F17) with the centered Filo icon for Microsoft Store assets."""
    icon_size = max(16, int(min(width, height) * 0.64))
    icon_rgba = render_icon(icon_size)
    buf = bytearray(width * height * 4)
    for i in range(0, len(buf), 4):
        buf[i] = 11
        buf[i + 1] = 15
        buf[i + 2] = 23
        buf[i + 3] = 255

    ox = (width - icon_size) // 2
    oy = (height - icon_size) // 2
    for iy in range(icon_size):
        dy = oy + iy
        if not (0 <= dy < height):
            continue
        for ix in range(icon_size):
            dx = ox + ix
            if not (0 <= dx < width):
                continue
            s = (iy * icon_size + ix) * 4
            a = icon_rgba[s + 3] / 255.0
            if a <= 0.0:
                continue
            d = (dy * width + dx) * 4
            inv = 1.0 - a
            buf[d] = int(round(icon_rgba[s] * a + buf[d] * inv))
            buf[d + 1] = int(round(icon_rgba[s + 1] * a + buf[d + 1] * inv))
            buf[d + 2] = int(round(icon_rgba[s + 2] * a + buf[d + 2] * inv))
            buf[d + 3] = 255
    return bytes(buf)


def make_ico(png_entries: list[tuple[int, bytes]]) -> bytes:
    header = struct.pack("<HHH", 0, 1, len(png_entries))
    offset = 6 + 16 * len(png_entries)
    dirs = bytearray()
    payload = bytearray()
    for size, data in png_entries:
        dim = 0 if size >= 256 else size
        dirs.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset))
        payload.extend(data)
        offset += len(data)
    return header + bytes(dirs) + bytes(payload)


def main() -> None:
    root_dir = os.path.dirname(os.path.dirname(__file__))
    out_dir = os.path.join(root_dir, "src-tauri", "icons")
    msix_dir = os.path.join(root_dir, "packaging", "msix", "Assets")
    os.makedirs(out_dir, exist_ok=True)
    os.makedirs(msix_dir, exist_ok=True)

    p32 = make_png(32, 32, render_icon(32))
    p128 = make_png(128, 128, render_icon(128))
    p256 = make_png(256, 256, render_icon(256))

    with open(os.path.join(out_dir, "32x32.png"), "wb") as f:
        f.write(p32)
    with open(os.path.join(out_dir, "128x128.png"), "wb") as f:
        f.write(p128)
    with open(os.path.join(out_dir, "128x128@2x.png"), "wb") as f:
        f.write(p256)
    with open(os.path.join(out_dir, "icon.ico"), "wb") as f:
        f.write(make_ico([(32, p32), (128, p128), (256, p256)]))

    store_specs = [
        ("StoreLogo.png", 50, 50, False),
        ("Square44x44Logo.png", 44, 44, False),
        ("Square150x150Logo.png", 150, 150, False),
        ("Square310x310Logo.png", 310, 310, False),
        ("Wide310x150Logo.png", 310, 150, True),
        ("SplashScreen.png", 620, 300, True),
    ]
    for fname, w, h, rect_tile in store_specs:
        pixels = render_rect_tile(w, h) if rect_tile else render_icon(w)
        with open(os.path.join(msix_dir, fname), "wb") as f:
            f.write(make_png(w, h, pixels))

    print("Generated icons in", out_dir, "and Store assets in", msix_dir)


if __name__ == "__main__":
    main()
