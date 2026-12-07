import { and, eq, gt } from "drizzle-orm";
import { db } from "@/db";
import { pairSessions } from "@/db/schema";
import { HANDSHAKE_TTL_MS, ensureSchema, fail, getSession, hashToken, isValidId, json, newToken } from "@/server/sessions";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

/**
 * Scanning the QR = claiming the session. The UPDATE ... WHERE status='waiting'
 * is atomic, so when several phones scan the same code exactly one wins.
 */
export async function POST(req: Request, ctx: { params: Promise<{ id: string }> }) {
  const { id } = await ctx.params;
  if (!isValidId(id)) return fail("not_found", 404);
  await ensureSchema();

  let label = "iPhone";
  try {
    const body = (await req.json()) as { label?: unknown };
    if (typeof body.label === "string") label = body.label.replace(/[\u0000-\u001f]/g, "").trim().slice(0, 40) || "iPhone";
  } catch {
    /* label is optional */
  }

  const now = new Date();
  const guestToken = newToken();
  const won = await db
    .update(pairSessions)
    .set({
      status: "claimed",
      guestTokenHash: hashToken(guestToken),
      guestLabel: label,
      claimedAt: now,
      expiresAt: new Date(now.getTime() + HANDSHAKE_TTL_MS),
    })
    .where(and(eq(pairSessions.id, id), eq(pairSessions.status, "waiting"), gt(pairSessions.expiresAt, now)))
    .returning({ id: pairSessions.id, expiresAt: pairSessions.expiresAt });

  if (won.length === 1) return json({ guestToken, expiresAt: won[0].expiresAt.toISOString() });

  const s = await getSession(id);
  if (!s) return fail("not_found", 404);
  if (s.status !== "waiting") return fail("already_claimed", 409);
  return fail("expired", 410);
}
