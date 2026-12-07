// Loader/binding for the Rust core compiled to WASM (native/rust).
// Self-contained so it can be exercised from Node as well as the browser.
import type { Core, DecodeResult, SasResult, Sha256Stream } from "./types";

interface Exports {
  memory: WebAssembly.Memory;
  pl_alloc(len: number): number;
  pl_free(ptr: number, len: number): void;
  pl_crc32(ptr: number, len: number): number;
  pl_sha256(ptr: number, len: number, out: number): void;
  pl_sha256_new(): number;
  pl_sha256_update(ctx: number, ptr: number, len: number): void;
  pl_sha256_final(ctx: number, out: number): void;
  pl_frame_encode(type: number, flags: number, seq: number, ptr: number, len: number, out: number): number;
  pl_frame_decode(ptr: number, len: number, out: number): number;
  pl_sas(hp: number, hl: number, gp: number, gl: number, sp: number, sl: number, out: number): void;
  pl_version(): number;
}

const HEADER = 14;
const TRAILER = 4;

export async function loadWasmCore(bytes: ArrayBuffer | Uint8Array): Promise<Core> {
  const source = bytes instanceof Uint8Array ? (bytes.slice().buffer as ArrayBuffer) : bytes;
  const { instance } = await WebAssembly.instantiate(source, {});
  const x = instance.exports as unknown as Exports;
  if (x.pl_version() !== 1) throw new Error("unsupported pairlink core version");

  const view = () => new Uint8Array(x.memory.buffer);

  // Copy `data` into WASM memory for the duration of `fn`.
  function withBuf<T>(data: Uint8Array, fn: (ptr: number) => T): T {
    const ptr = x.pl_alloc(data.length);
    try {
      view().set(data, ptr);
      return fn(ptr);
    } finally {
      x.pl_free(ptr, data.length);
    }
  }
  function withOut<T>(size: number, fn: (ptr: number) => T): T {
    const ptr = x.pl_alloc(size);
    try {
      return fn(ptr);
    } finally {
      x.pl_free(ptr, size);
    }
  }
  const read = (ptr: number, n: number) => view().slice(ptr, ptr + n);

  const sha256 = (data: Uint8Array) =>
    withBuf(data, (p) =>
      withOut(32, (o) => {
        x.pl_sha256(p, data.length, o);
        return read(o, 32);
      }),
    );

  class WasmSha implements Sha256Stream {
    private ctx = x.pl_sha256_new();
    private done = false;
    update(data: Uint8Array) {
      if (this.done) throw new Error("sha256 stream finished");
      withBuf(data, (p) => x.pl_sha256_update(this.ctx, p, data.length));
    }
    digest() {
      if (this.done) throw new Error("sha256 stream finished");
      this.done = true;
      return withOut(32, (o) => {
        x.pl_sha256_final(this.ctx, o);
        return read(o, 32);
      });
    }
  }

  return {
    engine: "rust-wasm",
    crc32: (d) => withBuf(d, (p) => x.pl_crc32(p, d.length) >>> 0),
    sha256,
    sha256Stream: () => new WasmSha(),
    encodeFrame(type, flags, seq, payload) {
      const total = HEADER + payload.length + TRAILER;
      return withBuf(payload, (p) =>
        withOut(total, (o) => {
          const n = x.pl_frame_encode(type, flags, seq, p, payload.length, o);
          return read(o, n);
        }),
      );
    },
    decodeFrame(buf): DecodeResult {
      return withBuf(buf, (p) =>
        withOut(16, (o) => {
          const code = x.pl_frame_decode(p, buf.length, o);
          if (code !== 0) return { ok: false as const, code };
          const f = new Uint32Array(x.memory.buffer.slice(o, o + 16));
          return {
            ok: true as const,
            frame: { type: f[0], flags: f[1], seq: f[2], payload: buf.slice(HEADER, HEADER + f[3]) },
          };
        }),
      );
    },
    sas(host, guest, secret): SasResult {
      return withBuf(host, (hp) =>
        withBuf(guest, (gp) =>
          withBuf(secret, (sp) =>
            withOut(8, (o) => {
              x.pl_sas(hp, host.length, gp, guest.length, sp, secret.length, o);
              const r = read(o, 8);
              const code = ((r[0] << 24) | (r[1] << 16) | (r[2] << 8) | r[3]) >>> 0;
              return { code, icons: [r[4], r[5], r[6], r[7]] };
            }),
          ),
        ),
      );
    },
  };
}
