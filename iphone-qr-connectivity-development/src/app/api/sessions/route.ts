import { and, eq, gt, lt, sql } from "drizzle-orm";
import { db } from "@/db";
import { pairSessions } from "@/db/schema";
import { WAIT_TTL_MS, ensureSchema, fail, hashToken, json, newId, newToken } from "@/server/sessions";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

/** Create a pairing session; the browser embeds the returned id plus its own secret in the QR. */
export async function POST() {
  await ensureSchema();

  // housekeeping: drop sessions (and, via cascade, their signals) older than an hour
  await db.delete(pairSessions).where(lt(pairSessions.createdAt, sql`now() - interval '1 hour'`));

  // coarse abuse guard
  const recent = await db
    .select({ n: sql<number>`count(*)::int` })
    .from(pairSessions)
    .where(and(eq(pairSessions.status, "waiting"), gt(pairSessions.createdAt, sql`now() - interval '1 minute'`)));
  if ((recent[0]?.n ?? 0) > 600) return fail("rate_limited", 429);

  const id = newId();
  const hostToken = newToken();
  const expiresAt = new Date(Date.now() + WAIT_TTL_MS);
  await db.insert(pairSessions).values({ id, hostTokenHash: hashToken(hostToken), status: "waiting", expiresAt });
  return json({ id, hostToken, expiresAt: expiresAt.toISOString(), ttlMs: WAIT_TTL_MS });
}
