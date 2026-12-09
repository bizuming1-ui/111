#!/usr/bin/env python3
"""preview.py - contact sheet (albedo | lit | height) of a raw .mkp pack -> PNG.   usage: preview.py pack.raw out.png [cols]"""
import sys, json, struct, zlib
def png(w, h, rows):
    def ch(t, d): c = struct.pack(">I", len(d)) + t + d; return c + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    raw = b"".join(b"\x00" + bytes(r) for r in rows)
    return b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(raw, 6)) + ch(b"IEND", b"")
def load(p):
    d = open(p, "rb").read()
    if d[:4] != b"MKP1": d = zlib.decompress(d)
    n = struct.unpack("<I", d[4:8])[0]; j = json.loads(d[8:8 + n]); return j, d[8 + n:]
def main():
    j, body = load(sys.argv[1]); C = j["core"]; S = C * C; cols = int(sys.argv[3]) if len(sys.argv) > 3 else 6
    sel = [t for t in j["tiles"]]; step = 2  # downsample x2 for the sheet
    cw = C // step; rows = (len(sel) + cols - 1) // cols; W = cols * (cw + 2); H = rows * (cw + 2)
    img = [[20] * (W * 3) for _ in range(H)]
    for n, t in enumerate(sel):
        o = t["o"]; rgb = body[o:o + 3 * S]; hh = body[o + 3 * S:o + 4 * S]; sp = body[o + 4 * S:o + 5 * S]
        ox = (n % cols) * (cw + 2); oy = (n // cols) * (cw + 2)
        d = t["d"] / 1000.0
        for y in range(cw):
            row = img[oy + y]
            for x in range(cw):
                X, Y = x * step, y * step; k = Y * C + X
                # tiny lambert + spec from the height map (light from top-left)
                hx = (hh[Y * C + (X + 1) % C] - hh[Y * C + (X - 1) % C]) / 255.0 * 0.5 * C * d
                hy = (hh[((Y + 1) % C) * C + X] - hh[((Y - 1) % C) * C + X]) / 255.0 * 0.5 * C * d
                l = (hx + hy) * 0.6 + 1.0; l = max(0.55, min(1.5, l))
                for c in range(3): row[(ox + x) * 3 + c] = max(0, min(255, int(rgb[k * 3 + c] * l + (sp[k] / 255.0) * 18 * max(0, l - 1.1) * 4)))
    open(sys.argv[2], "wb").write(png(W, H, img)); print(len(sel), "tiles ->", sys.argv[2], W, "x", H)
main()
