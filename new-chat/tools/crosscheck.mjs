#!/usr/bin/env node
// Differential test: Rust(WASM) vs TypeScript vs C vs Python must agree on
// every CRC32 / SHA-256 / frame / SAS computation, including malformed frames.
//
//   node tools/crosscheck.mjs [caseCount]
import { readFileSync, writeFileSync, mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { createHash } from "node:crypto";
import { build } from "esbuild";
import { spawnSync } from "node:child_process";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

// Node 20 cannot import .ts directly: bundle the two TS modules with esbuild first.
const tmp = mkdtempSync(resolve(tmpdir(), "pl-xcheck-"));
const entry = resolve(tmp, "entry.ts");
writeFileSync(entry, `export { createTsCore } from ${JSON.stringify(resolve(root, "src/core/ts-core.ts"))};\nexport { loadWasmCore } from ${JSON.stringify(resolve(root, "src/core/wasm-core.ts"))};\n`);
const out = resolve(tmp, "entry.mjs");
await build({ entryPoints: [entry], outfile: out, bundle: true, format: "esm", platform: "node", logLevel: "silent" });
const { createTsCore, loadWasmCore } = await import(out);
const N = Number(process.argv[2] || 600);

// ---------- deterministic PRNG ----------
let seed = 0x9e3779b9;
const rnd = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const ri = (n) => Math.floor(rnd() * n);
const bytes = (n) => Uint8Array.from({ length: n }, () => ri(256));
const hx = (b) => (b.length ? Buffer.from(b).toString("hex") : "-");
const unhex = (s) => (s === "-" ? new Uint8Array(0) : new Uint8Array(Buffer.from(s, "hex")));
const hex32 = (n) => (n >>> 0).toString(16).padStart(8, "0");

// ---------- reference implementation used to *build* frames for decode cases ----------
const ts = createTsCore();
const wasm = await loadWasmCore(readFileSync(resolve(root, "native/pairlink_core.wasm")));

// ---------- test cases ----------
const cases = [];
const sizes = [0, 1, 2, 3, 55, 56, 57, 63, 64, 65, 119, 120, 121, 127, 128, 129, 1000, 4096, 16384];
for (const n of sizes) {
  const d = bytes(n);
  cases.push(`crc32 ${hx(d)}`, `sha256 ${hx(d)}`, `sha256s ${1 + ri(70)} ${hx(d)}`);
}
cases.push("crc32 " + hx(new TextEncoder().encode("123456789")));
cases.push("sha256 " + hx(new TextEncoder().encode("abc")));
for (let i = 0; i < N; i++) {
  const payload = bytes(ri(i % 10 === 0 ? 3000 : 200));
  const type = ri(256), flags = ri(65536), seq = Math.floor(rnd() * 4294967296);
  cases.push(`frame ${type} ${flags} ${seq} ${hx(payload)}`);
  const good = ts.encodeFrame(type, flags, seq, payload);
  cases.push(`decode ${hx(good)}`);
  // mutations
  const m = good.slice();
  m[ri(m.length)] ^= 1 << ri(8);
  cases.push(`decode ${hx(m)}`);
  cases.push(`decode ${hx(good.slice(0, ri(good.length)))}`);
  cases.push(`decode ${hx(Uint8Array.from([...good, ...bytes(1 + ri(3))]))}`);
  if (i % 7 === 0) {
    const big = good.slice(); // length field lies: > MAX_PAYLOAD with short buffer
    new DataView(big.buffer).setUint32(10, (1 << 20) + 1 + ri(1000));
    cases.push(`decode ${hx(big)}`);
    const wrongVer = good.slice(); wrongVer[2] = 2 + ri(200);
    cases.push(`decode ${hx(wrongVer)}`);
    const wrongMagic = good.slice(); wrongMagic[ri(2)] ^= 0x20;
    cases.push(`decode ${hx(wrongMagic)}`);
  }
  if (i % 3 === 0) {
    cases.push(`sas ${hx(bytes(65))} ${hx(bytes(65))} ${hx(bytes(16))}`);
  }
}
cases.push(`sas - - -`, `sas ${hx(bytes(1))} - ${hx(bytes(300))}`);
cases.push(`decode -`, `decode 504c`);

// ---------- in-process engines ----------
function run(core, line) {
  const t = line.split(" ");
  switch (t[0]) {
    case "crc32": return hex32(core.crc32(unhex(t[1])));
    case "sha256": return hx(core.sha256(unhex(t[1])));
    case "sha256s": {
      const chunk = Math.max(1, Number(t[1]));
      const data = unhex(t[2]);
      const s = core.sha256Stream();
      for (let o = 0; o < data.length; o += chunk) s.update(data.subarray(o, Math.min(o + chunk, data.length)));
      return hx(s.digest());
    }
    case "frame": return hx(core.encodeFrame(+t[1], +t[2], +t[3], unhex(t[4])));
    case "decode": {
      const r = core.decodeFrame(unhex(t[1]));
      return r.ok ? `ok ${r.frame.type} ${r.frame.flags} ${r.frame.seq} ${hx(r.frame.payload)}` : `err ${r.code}`;
    }
    case "sas": {
      const r = core.sas(unhex(t[1]), unhex(t[2]), unhex(t[3]));
      const code = Buffer.alloc(4);
      code.writeUInt32BE(r.code);
      return Buffer.concat([code, Buffer.from(r.icons)]).toString("hex");
    }
  }
  return "error";
}

function external(cmd, args, input) {
  const r = spawnSync(cmd, args, { input, encoding: "utf8", maxBuffer: 1 << 28 });
  if (r.status !== 0) throw new Error(`${cmd} failed: ${r.stderr}`);
  return r.stdout.split("\n").slice(0, -1);
}

// build the C reference
const cBin = resolve(root, "native/c/pairlink_ref");
const cc = spawnSync("gcc", ["-O2", "-std=gnu99", "-Wall", "-Wextra", "-o", cBin, resolve(root, "native/c/pairlink_ref.c")], { encoding: "utf8" });
if (cc.status !== 0) { console.error(cc.stderr); process.exit(2); }

const input = cases.join("\n") + "\n";
const results = {
  "rust-wasm": cases.map((c) => run(wasm, c)),
  typescript: cases.map((c) => run(ts, c)),
  c: external(cBin, [], input),
  python: external("python3", [resolve(root, "tools/pairlink_ref.py")], input),
};

// ---------- compare ----------
let bad = 0;
const names = Object.keys(results);
for (const name of names) {
  if (results[name].length !== cases.length) {
    console.error(`✗ ${name}: produced ${results[name].length} lines, expected ${cases.length}`);
    bad++;
  }
}
for (let i = 0; i < cases.length && bad < 10; i++) {
  const ref = results.python[i];
  for (const name of names) {
    if (results[name][i] !== ref) {
      console.error(`✗ mismatch on case ${i}: ${cases[i].slice(0, 120)}\n   python=${ref.slice(0, 100)}\n   ${name}=${String(results[name][i]).slice(0, 100)}`);
      bad++;
    }
  }
}

// known answers
const known = [
  ["crc32 " + hx(new TextEncoder().encode("123456789")), "cbf43926"],
  ["sha256 " + hx(new TextEncoder().encode("abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"],
  ["sha256 -", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"],
];
for (const [c, want] of known) {
  const i = cases.indexOf(c);
  if (results.python[i] !== want) { console.error(`✗ known-answer failed: ${c}`); bad++; }
}

const decodeOk = results.python.filter((l, i) => cases[i].startsWith("decode") && l.startsWith("ok")).length;
const decodeErr = results.python.filter((l, i) => cases[i].startsWith("decode") && l.startsWith("err")).length;
const codes = new Set(results.python.filter((l) => l.startsWith("err")).map((l) => l.slice(4)));
console.log(`cases: ${cases.length}  (decode ok=${decodeOk}, rejected=${decodeErr}, error codes seen: ${[...codes].sort().join(",")})`);
if (bad) {
  console.error(`\nFAILED: ${bad} problem(s)`);
  process.exit(1);
}
console.log(`✓ ${names.join(" = ")} — all ${names.length} implementations agree on every case`);

// Evidence consumed by the web app's "Core Lab" tab.
const count = (p) => cases.filter((c) => c.startsWith(p)).length;
const report = {
  generatedAt: new Date().toISOString(),
  cases: cases.length,
  implementations: names,
  byKind: { crc32: count("crc32"), sha256: count("sha256 "), sha256Stream: count("sha256s"), frameEncode: count("frame"), frameDecode: count("decode"), sas: count("sas") },
  decodeAccepted: decodeOk,
  decodeRejected: decodeErr,
  errorCodes: [...codes].sort(),
  wasmSha256: createHash("sha256").update(readFileSync(resolve(root, "native/pairlink_core.wasm"))).digest("hex"),
  allAgree: true,
};
mkdirSync(resolve(root, "src/generated"), { recursive: true });
writeFileSync(resolve(root, "src/generated/crosscheck.json"), JSON.stringify(report, null, 2) + "\n");
console.log("report → src/generated/crosscheck.json");
