import { ACTION_TYPES, type ActionInput, type ActionType } from "./risk";
import { isLocalRequest } from "./util";

export interface Msg {
  role: "system" | "user" | "assistant";
  content: string;
}

const BASE = (process.env.DEEPSEEK_BASE_URL || "https://api.deepseek.com").replace(/\/$/, "");
export const DEFAULT_MODEL = process.env.DEEPSEEK_MODEL || "deepseek-flash";

export class DeepSeekError extends Error {
  constructor(
    message: string,
    public status: number
  ) {
    super(message);
  }
}

/**
 * 取 API Key：优先用浏览器随请求带来的（用户自己的 Key，不落盘）；
 * 服务器环境变量 DEEPSEEK_API_KEY 只在「请求直接来自本机」时使用，
 * 避免公网隧道地址被陌生人刷光你的额度（ALLOW_ENV_KEY_REMOTE=1 可显式放开）。
 */
export function resolveKey(req: Request): string | null {
  const k = (req.headers.get("x-deepseek-key") ?? "").trim();
  if (k && k.length >= 8 && k.length <= 200 && !/\s/.test(k)) return k;
  const env = process.env.DEEPSEEK_API_KEY;
  if (env && (isLocalRequest(req) || process.env.ALLOW_ENV_KEY_REMOTE === "1")) return env;
  return null;
}

export async function chat(opts: { apiKey: string; model?: string; messages: Msg[]; json?: boolean; thinking?: boolean; signal?: AbortSignal }): Promise<{ content: string; usage?: unknown }> {
  const model = (opts.model || DEFAULT_MODEL).slice(0, 60);
  const build = (extras: boolean) => {
    const body: Record<string, unknown> = { model, messages: opts.messages, stream: false, max_tokens: 6000 };
    if (extras) {
      body.thinking = { type: opts.thinking ? "enabled" : "disabled" };
      if (opts.thinking) body.reasoning_effort = "high";
      else body.temperature = 0.2;
      // 思考模式下不强制 json_object，改由 parsePlan 容错提取
      if (opts.json && !opts.thinking) body.response_format = { type: "json_object" };
    }
    return JSON.stringify(body);
  };
  const call = (extras: boolean) =>
    fetch(`${BASE}/chat/completions`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${opts.apiKey}` },
      body: build(extras),
      signal: opts.signal ? AbortSignal.any([opts.signal, AbortSignal.timeout(120_000)]) : AbortSignal.timeout(120_000),
    });
  let res = await call(true);
  if (res.status === 400 || res.status === 422) res = await call(false); // 旧模型名不认识 thinking 等新参数时降级重试
  if (!res.ok) {
    const t = await res.text().catch(() => "");
    const msg =
      res.status === 401
        ? "DeepSeek API Key 无效或已过期"
        : res.status === 402
          ? "DeepSeek 账户余额不足"
          : res.status === 429
            ? "DeepSeek 请求过于频繁，请稍后再试"
            : `DeepSeek 返回 ${res.status}：${t.slice(0, 200)}`;
    throw new DeepSeekError(msg, res.status);
  }
  const j = (await res.json()) as { choices?: { message?: { content?: string } }[]; usage?: unknown };
  return { content: j.choices?.[0]?.message?.content ?? "", usage: j.usage };
}

/* ------------------------------ 输出解析与整理 ------------------------------ */

/** 从模型输出里取出第一个完整的 JSON 对象（容忍围栏、前后废话） */
export function extractJson(raw: string): Record<string, unknown> | null {
  const t = raw.replace(/^\s*```(?:json)?\s*/i, "").replace(/\s*```\s*$/i, "").trim();
  try {
    const v = JSON.parse(t);
    if (v && typeof v === "object" && !Array.isArray(v)) return v as Record<string, unknown>;
  } catch {
    /* 继续用括号配平提取 */
  }
  const start = t.indexOf("{");
  if (start < 0) return null;
  let depth = 0;
  let inStr = false;
  let esc = false;
  for (let i = start; i < t.length; i++) {
    const c = t[i];
    if (inStr) {
      if (esc) esc = false;
      else if (c === "\\") esc = true;
      else if (c === '"') inStr = false;
    } else if (c === '"') inStr = true;
    else if (c === "{") depth++;
    else if (c === "}" && --depth === 0) {
      try {
        const v = JSON.parse(t.slice(start, i + 1));
        return v && typeof v === "object" ? (v as Record<string, unknown>) : null;
      } catch {
        return null;
      }
    }
  }
  return null;
}

export interface Plan {
  thought: string;
  say: string;
  actions: ActionInput[];
  done: boolean;
}

const str = (v: unknown, n: number) => (typeof v === "string" ? v.slice(0, n) : "");

export function parsePlan(raw: string): Plan | null {
  const j = extractJson(raw);
  if (!j) return null;
  const actions: ActionInput[] = [];
  const list = Array.isArray(j.actions) ? j.actions : [];
  for (const it of list.slice(0, 6)) {
    if (!it || typeof it !== "object") continue;
    const { type, args: nested, ...rest } = it as Record<string, unknown>;
    if (typeof type !== "string" || !(ACTION_TYPES as readonly string[]).includes(type)) continue;
    const args = nested && typeof nested === "object" && !Array.isArray(nested) ? (nested as Record<string, unknown>) : rest;
    actions.push({ type: type as ActionType, args: sanitizeArgs(args) });
  }
  return { thought: str(j.thought, 1500), say: str(j.say, 3000), actions, done: j.done === true || j.done === "true" };
}

/** 参数只允许原始类型，字符串限长，避免把巨型 / 嵌套数据塞进队列 */
export function sanitizeArgs(a: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(a).slice(0, 20)) {
    if (!/^[A-Za-z][A-Za-z0-9_]{0,30}$/.test(k)) continue;
    if (typeof v === "string") out[k] = v.slice(0, 60_000);
    else if (typeof v === "number" && Number.isFinite(v)) out[k] = v;
    else if (typeof v === "boolean") out[k] = v;
  }
  return out;
}

/** 控制上下文长度：保留首条用户目标 + 最近 N 条；较旧的观察结果压缩 */
export function trimHistory(msgs: Msg[], keep = 24): Msg[] {
  const clean = msgs.filter((m) => (m.role === "user" || m.role === "assistant") && typeof m.content === "string").map((m) => ({ role: m.role, content: m.content.slice(0, 30_000) }));
  if (clean.length <= keep) return clean;
  const head = clean.slice(0, 1);
  const tail = clean.slice(-(keep - 1));
  return [...head, ...tail].map((m, i, arr) => (m.role === "user" && i > 0 && i < arr.length - 6 && m.content.length > 1200 ? { ...m, content: m.content.slice(0, 1200) + "\n…（较早的观察已压缩）" } : m));
}
