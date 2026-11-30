import { createHash, timingSafeEqual } from "crypto";

export const sha = (t: string) => createHash("sha256").update(t).digest("hex");

export function safeEq(a: string, b: string): boolean {
  const x = Buffer.from(a);
  const y = Buffer.from(b);
  return x.length === y.length && timingSafeEqual(x, y);
}

/** 进程内滑动窗口限流（防止公网隧道上被人刷接口 / 刷你的 DeepSeek 额度） */
const g = globalThis as typeof globalThis & { __ctlRate?: Map<string, number[]> };
const hits: Map<string, number[]> = g.__ctlRate ?? (g.__ctlRate = new Map());

export function rateLimit(key: string, max: number, windowMs: number): boolean {
  const now = Date.now();
  const arr = (hits.get(key) ?? []).filter((t) => now - t < windowMs);
  if (arr.length >= max) {
    hits.set(key, arr);
    return false;
  }
  arr.push(now);
  hits.set(key, arr);
  if (hits.size > 5000) for (const [k, v] of hits) if (!v.length || now - v[v.length - 1] > windowMs) hits.delete(k);
  return true;
}

export function clientKey(req: Request): string {
  const h = req.headers;
  return (h.get("cf-connecting-ip") ?? h.get("x-forwarded-for") ?? h.get("x-real-ip") ?? "local").split(",")[0].trim();
}

/** 请求是否直接来自本机浏览器（没有经过任何反向代理 / 隧道） */
export function isLocalRequest(req: Request): boolean {
  const h = req.headers;
  if (h.get("x-forwarded-for") || h.get("x-forwarded-host") || h.get("cf-connecting-ip") || h.get("x-real-ip")) return false;
  const host = (h.get("host") ?? "").replace(/:\d+$/, "");
  return host === "localhost" || host === "127.0.0.1" || host === "[::1]";
}

export function jsonError(message: string, status: number, extra?: Record<string, unknown>) {
  return Response.json({ error: message, ...extra }, { status, headers: { "Cache-Control": "no-store" } });
}
