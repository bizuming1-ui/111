/** 反向代理友好的站点 origin：优先 x-forwarded-*，其次 Host 头 */
export function originOf(req: Request): string {
  const h = req.headers;
  const host = h.get("x-forwarded-host") ?? h.get("host") ?? new URL(req.url).host;
  const first = (v: string) => v.split(",")[0].trim();
  const proto = h.get("x-forwarded-proto") ? first(h.get("x-forwarded-proto")!) : /^(localhost|127\.|0\.0\.0\.0|\[::1\])/.test(host) ? "http" : "https";
  return `${proto}://${first(host)}`;
}
