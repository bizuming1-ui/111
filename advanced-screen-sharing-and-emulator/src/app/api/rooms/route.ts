import { createRoom } from "@/lib/rooms";
import { originOf } from "@/lib/origin";

export const dynamic = "force-dynamic";

export async function POST(req: Request) {
  const body = (await req.json().catch(() => ({}))) as { title?: string; mode?: string };
  const title = (body.title ?? "").toString().trim().slice(0, 60) || "我的屏幕";
  const mode = body.mode === "agent" ? "agent" : "browser";
  const { code, token } = await createRoom(title, mode);
  const origin = originOf(req);
  return Response.json({ code, token, title, mode, url: `${origin}/v/${code}` });
}
