import { isPrivateHost } from "./hosts";
import { tunnelInfo } from "./tunnel";

/** 请求所用的 origin（反向代理友好） */
export function originOf(req: Request): string {
  const h = req.headers;
  const first = (v: string) => v.split(",")[0].trim();
  const host = first(h.get("x-forwarded-host") ?? h.get("host") ?? new URL(req.url).host);
  const fwd = h.get("x-forwarded-proto");
  const proto = fwd ? first(fwd) : /^(localhost|127\.|0\.0\.0\.0|\[::1\])/.test(host) ? "http" : "https";
  return `${proto}://${host}`;
}

/**
 * 「别人也能打开」的公网 origin：
 * PUBLIC_BASE_URL → 自动隧道 → 请求本身已是公网域名。都没有则返回 null（调用方必须提示用户，不得输出私有地址）。
 */
export function publicBase(req?: Request): string | null {
  const t = tunnelInfo().base;
  if (t) return t;
  if (req) {
    const o = originOf(req);
    if (!isPrivateHost(new URL(o).host)) return o;
  }
  return null;
}
