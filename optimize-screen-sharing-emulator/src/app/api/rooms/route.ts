import { createRoom } from "@/lib/rooms";
import { originOf, publicBase } from "@/lib/origin";

export const dynamic = "force-dynamic";

export async function POST(req: Request) {
  const body = (await req.json().catch(() => ({}))) as { title?: string; mode?: string };
  const title = (body.title ?? "").toString().trim().slice(0, 60) || "我的屏幕";
  const mode = body.mode === "agent" ? "agent" : "browser";
  const { code, token } = await createRoom(title, mode);
  // 分享网址只会使用「任何人都能打开」的公网地址；暂无公网地址时 public=false，调用方须提示用户稍候
  const base = publicBase(req);
  return Response.json({
    code,
    token,
    title,
    mode,
    path: `/v/${code}`,
    url: `${base ?? originOf(req)}/v/${code}`,
    public: !!base,
  });
}
