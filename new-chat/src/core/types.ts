export interface Sha256Stream {
  update(data: Uint8Array): void;
  digest(): Uint8Array;
}

export interface DecodedFrame {
  type: number;
  flags: number;
  seq: number;
  payload: Uint8Array;
}

export type DecodeResult = { ok: true; frame: DecodedFrame } | { ok: false; code: number };

export interface SasResult {
  /** 0..999999 */
  code: number;
  /** four indexes in 0..63 */
  icons: number[];
}

/** The protocol core. Implemented in Rust (WASM) and in TypeScript (fallback). */
export interface Core {
  engine: "rust-wasm" | "typescript";
  crc32(data: Uint8Array): number;
  sha256(data: Uint8Array): Uint8Array;
  sha256Stream(): Sha256Stream;
  encodeFrame(type: number, flags: number, seq: number, payload: Uint8Array): Uint8Array;
  decodeFrame(buf: Uint8Array): DecodeResult;
  sas(host: Uint8Array, guest: Uint8Array, secret: Uint8Array): SasResult;
}
