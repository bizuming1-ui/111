// Pure TypeScript implementation of the PairLink core. Self-contained (no
// imports besides types) so Node can run it directly for cross-checking.
import type { Core, DecodeResult, SasResult, Sha256Stream } from "./types";

const HEADER = 14;
const TRAILER = 4;
const MAX_PAYLOAD = 1 << 20;

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[i] = c >>> 0;
  }
  return t;
})();

function crc32(data: Uint8Array): number {
  let c = 0xffffffff;
  for (let i = 0; i < data.length; i++) c = CRC_TABLE[(c ^ data[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

const K = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
  0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
  0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
  0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
  0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
  0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);

class TsSha256 implements Sha256Stream {
  private h = new Uint32Array([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]);
  private buf = new Uint8Array(64);
  private n = 0;
  private len = 0;
  private w = new Uint32Array(64);

  private block(p: Uint8Array, off: number) {
    const w = this.w;
    for (let i = 0; i < 16; i++) {
      const j = off + 4 * i;
      w[i] = ((p[j] << 24) | (p[j + 1] << 16) | (p[j + 2] << 8) | p[j + 3]) >>> 0;
    }
    for (let i = 16; i < 64; i++) {
      const a = w[i - 15];
      const b = w[i - 2];
      const s0 = ((a >>> 7) | (a << 25)) ^ ((a >>> 18) | (a << 14)) ^ (a >>> 3);
      const s1 = ((b >>> 17) | (b << 15)) ^ ((b >>> 19) | (b << 13)) ^ (b >>> 10);
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
    }
    const h = this.h;
    let a = h[0], b = h[1], c = h[2], d = h[3], e = h[4], f = h[5], g = h[6], hh = h[7];
    for (let i = 0; i < 64; i++) {
      const S1 = ((e >>> 6) | (e << 26)) ^ ((e >>> 11) | (e << 21)) ^ ((e >>> 25) | (e << 7));
      const ch = (e & f) ^ (~e & g);
      const t1 = (hh + S1 + ch + K[i] + w[i]) >>> 0;
      const S0 = ((a >>> 2) | (a << 30)) ^ ((a >>> 13) | (a << 19)) ^ ((a >>> 22) | (a << 10));
      const mj = (a & b) ^ (a & c) ^ (b & c);
      const t2 = (S0 + mj) >>> 0;
      hh = g; g = f; f = e; e = (d + t1) >>> 0; d = c; c = b; b = a; a = (t1 + t2) >>> 0;
    }
    h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
  }

  update(data: Uint8Array): void {
    this.len += data.length;
    let i = 0;
    if (this.n > 0) {
      const take = Math.min(64 - this.n, data.length);
      this.buf.set(data.subarray(0, take), this.n);
      this.n += take;
      i = take;
      if (this.n === 64) {
        this.block(this.buf, 0);
        this.n = 0;
      }
    }
    for (; i + 64 <= data.length; i += 64) this.block(data, i);
    if (i < data.length) {
      this.buf.set(data.subarray(i), 0);
      this.n = data.length - i;
    }
  }

  digest(): Uint8Array {
    const bits = this.len * 8;
    const padLen = this.n < 56 ? 56 - this.n : 120 - this.n;
    const pad = new Uint8Array(padLen + 8);
    pad[0] = 0x80;
    const dv = new DataView(pad.buffer);
    dv.setUint32(padLen, Math.floor(bits / 0x100000000));
    dv.setUint32(padLen + 4, bits >>> 0);
    this.update(pad);
    const out = new Uint8Array(32);
    const ov = new DataView(out.buffer);
    for (let i = 0; i < 8; i++) ov.setUint32(4 * i, this.h[i]);
    return out;
  }
}

function sha256(data: Uint8Array): Uint8Array {
  const s = new TsSha256();
  s.update(data);
  return s.digest();
}

function encodeFrame(type: number, flags: number, seq: number, payload: Uint8Array): Uint8Array {
  const out = new Uint8Array(HEADER + payload.length + TRAILER);
  const dv = new DataView(out.buffer);
  out[0] = 0x50;
  out[1] = 0x4c;
  out[2] = 1;
  out[3] = type & 0xff;
  dv.setUint16(4, flags & 0xffff);
  dv.setUint32(6, seq >>> 0);
  dv.setUint32(10, payload.length);
  out.set(payload, HEADER);
  dv.setUint32(HEADER + payload.length, crc32(out.subarray(0, HEADER + payload.length)));
  return out;
}

function decodeFrame(buf: Uint8Array): DecodeResult {
  if (buf.length < HEADER + TRAILER) return { ok: false, code: -1 };
  if (buf[0] !== 0x50 || buf[1] !== 0x4c) return { ok: false, code: -2 };
  if (buf[2] !== 1) return { ok: false, code: -3 };
  const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  const plen = dv.getUint32(10);
  if (plen > MAX_PAYLOAD) return { ok: false, code: -6 };
  if (buf.length !== HEADER + plen + TRAILER) return { ok: false, code: -4 };
  const body = buf.length - TRAILER;
  if (crc32(buf.subarray(0, body)) !== dv.getUint32(body)) return { ok: false, code: -5 };
  return {
    ok: true,
    frame: { type: buf[3], flags: dv.getUint16(4), seq: dv.getUint32(6), payload: buf.subarray(HEADER, HEADER + plen) },
  };
}

function sas(host: Uint8Array, guest: Uint8Array, secret: Uint8Array): SasResult {
  const s = new TsSha256();
  const len = new Uint8Array(2);
  s.update(new TextEncoder().encode("pairlink-sas-v1\0"));
  len[0] = host.length >> 8;
  len[1] = host.length & 0xff;
  s.update(len);
  s.update(host);
  len[0] = guest.length >> 8;
  len[1] = guest.length & 0xff;
  s.update(len);
  s.update(guest);
  s.update(secret);
  const d = s.digest();
  const code = (((d[0] << 24) | (d[1] << 16) | (d[2] << 8) | d[3]) >>> 0) % 1_000_000;
  return { code, icons: [d[4] % 64, d[5] % 64, d[6] % 64, d[7] % 64] };
}

export function createTsCore(): Core {
  return {
    engine: "typescript",
    crc32,
    sha256,
    sha256Stream: () => new TsSha256(),
    encodeFrame,
    decodeFrame,
    sas,
  };
}
