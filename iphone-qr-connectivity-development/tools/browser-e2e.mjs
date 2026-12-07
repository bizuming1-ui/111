#!/usr/bin/env node
// Real-browser end-to-end test: two isolated Chromium contexts play "iPhone A"
// (shows the QR) and "iPhone B" (opens the scanned link). Covers WebRTC, key
// confirmation, SAS agreement, chat both ways, file transfer with SHA-256
// verification, and one-shot QR enforcement.
//
//   PLAYWRIGHT_PATH=/tmp/pw/node_modules/playwright node tools/browser-e2e.mjs http://127.0.0.1:3100
import { createHash, randomBytes } from "node:crypto";

const pw = await import(process.env.PLAYWRIGHT_PATH || "playwright");
const chromium = pw.chromium ?? pw.default.chromium;
const BASE = (process.argv[2] || "http://127.0.0.1:3000").replace(/\/$/, "");

let failed = 0;
const ok = (name, cond, extra = "") => {
  console.log(`${cond ? "  ✓" : "  ✗"} ${name} ${cond ? "" : extra}`);
  if (!cond) failed++;
};

const browser = await chromium.launch({ args: ["--disable-features=WebRtcHideLocalIpsWithMdns", "--no-sandbox"] });
const mk = async (perm = false) => {
  const ctx = await browser.newContext({
    viewport: { width: 390, height: 844 },
    userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1",
    permissions: perm ? ["clipboard-read", "clipboard-write"] : [],
  });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  return { ctx, page, errors };
};

try {
  const A = await mk(true);
  const B = await mk();

  console.log("A: create QR");
  await A.page.goto(BASE);
  await A.page.getByText("等待扫码").waitFor({ timeout: 20000 });
  ok("QR svg rendered", (await A.page.locator("svg[viewBox]").count()) > 0 && (await A.page.locator('[aria-label="配对二维码"] svg').count()) === 1);
  await A.page.getByRole("button", { name: "复制链接" }).click();
  const url = await A.page.evaluate(() => navigator.clipboard.readText());
  ok("join URL has id + #secret", /\/j\/[\w-]{22}#[\w-]{22}$/.test(url), url);
  console.log("   ", url.replace(/#.*/, "#<secret>"));

  console.log("B: scan (open link)");
  await B.page.goto(url);
  await Promise.all([
    A.page.getByText("已安全连接").waitFor({ timeout: 40000 }),
    B.page.getByText("已安全连接").waitFor({ timeout: 40000 }),
  ]);
  ok("both phones reached 'secure'", true);
  ok("B's address bar secret scrubbed", !B.page.url().includes("#"));

  const sasA = (await A.page.locator(".font-mono").first().innerText()).trim();
  const sasB = (await B.page.locator(".font-mono").first().innerText()).trim();
  ok(`SAS codes match (${sasA})`, /^\d{3} \d{3}$/.test(sasA) && sasA === sasB, `${sasA} vs ${sasB}`);
  const iconsA = await A.page.locator("p.text-2xl").first().innerText();
  const iconsB = await B.page.locator("p.text-2xl").first().innerText();
  ok(`SAS icons match (${iconsA.trim()})`, iconsA === iconsB && iconsA.trim().length > 0);
  ok("engine = Rust/WASM", (await A.page.getByText("Rust/WASM").count()) > 0 && (await B.page.getByText("Rust/WASM").count()) > 0);
  ok("peer labels show iPhone", (await A.page.getByText("iPhone · Safari").count()) > 0);

  console.log("chat");
  await A.page.getByPlaceholder("输入消息…").fill("你好，来自 A 👋");
  await A.page.getByRole("button", { name: "发送", exact: true }).click();
  await B.page.getByText("你好，来自 A 👋").waitFor({ timeout: 10000 });
  ok("A → B message delivered", true);
  await B.page.getByPlaceholder("输入消息…").fill("收到，我是 B ✅");
  await B.page.keyboard.press("Enter");
  await A.page.getByText("收到，我是 B ✅").waitFor({ timeout: 10000 });
  ok("B → A message delivered", true);

  console.log("file transfer (700 KB, both directions)");
  for (const [from, to, label] of [[A, B, "A→B"], [B, A, "B→A"]]) {
    const data = randomBytes(700 * 1024 + 123);
    const want = createHash("sha256").update(data).digest("hex");
    const name = `blob-${label.replace("→", "to")}.bin`;
    await from.page.locator('input[type="file"]').setInputFiles({ name, mimeType: "application/octet-stream", buffer: data });
    const link = to.page.locator(`a[download="${name}"]`);
    await link.waitFor({ timeout: 30000 });
    const got = await to.page.evaluate(async (sel) => {
      const href = document.querySelector(sel).href;
      const buf = await (await fetch(href)).arrayBuffer();
      const h = await crypto.subtle.digest("SHA-256", buf);
      return Array.from(new Uint8Array(h), (b) => b.toString(16).padStart(2, "0")).join("");
    }, `a[download="${name}"]`);
    ok(`${label} file arrives byte-exact`, got === want, `${got} != ${want}`);
  }
  await A.page.getByText(/局域网直连|NAT 穿透直连|TURN 中继/).first().waitFor({ timeout: 12000 }).catch(() => {});
  ok("route diagnostics shown", (await A.page.getByText(/局域网直连|NAT 穿透直连|TURN 中继/).count()) > 0);
  await A.page.waitForTimeout(3000);
  ok("RTT measured", (await A.page.getByText(/延迟 \d+ ms/).count()) > 0);

  console.log("one-shot QR");
  const C = await mk();
  await C.page.goto(url);
  await C.page.getByText("已经被另一台设备扫描过").waitFor({ timeout: 15000 });
  ok("third phone is rejected", true);

  console.log("disconnect");
  await A.page.getByRole("button", { name: "断开" }).click();
  await B.page.getByText(/对方已结束会话|对方已断开连接/).waitFor({ timeout: 15000 });
  ok("B notices A leaving", true);

  const errs = [...A.errors, ...B.errors, ...C.errors];
  ok("no uncaught page errors", errs.length === 0, errs.join("\n"));
} catch (e) {
  console.error("✗ exception:", e.message);
  failed++;
} finally {
  await browser.close();
}
console.log(failed ? `\nFAILED (${failed})` : "\nall browser e2e checks passed");
process.exit(failed ? 1 : 0);
