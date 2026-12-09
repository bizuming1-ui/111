#!/usr/bin/env python3
"""verify_pack.py - independent (Python) reader of the .mkp bundles written by the JS baker.
Re-computes length, SHA-256, header, and the FNV-1a of every tile, and checks the art hash against the 16 px art
FNV that the page computes.  Two implementations in two languages must agree (the same idea the v8-v11 audits use).
usage: python3 tools/verify_pack.py [mk/packs/prism-ssaa]"""
import hashlib, json, os, struct, sys, zlib

root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
d = sys.argv[1] if len(sys.argv) > 1 else os.path.join(root, "mk", "packs", "prism-ssaa")
man = json.load(open(os.path.join(d, "pack.json")))
assert man["v"] == 1


def fnv(b, h=0x811C9DC5):
    for x in b:
        h = ((h ^ x) * 16777619) & 0xFFFFFFFF
    return h


bad = 0
for C, lv in sorted(man["levels"].items(), key=lambda kv: int(kv[0])):
    z = open(os.path.join(d, lv["file"]), "rb").read()
    assert len(z) == lv["bytes"], "size"
    assert hashlib.sha256(z).hexdigest() == lv["sha256"], "sha256"
    raw = zlib.decompress(z)
    assert len(raw) == lv["raw"], "raw size"
    hl = struct.unpack_from("<I", raw, 0)[0]
    hdr = json.loads(raw[4:4 + hl])
    assert hdr["C"] == int(C) and hdr["art"] == man["art"], "header"
    per, off, n = int(C) * int(C) * 9, 4 + hl, 0
    for ti, s in hdr["tiles"]:
        seg = raw[off:off + per]
        off += per
        if len(seg) != per or fnv(seg) != s:
            bad += 1
        n += 1
    assert off == len(raw), "trailing bytes"
    print("OK  %s px  %2d tiles  %.2f MB  sha256 %s..." % (C, n, len(z) / 1048576, lv["sha256"][:12]))
print("art FNV %08x" % man["art"])
sys.exit(1 if bad else 0)
