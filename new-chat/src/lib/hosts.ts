/**
 * 判断一个主机名是否「只有本机 / 沙箱主人能访问」。
 * 例如 E2B 沙箱域名 3000-xxxx.e2b.app 默认要求 e2b-traffic-access-token 请求头，
 * 任何第三方打开都会得到 403 MISSING TRAFFIC ACCESS TOKEN —— 这类地址绝不能当作分享网址。
 */
export function isPrivateHost(hostWithPort: string): boolean {
  const h = hostWithPort.toLowerCase().replace(/:\d+$/, "").replace(/^\[|\]$/g, "");
  if (!h) return true;
  if (h === "localhost" || h.endsWith(".localhost") || h === "::1" || h === "0.0.0.0") return true;
  if (/^127\./.test(h) || /^10\./.test(h) || /^192\.168\./.test(h) || /^169\.254\./.test(h)) return true;
  if (/^172\.(1[6-9]|2\d|3[01])\./.test(h)) return true;
  if (/\.(e2b\.app|e2b\.dev|internal|local|lan)$/.test(h)) return true;
  return false;
}
