#!/usr/bin/env node
// End-to-end protocol simulation in Node (no browser needed):
// real Rust/WASM framing core + real WebCrypto + the real PairLink engine,
// signaling through the in-memory relay, transport = in-memory loopback data channel.
//
//   node tools/e2e-sim.mjs
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const tmp = mkdtempSync(resolve(tmpdir(), "pl-e2e-"));
const entry = resolve(tmp, "entry.ts");
writeFileSync(entry, `export * from ${JSON.stringify(resolve(root, "src/lib/peer.ts"))};\nexport * from ${JSON.stringify(resolve(root, "src/lib/relay.ts"))};\n`);
await build({ entryPoints: [entry], outfile: resolve(tmp, "e.mjs"), bundle: true, format: "esm", platform: "node", logLevel: "silent" });
const { PairLink, MemoryRelay, parseJoin } = await import(resolve(tmp, "e.mjs"));

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(fn, ms = 6000, what = "condition") {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) {
    if (fn()) return;
    await sleep(15);
  }
  throw new Error(`timeout waiting for ${what}`);
}
let pass = 0, fail = 0;
const ok = (c, msg) => { c ? pass++ : fail++; console.log(`${c ? "  ✓" : "  ✗"} ${msg}`); };
const mk = (role, relay, extra = {}) => new PairLink(role, { relay, ice: [], baseUrl: "https://example.github.io/111/", rtc: "loopback", ...extra });
const st = (p) => p.getSnapshot();

async function pair(relay, extra) {
  const a = mk("host", relay, { label: "A", ...extra });
  await a.startHost();
  const join = parseJoin(st(a).joinUrl);
  const b = mk("guest", relay, { label: "B", ...extra });
  await b.startGuest(join);
  return { a, b, join };
}

console.log("1) happy path: QR → claim → offer/answer → HELLO → SAS → chat → file");
{
  const relay = new MemoryRelay(); relay.latency = 5;
  const { a, b, join } = await pair(relay);
  ok(/^https:\/\/example\.github\.io\/111\/#j=/.test(st(a).joinUrl), "invite URL keeps the secret in the #fragment");
  ok(join.secret.length === 22, "128-bit secret parsed from the URL");
  await until(() => st(a).phase === "secure" && st(b).phase === "secure", 6000, "both secure");
  ok(st(a).sas.code === st(b).sas.code && st(a).sas.icons.join() === st(b).sas.icons.join(), `identical SAS on both ends (${st(a).sas.code} ${st(a).sas.icons.join("")})`);
  ok(st(a).engine === "rust-wasm", "framing/SAS ran in the Rust/WASM core");
  await a.sendChat("你好 B"); await b.sendChat("hello A");
  await until(() => st(b).chat.some((c) => !c.mine && c.text === "你好 B") && st(a).chat.some((c) => !c.mine && c.text === "hello A"), 3000, "chat");
  ok(true, "chat delivered both ways (AES-256-GCM)");
  const data = new Uint8Array(300_000).map((_, i) => (i * 31 + 7) & 255);
  globalThis.File ??= (await import("node:buffer")).File;
  await a.sendFile(new File([data], "blob.bin"));
  await until(() => st(b).transfers.some((t) => t.status === "done"), 6000, "file");
  ok(st(b).transfers[0].verified && st(b).transfers[0].size === 300_000, "300 KB file received, streamed SHA-256 verified");
  await until(() => st(a).rttMs !== null, 5000, "rtt");
  ok(true, `encrypted ping/pong RTT measured (${st(a).rttMs} ms)`);
  a.close(); b.close();
}

console.log("2) one-time QR: a second device is rejected");
{
  const relay = new MemoryRelay(); relay.latency = 5;
  const { a, b, join } = await pair(relay);
  const c = mk("guest", relay, { label: "C" });
  await c.startGuest(join);
  await until(() => st(c).phase === "failed", 4000, "C rejected");
  ok(/另一台设备/.test(st(c).error), "device C: " + st(c).error.slice(0, 30) + "…");
  await until(() => st(a).phase === "secure" && st(b).phase === "secure", 6000, "A+B unaffected");
  ok(true, "A and B still connected");
  a.close(); b.close(); c.close();
}

console.log("3) wrong secret (someone who did not really scan the QR)");
{
  const relay = new MemoryRelay(); relay.latency = 5;
  const a = mk("host", relay, { label: "A" }); await a.startHost();
  const j = parseJoin(st(a).joinUrl);
  const evil = mk("guest", relay, { label: "EVIL", connectTimeoutMs: 1500 });
  await evil.startGuest({ ...j, secret: "AAAAAAAAAAAAAAAAAAAAAA" });
  await until(() => st(a).forged >= 1, 3000, "host drops forged claim");
  ok(st(a).phase === "waiting", "host ignored the unauthenticated claim and keeps waiting");
  const b = mk("guest", relay, { label: "B" }); await b.startGuest(j);
  await until(() => st(a).phase === "secure" && st(b).phase === "secure", 6000, "real guest still pairs");
  ok(true, "the real QR holder still pairs afterwards (no DoS by forged messages)");
  await until(() => st(evil).phase === "failed", 4000, "evil times out");
  ok(true, "attacker times out: " + st(evil).error.slice(0, 22) + "…");
  a.close(); b.close(); evil.close();
}

for (const [act, re, label] of [["bitflip", /CRC/, "bit flip → Rust core rejects frame (ERR_CRC)"], ["forge", /AES-GCM/, "forged ciphertext with valid CRC → AES-GCM authentication fails"], ["replay", /序号/, "replayed frame → sequence check fails"]]) {
  console.log(`4) attack: ${act}`);
  const relay = new MemoryRelay(); relay.latency = 5;
  const { a, b } = await pair(relay);
  await until(() => st(a).phase === "secure" && st(b).phase === "secure", 6000, "secure");
  a.lab.next = act;
  await a.sendChat("attack payload");
  await until(() => st(b).phase === "failed", 4000, "B aborts");
  ok(re.test(st(b).error), label);
  await until(() => ["closed", "failed"].includes(st(a).phase), 4000, "A notices");
  a.close(); b.close();
}

console.log(`\n${fail ? "FAILED" : "ALL PASSED"}: ${pass} checks passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
