export class ApiError extends Error {
  constructor(
    public code: string,
    public status: number,
  ) {
    super(code);
  }
}

export interface IceConfig {
  iceServers: RTCIceServer[];
  relay: boolean;
}

export interface SignalRow {
  id: number;
  sender: "host" | "guest";
  kind: "offer" | "answer" | "ice" | "bye";
  payload: string;
}

export interface SignalsResponse {
  status: string;
  role: "host" | "guest";
  guestLabel: string | null;
  expiresAt: string;
  signals: SignalRow[];
}

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, { cache: "no-store", ...init });
  const data = (await res.json().catch(() => ({}))) as Record<string, unknown>;
  if (!res.ok) throw new ApiError(typeof data.error === "string" ? data.error : `http_${res.status}`, res.status);
  return data as T;
}

const authed = (token: string, extra?: RequestInit): RequestInit => ({
  ...extra,
  headers: { "content-type": "application/json", "x-pl-token": token },
});

export const api = {
  ice: () => call<IceConfig>("/api/ice"),
  createSession: () => call<{ id: string; hostToken: string; expiresAt: string; ttlMs: number }>("/api/sessions", { method: "POST" }),
  claim: (id: string, label: string) =>
    call<{ guestToken: string; expiresAt: string }>(`/api/sessions/${id}/claim`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ label }),
    }),
  signals: (id: string, token: string, after: number, st: string | undefined, waitMs: number, signal: AbortSignal) =>
    call<SignalsResponse>(
      `/api/sessions/${id}/signals?after=${after}&wait=${waitMs}${st ? `&st=${encodeURIComponent(st)}` : ""}`,
      { ...authed(token), signal },
    ),
  postSignal: (id: string, token: string, kind: string, payload: string, keepalive = false) =>
    call<{ ok: boolean }>(`/api/sessions/${id}/signals`, {
      ...authed(token, { method: "POST", body: JSON.stringify({ kind, payload }), keepalive }),
    }),
};

export function describeError(e: unknown): string {
  if (e instanceof ApiError) {
    switch (e.code) {
      case "not_found":
        return "二维码无效，或会话已被清理。请让对方重新生成二维码。";
      case "already_claimed":
        return "这个二维码已经被另一台设备扫描过了（二维码只能使用一次）。";
      case "expired":
        return "二维码已过期。请让对方刷新二维码后重新扫描。";
      case "rate_limited":
        return "请求过于频繁，请稍后再试。";
      case "forbidden":
        return "没有权限访问该会话。";
      default:
        return `服务器返回错误（${e.code}）`;
    }
  }
  if (e instanceof Error) return e.message;
  return "未知错误";
}
