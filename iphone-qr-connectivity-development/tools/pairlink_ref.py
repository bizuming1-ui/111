#!/usr/bin/env python3
"""PairLink protocol reference implementation in Python (stdlib only).

Third independent implementation of the wire contract, same stdin/stdout CLI
as native/c/pairlink_ref.c. Built on zlib.crc32 / hashlib so it is also an
oracle for the hand-written CRC and SHA-256 in Rust and C.
"""
import hashlib
import struct
import sys
import zlib

HEADER, TRAILER, MAX_PAYLOAD = 14, 4, 1 << 20
ERR_SHORT, ERR_MAGIC, ERR_VERSION, ERR_LENGTH, ERR_CRC, ERR_TOO_LARGE = -1, -2, -3, -4, -5, -6


def unhex(s: str) -> bytes:
    return b"" if s == "-" else bytes.fromhex(s)


def hx(b: bytes) -> str:
    return b.hex() if b else "-"


def encode_frame(ty: int, flags: int, seq: int, payload: bytes) -> bytes:
    body = b"PL" + bytes([1, ty & 0xFF]) + struct.pack(">HII", flags & 0xFFFF, seq & 0xFFFFFFFF, len(payload)) + payload
    return body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def decode_frame(buf: bytes):
    if len(buf) < HEADER + TRAILER:
        return ERR_SHORT, None
    if buf[0:2] != b"PL":
        return ERR_MAGIC, None
    if buf[2] != 1:
        return ERR_VERSION, None
    plen = struct.unpack(">I", buf[10:14])[0]
    if plen > MAX_PAYLOAD:
        return ERR_TOO_LARGE, None
    if len(buf) != HEADER + plen + TRAILER:
        return ERR_LENGTH, None
    if zlib.crc32(buf[:-TRAILER]) & 0xFFFFFFFF != struct.unpack(">I", buf[-TRAILER:])[0]:
        return ERR_CRC, None
    flags, seq = struct.unpack(">HI", buf[4:6] + buf[6:10])
    return 0, (buf[3], flags, seq, buf[HEADER:HEADER + plen])


def sas(host: bytes, guest: bytes, secret: bytes) -> bytes:
    d = hashlib.sha256(
        b"pairlink-sas-v1\0" + struct.pack(">H", len(host)) + host + struct.pack(">H", len(guest)) + guest + secret
    ).digest()
    code = struct.unpack(">I", d[:4])[0] % 1_000_000
    return struct.pack(">I", code) + bytes(x % 64 for x in d[4:8])


def handle(line: str) -> str:
    t = line.split()
    if not t:
        return ""
    op = t[0]
    if op == "crc32" and len(t) == 2:
        return "%08x" % (zlib.crc32(unhex(t[1])) & 0xFFFFFFFF)
    if op == "sha256" and len(t) == 2:
        return hashlib.sha256(unhex(t[1])).hexdigest()
    if op == "sha256s" and len(t) == 3:
        chunk = max(1, int(t[1]))
        data, h = unhex(t[2]), hashlib.sha256()
        for i in range(0, len(data), chunk):
            h.update(data[i:i + chunk])
        return h.hexdigest()
    if op == "frame" and len(t) == 5:
        return hx(encode_frame(int(t[1]), int(t[2]), int(t[3]), unhex(t[4])))
    if op == "decode" and len(t) == 2:
        code, f = decode_frame(unhex(t[1]))
        return "err %d" % code if code else "ok %d %d %d %s" % (f[0], f[1], f[2], hx(f[3]))
    if op == "sas" and len(t) == 4:
        return sas(unhex(t[1]), unhex(t[2]), unhex(t[3])).hex()
    return "error"


if __name__ == "__main__":
    for ln in sys.stdin:
        out = handle(ln)
        if out != "" or ln.strip():
            sys.stdout.write(out + "\n")
