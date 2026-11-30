import { isPrivateHost } from "@/lib/hosts";
import { restartTunnel, startTunnel, tunnelInfo, tunnelLogs } from "@/lib/tunnel";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

const NO_STORE = { "Cache-Control": "no-store" };

/** 公网隧道状态：前端据此生成「任何人都能打开」的分享网址 */
export async function GET() {
  startTunnel(); // 幂等：instrumentation 未触发时的兜底
  return Response.json({ ...tunnelInfo(), logs: tunnelLogs() }, { headers: NO_STORE });
}

/** 重建隧道（会得到新的公网网址） */
export async function POST(req: Request) {
  // 只允许从本机 / 私有入口（沙箱预览）重建，防止公网访客把隧道地址换掉
  const host = (req.headers.get("x-forwarded-host") ?? req.headers.get("host") ?? "").split(",")[0].trim();
  if (!isPrivateHost(host)) return Response.json({ error: "仅主持人入口可重建隧道" }, { status: 403 });
  restartTunnel();
  return Response.json(tunnelInfo(), { headers: NO_STORE });
}
