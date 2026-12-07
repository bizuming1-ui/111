import { createTsCore } from "./ts-core";
import type { Core } from "./types";
import { loadWasmCore } from "./wasm-core";

export type { Core } from "./types";

const enc = new TextEncoder();

/** Known-answer check so a corrupted/mismatched .wasm can never be trusted silently. */
function selfTest(core: Core): boolean {
  const crc = core.crc32(enc.encode("123456789")) === 0xcbf43926;
  const sha = Array.from(core.sha256(enc.encode("abc")), (b) => b.toString(16).padStart(2, "0")).join("");
  const frame = core.decodeFrame(core.encodeFrame(2, 7, 99, enc.encode("hi")));
  return crc && sha === "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" && frame.ok && frame.frame.seq === 99;
}

let cached: Promise<Core> | null = null;

/** Prefers the Rust/WASM core; falls back to the TypeScript twin if WASM is unavailable. */
export function loadCore(): Promise<Core> {
  cached ??= (async () => {
    try {
      const res = await fetch("/pairlink_core.wasm", { cache: "force-cache" });
      if (!res.ok) throw new Error(`wasm http ${res.status}`);
      const core = await loadWasmCore(await res.arrayBuffer());
      if (!selfTest(core)) throw new Error("wasm self-test failed");
      return core;
    } catch (err) {
      console.warn("[pairlink] Rust/WASM core unavailable, using TypeScript core:", err);
      return createTsCore();
    }
  })();
  return cached;
}
