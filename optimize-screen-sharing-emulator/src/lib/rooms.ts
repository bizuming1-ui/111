import { createHash, randomBytes } from "crypto";
import { eq } from "drizzle-orm";
import { db } from "@/db";
import { rooms } from "@/db/schema";
import { ensureLive, getLive, type LiveRoom } from "./hub";

export const hashToken = (t: string) => createHash("sha256").update(t).digest("hex");

const ALPHA = "abcdefghjkmnpqrstuvwxyz23456789";
export function newCode(): string {
  return Array.from(randomBytes(10), (b) => ALPHA[b % ALPHA.length]).join("");
}

export async function createRoom(title: string, mode: "browser" | "agent") {
  const token = randomBytes(24).toString("hex");
  for (let i = 0; i < 5; i++) {
    const code = newCode();
    try {
      await db.insert(rooms).values({ code, title, mode, hostTokenHash: hashToken(token) });
      ensureLive({ code, mode, title, tokenHash: hashToken(token) });
      return { code, token };
    } catch {
      /* 撞码重试 */
    }
  }
  throw new Error("无法生成房间号");
}

export async function findRoom(code: string) {
  if (!/^[a-z0-9]{6,24}$/.test(code)) return null;
  const [row] = await db.select().from(rooms).where(eq(rooms.code, code)).limit(1);
  return row ?? null;
}

/** 载入活跃房间：内存命中则不查库（长轮询每次都会走这里） */
export async function loadLive(code: string): Promise<LiveRoom | null> {
  const hot = getLive(code);
  if (hot) return hot.ended ? null : hot;
  const row = await findRoom(code);
  if (!row || row.endedAt) return null;
  return ensureLive({ code: row.code, mode: row.mode, title: row.title, tokenHash: row.hostTokenHash });
}

/** 校验主持人令牌 */
export async function authHost(code: string, token: string | null): Promise<LiveRoom | null> {
  if (!token) return null;
  const r = await loadLive(code);
  if (!r || r.tokenHash !== hashToken(token)) return null;
  return r;
}
