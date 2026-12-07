import { WASM_B64, WASM_BYTES, WASM_SHA256 } from "../generated/wasm";
import { createTsCore } from "./ts-core";
import type { Core } from "./types";
import { loadWasmCore } from "./wasm-core";

export type { Core } from "./types";
export { createTsCore };
export const wasmInfo = { sha256: WASM_SHA256, bytes: WASM_BYTES };

const enc = new TextEncoder();
export const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");

/** Known-answer check so a corrupted/mismatched .wasm can never be trusted silently. */
export function selfTest(core: Core): boolean {
  const crc = core.crc32(enc.encode("123456789")) === 0xcbf43926;
  const sha = hex(core.sha256(enc.encode("abc"))) === "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
  const f = core.decodeFrame(core.encodeFrame(2, 7, 99, enc.encode("hi")));
  return crc && sha && f.ok && f.frame.seq === 99;
}

export function b64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

let cached: Promise<Core> | null = null;

/** The Rust/WASM core is embedded in the bundle (base64) — no network fetch, no asset path to break. */
export function loadCore(): Promise<Core> {
  cached ??= (async () => {
    try {
      const core = await loadWasmCore(b64ToBytes(WASM_B64));
      if (!selfTest(core)) throw new Error("wasm self-test failed");
      return core;
    } catch (err) {
      console.warn("[pairlink] Rust/WASM core unavailable, using TypeScript core:", err);
      return createTsCore();
    }
  })();
  return cached;
}
