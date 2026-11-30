import { readFileSync } from "fs";
import path from "path";

let cache: { text: string; at: number } | null = null;

/** 本机代理脚本（单一事实来源：agent/screenbeam-agent.ps1）。开发模式每 5 秒重读，生产缓存 */
export function agentScript(): string {
  const now = Date.now();
  if (cache && (process.env.NODE_ENV === "production" || now - cache.at < 5000)) return cache.text;
  const text = readFileSync(path.join(process.cwd(), "agent", "screenbeam-agent.ps1"), "utf8").replace(/^\uFEFF/, "").replace(/\r\n/g, "\n");
  cache = { text, at: now };
  return text;
}

const q = (s: string) => `'${s.replace(/'/g, "''")}'`;

/**
 * 两种复制方式：
 *  full      完整代码：整段（约 30 KB）粘贴到 pwsh，可以先通读再回车；不依赖再次下载
 *  oneLiner  一行命令：从服务器下载同一份脚本并运行（令牌在 URL 里，仅限你自己使用）
 * 脚本以 `& { param(...) ... } -Server .. -Code .. -Token ..` 的形式调用，粘贴进交互式 pwsh 也能正确绑定参数。
 */
export function buildCopyables(base: string, code: string, agentToken: string) {
  const args = `-Server ${q(base)} -Code ${q(code)} -Token ${q(agentToken)}`;
  const full = `& {\n${agentScript()}\n} ${args}\n`;
  const url = `${base}/api/control/${code}/agent.ps1?t=${agentToken}`;
  const oneLiner = `& ([scriptblock]::Create((Invoke-RestMethod ${q(url)}))) ${args}`;
  const python = `python agent/control.py --server ${q(base)} --code ${code} --token ${agentToken}`;
  return { full, oneLiner, python, bytes: Buffer.byteLength(full) };
}

/** 仅允许 http(s) 源，且不带路径 / 查询，避免被注入到脚本里的字符串出现意外内容 */
export function cleanBase(raw: string | null | undefined): string | null {
  if (!raw) return null;
  try {
    const u = new URL(raw.trim());
    if (u.protocol !== "http:" && u.protocol !== "https:") return null;
    return u.origin;
  } catch {
    return null;
  }
}
