import { and, asc, eq, gt, ne, sql } from "drizzle-orm";
import { db } from "@/db";
import { pairSessions, pairSignals } from "@/db/schema";
import {
  MAX_PAYLOAD_CHARS,
  MAX_SIGNALS,
  effectiveStatus,
  ensureSchema,
  fail,
  getSession,
  isValidId,
  json,
  roleFor,
  sleep,
} from "@/server/sessions";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

/**
 * Long-poll for the *other* side's signaling messages.
 * Returns immediately when there are new messages or the session status differs
 * from `st`; otherwise holds the request for up to `wait` ms.
 */
export async function GET(req: Request, ctx: { params: Promise<{ id: string }> }) {
  const { id } = await ctx.params;
  if (!isValidId(id)) return fail("not_found", 404);
  await ensureSchema();

  const url = new URL(req.url);
  const after = Math.max(0, Number(url.searchParams.get("after")) || 0);
  const wait = Math.min(15_000, Math.max(0, Number(url.searchParams.get("wait")) || 0));
  const known = url.searchParams.get("st");
  const deadline = Date.now() + wait;

  for (;;) {
    const s = await getSession(id);
    if (!s) return fail("not_found", 404);
    const role = roleFor(s, req);
    if (!role) return fail("forbidden", 403);

    const status = effectiveStatus(s);
    const rows = await db
      .select({ id: pairSignals.id, sender: pairSignals.sender, kind: pairSignals.kind, payload: pairSignals.payload })
      .from(pairSignals)
      .where(and(eq(pairSignals.sessionId, id), gt(pairSignals.id, after), ne(pairSignals.sender, role)))
      .orderBy(asc(pairSignals.id))
      .limit(100);

    if (rows.length > 0 || status !== known || Date.now() >= deadline || req.signal.aborted) {
      return json({ status, role, guestLabel: s.guestLabel, expiresAt: s.expiresAt.toISOString(), signals: rows });
    }
    await sleep(300);
  }
}

const KINDS = new Set(["offer", "answer", "ice", "bye", "connected"]);

export async function POST(req: Request, ctx: { params: Promise<{ id: string }> }) {
  const { id } = await ctx.params;
  if (!isValidId(id)) return fail("not_found", 404);
  await ensureSchema();

  const s = await getSession(id);
  if (!s) return fail("not_found", 404);
  const role = roleFor(s, req);
  if (!role) return fail("forbidden", 403);

  let body: { kind?: unknown; payload?: unknown };
  try {
    body = (await req.json()) as typeof body;
  } catch {
    return fail("bad_json", 400);
  }
  const kind = typeof body.kind === "string" ? body.kind : "";
  const payload = typeof body.payload === "string" ? body.payload : "";
  if (!KINDS.has(kind)) return fail("bad_kind", 400);
  if (payload.length > MAX_PAYLOAD_CHARS) return fail("too_large", 413);

  if (kind === "bye" || kind === "connected") {
    // terminal transitions: wipe the relayed material, keep only the status row
    await db
      .update(pairSessions)
      .set(kind === "connected" ? { status: "connected", connectedAt: new Date() } : { status: "closed" })
      .where(eq(pairSessions.id, id));
    await db.delete(pairSignals).where(eq(pairSignals.sessionId, id));
    return json({ ok: true });
  }

  if ((kind === "offer" && role !== "host") || (kind === "answer" && role !== "guest")) return fail("wrong_role", 403);
  if (effectiveStatus(s) !== "claimed") return fail("bad_state", 409);

  // atomic per-session cap
  const bumped = await db
    .update(pairSessions)
    .set({ signalCount: sql`${pairSessions.signalCount} + 1` })
    .where(and(eq(pairSessions.id, id), sql`${pairSessions.signalCount} < ${MAX_SIGNALS}`))
    .returning({ n: pairSessions.signalCount });
  if (bumped.length === 0) return fail("rate_limited", 429);

  const [row] = await db.insert(pairSignals).values({ sessionId: id, sender: role, kind, payload }).returning({ id: pairSignals.id });
  return json({ ok: true, id: row.id });
}
