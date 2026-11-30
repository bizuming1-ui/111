/**
 * 公网隧道管理器 —— 让「分享网址」任何人都能直接打开。
 *
 * 问题根因：沙箱 / 内网环境的默认地址（如 *.e2b.app）需要访问令牌，第三方一打开就是 403。
 * 方案：服务启动时自动建立一条无需登录的公网 HTTPS 隧道，分享网址一律使用隧道域名。
 *
 *   1) cloudflared quick tunnel（trycloudflare.com，首选）
 *   2) localhost.run（SSH 反向隧道，备用，仅需系统自带 ssh）
 *
 * 行为：自动下载二进制 → 解析公网网址 → 经公网回环自检 → 进程退出自动重连（含备用通道轮换）。
 * 可用环境变量：
 *   PUBLIC_BASE_URL   已有公网域名时直接指定（跳过隧道）
 *   TUNNEL=off        关闭隧道
 *   CLOUDFLARED_PATH  指定 cloudflared 路径
 */
import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";

export type TunnelStatus = "off" | "starting" | "ready" | "error";
export interface TunnelInfo {
  status: TunnelStatus;
  provider: string | null;
  url: string | null;
  verified: boolean;
  error: string | null;
  restarts: number;
  since: number | null;
}

interface Internal extends TunnelInfo {
  proc: ChildProcess | null;
  started: boolean;
  stopping: boolean;
  logs: string[];
  generation: number;
}

const g = globalThis as typeof globalThis & { __tunnel?: Internal };
const T: Internal =
  g.__tunnel ??
  (g.__tunnel = {
    status: "starting",
    provider: null,
    url: null,
    verified: false,
    error: null,
    restarts: 0,
    since: null,
    proc: null,
    started: false,
    stopping: false,
    logs: [],
    generation: 0,
  });

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const log = (m: string) => {
  const line = `[tunnel] ${m}`;
  console.log(line);
  T.logs.push(line);
  if (T.logs.length > 60) T.logs.shift();
};

export function envBase(): string | null {
  const v = process.env.PUBLIC_BASE_URL?.trim().replace(/\/+$/, "");
  return v && /^https?:\/\//.test(v) ? v : null;
}

export function tunnelInfo(): TunnelInfo & { base: string | null } {
  const { status, provider, url, verified, error, restarts, since } = T;
  const env = envBase();
  const base = env ?? (status === "ready" ? url : null);
  return {
    status: env ? "ready" : status,
    provider: env ? "env" : provider,
    url: env ?? url,
    verified: env ? true : verified,
    error,
    restarts,
    since,
    base,
  };
}

/* ------------------------------ cloudflared ------------------------------ */

function binWorks(cmd: string): boolean {
  try {
    return spawnSync(cmd, ["--version"], { timeout: 8000 }).status === 0;
  } catch {
    return false;
  }
}

async function ensureCloudflared(): Promise<string | null> {
  const fromEnv = process.env.CLOUDFLARED_PATH;
  if (fromEnv && binWorks(fromEnv)) return fromEnv;
  const local = path.join(/*turbopackIgnore: true*/ process.cwd(), ".tunnel", "cloudflared");
  if (fs.existsSync(local) && binWorks(local)) return local;
  if (binWorks("cloudflared")) return "cloudflared";
  if (os.platform() !== "linux") return null;

  const arch = ({ x64: "amd64", arm64: "arm64", arm: "arm" } as Record<string, string>)[os.arch()];
  if (!arch) return null;
  const file = `cloudflared-linux-${arch}`;
  const mirrors = [
    `https://github.com/cloudflare/cloudflared/releases/latest/download/${file}`,
    `https://ghfast.top/https://github.com/cloudflare/cloudflared/releases/latest/download/${file}`,
  ];
  for (const url of mirrors) {
    try {
      log(`下载 cloudflared：${url}`);
      const res = await fetch(url, { redirect: "follow", signal: AbortSignal.timeout(120_000) });
      if (!res.ok || !res.body) continue;
      fs.mkdirSync(path.dirname(local), { recursive: true });
      const tmp = local + ".part";
      await pipeline(Readable.fromWeb(res.body as never), fs.createWriteStream(tmp));
      fs.chmodSync(tmp, 0o755);
      fs.renameSync(tmp, local);
      if (binWorks(local)) return local;
    } catch (e) {
      log(`下载失败：${e instanceof Error ? e.message : String(e)}`);
    }
  }
  return null;
}

/* ------------------------------- providers ------------------------------- */

interface Spawned {
  proc: ChildProcess;
  /** 从输出中解析到公网网址时回调 */
  onUrl: (cb: (url: string) => void) => void;
}

function watch(proc: ChildProcess, re: RegExp): Spawned {
  let cb: ((u: string) => void) | null = null;
  let found: string | null = null;
  let buf = "";
  const feed = (d: Buffer) => {
    // 去掉 ANSI 颜色 / 二维码块，只保留有字母数字的文本行
    const s = d.toString().replace(/\x1b\[[0-9;?]*[a-zA-Z]/g, "");
    buf = (buf + s).slice(-4000);
    for (const line of s.split(/\r?\n/)) if (/[a-z0-9]/i.test(line)) T.logs.push(line.trim().slice(0, 300));
    if (T.logs.length > 60) T.logs.splice(0, T.logs.length - 60);
    if (found) return;
    const m = buf.match(re);
    if (m) {
      found = m[0];
      cb?.(found);
    }
  };
  proc.stdout?.on("data", feed);
  proc.stderr?.on("data", feed);
  return {
    proc,
    onUrl(c) {
      cb = c;
      if (found) c(found);
    },
  };
}

async function spawnCloudflared(port: number): Promise<Spawned | null> {
  const bin = await ensureCloudflared();
  if (!bin) {
    log("cloudflared 不可用");
    return null;
  }
  const proc = spawn(/*turbopackIgnore: true*/ bin, ["tunnel", "--no-autoupdate", "--protocol", "http2", "--url", `http://127.0.0.1:${port}`], {
    stdio: ["ignore", "pipe", "pipe"],
  });
  proc.on("error", (e) => log(`cloudflared 错误：${e.message}`));
  return watch(proc, /https:\/\/(?!api\.)[a-z0-9-]+\.trycloudflare\.com/);
}

async function spawnLocalhostRun(port: number): Promise<Spawned | null> {
  if (spawnSync("ssh", ["-V"]).error) return null;
  const proc = spawn(
    "ssh",
    [
      "-o", "StrictHostKeyChecking=no",
      "-o", "UserKnownHostsFile=/dev/null",
      "-o", "ServerAliveInterval=20",
      "-o", "ServerAliveCountMax=3",
      "-o", "ExitOnForwardFailure=yes",
      "-o", "BatchMode=yes",
      "-R", `80:127.0.0.1:${port}`,
      "nokey@localhost.run",
    ],
    { stdio: ["ignore", "pipe", "pipe"] }
  );
  proc.on("error", (e) => log(`ssh 错误：${e.message}`));
  return watch(proc, /https:\/\/[a-z0-9-]+(?:\.[a-z0-9-]+)*\.lhr\.life/);
}

const PROVIDERS: { name: string; start: (port: number) => Promise<Spawned | null> }[] = [
  { name: "cloudflared", start: spawnCloudflared },
  { name: "localhost.run", start: spawnLocalhostRun },
];

/* --------------------------------- 自检 ---------------------------------- */

async function reachable(url: string): Promise<boolean> {
  try {
    const r = await fetch(`${url}/api/health`, { cache: "no-store", signal: AbortSignal.timeout(6000) });
    if (!r.ok) return false;
    const j = (await r.json().catch(() => null)) as { ok?: boolean } | null;
    return j?.ok === true;
  } catch {
    return false;
  }
}

/* --------------------------------- 主循环 --------------------------------- */

async function runOnce(provider: (typeof PROVIDERS)[number], port: number, gen: number): Promise<"url-lost" | "never-up"> {
  T.status = "starting";
  T.provider = provider.name;
  T.url = null;
  T.verified = false;
  const sp = await provider.start(port);
  if (!sp) return "never-up";
  const proc = sp.proc;
  T.proc = proc;
  const exited = new Promise<void>((res) => {
    proc.once("exit", () => res());
    proc.once("error", () => res());
  });
  const url = await new Promise<string | null>((res) => {
    sp.onUrl(res);
    void exited.then(() => res(null));
    setTimeout(() => res(null), 60_000);
  });
  if (!url || gen !== T.generation) {
    proc.kill();
    await exited;
    return "never-up";
  }
  T.url = url;
  T.since = Date.now();
  log(`${provider.name} 已分配公网网址：${url}，正在自检…`);

  // 域名刚创建时 DNS / 边缘节点可能有几秒延迟：轮询自检，最多 60 秒
  const deadline = Date.now() + 60_000;
  let ok = false;
  while (Date.now() < deadline && gen === T.generation && proc.exitCode === null) {
    if (await reachable(url)) {
      ok = true;
      break;
    }
    await sleep(2000);
  }
  if (gen !== T.generation || proc.exitCode !== null) {
    proc.kill();
    await exited;
    return "url-lost";
  }
  T.verified = ok;
  T.status = "ready";
  T.error = ok ? null : "公网自检未通过（本机可能无法回环访问自身公网域名），网址已发布，请用手机 / 另一设备验证。";
  log(ok ? `公网自检通过：${url}` : `自检未通过，仍然发布：${url}`);

  // 运行期健康监测：曾经通过自检、之后连续 3 次失败则重建隧道
  let fails = 0;
  const hc = setInterval(async () => {
    if (!ok || proc.exitCode !== null) return;
    if (await reachable(url)) fails = 0;
    else if (++fails >= 3) {
      log("隧道连续 3 次健康检查失败，重建…");
      proc.kill();
    }
  }, 30_000);
  hc.unref?.();
  await exited;
  clearInterval(hc);
  return "url-lost";
}

async function loop(port: number, gen: number) {
  let backoff = 3000;
  let idx = 0;
  while (!T.stopping && gen === T.generation) {
    const provider = PROVIDERS[idx % PROVIDERS.length];
    const res = await runOnce(provider, port, gen);
    if (T.stopping || gen !== T.generation) return;
    if (res === "url-lost") {
      T.restarts++;
      log(`${provider.name} 已断开，重连中…`);
    } else {
      idx++; // 起不来：换备用通道
      T.error = `${provider.name} 启动失败，切换备用通道`;
      if (idx % PROVIDERS.length === 0) {
        T.status = "error";
        log(`所有通道都失败，${Math.round(backoff / 1000)} 秒后重试`);
        await sleep(backoff);
        backoff = Math.min(backoff * 2, 60_000);
      }
    }
    T.url = null;
    T.verified = false;
    if (T.status !== "error") T.status = "starting";
    await sleep(1000);
  }
}

export function startTunnel(): void {
  if (T.started) return;
  if (process.env.TUNNEL === "off" || envBase()) {
    T.status = envBase() ? "ready" : "off";
    return;
  }
  T.started = true;
  const port = Number(process.env.PORT) || 3000;
  const kill = () => {
    T.stopping = true;
    T.proc?.kill();
  };
  process.once("exit", kill);
  process.once("SIGTERM", () => {
    kill();
    process.exit(0);
  });
  process.once("SIGINT", () => {
    kill();
    process.exit(0);
  });
  log(`启动公网隧道，本地端口 ${port}`);
  void loop(port, T.generation).catch((e) => {
    T.status = "error";
    T.error = e instanceof Error ? e.message : String(e);
  });
}

/** 手动重建隧道（会得到一个新的公网网址） */
export function restartTunnel(): void {
  if (!T.started) return startTunnel();
  T.generation++;
  T.proc?.kill();
  T.url = null;
  T.verified = false;
  T.status = "starting";
  void loop(Number(process.env.PORT) || 3000, T.generation);
}

export function tunnelLogs(): string[] {
  return T.logs.slice(-30);
}
