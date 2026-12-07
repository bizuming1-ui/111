import { createHash, randomBytes, timingSafeEqual } from "node:crypto";
import { eq, sql } from "drizzle-orm";
import { db } from "@/db";
import { pairSessions } from "@/db/schema";

export const WAIT_TTL_MS = 5 * 60_000; // QR lifetime until someone scans it
export const HANDSHAKE_TTL_MS = 2 * 60_000; // time allowed to finish WebRTC after the scan
export const MAX_SIGNALS = 300;
export const MAX_PAYLOAD_CHARS = 24_000;

export type Role = "host" | "guest";
export type SessionRow = typeof pairSessions.$inferSelect;

let schemaReady: Promise<void> | null = null;

/** Idempotent DDL so the app also boots on a database that never ran drizzle-kit push. */
export function ensureSchema(): Promise<void> {
  schemaReady ??= (async () => {
    await db.execute(sql`create table if not exists pair_sessions (
      id text primary key,
      host_token_hash text not null,
      guest_token_hash text,
      guest_label text,
      status text not null default 'waiting',
      signal_count integer not null default 0,
      created_at timestamptz not null default now(),
      expires_at timestamptz not null,
      claimed_at timestamptz,
      connected_at timestamptz
    )`);
    await db.execute(sql`create table if not exists pair_signals (
      id serial primary key,
      session_id text not null references pair_sessions(id) on delete cascade,
      sender text not null,
      kind text not null,
      payload text not null,
      created_at timestamptz not null default now()
    )`);
    await db.execute(sql`create index if not exists pair_signals_session_idx on pair_signals (session_id, id)`);
  })().catch((err) => {
    schemaReady = null;
    throw err;
  });
  return schemaReady;
}

export const newId = () => randomBytes(16).toString("base64url");
export const newToken = () => randomBytes(24).toString("base64url");
export const hashToken = (t: string) => createHash("sha256").update(t).digest("hex");
export const isValidId = (id: string) => /^[A-Za-z0-9_-]{16,32}$/.test(id);

function safeEqualHex(a: string, b: string): boolean {
  const x = Buffer.from(a);
  const y = Buffer.from(b);
  return x.length === y.length && timingSafeEqual(x, y);
}

export function json(data: unknown, status = 200): Response {
  return Response.json(data, { status, headers: { "Cache-Control": "no-store" } });
}

export const fail = (error: string, status: number) => json({ error }, status);

export async function getSession(id: string): Promise<SessionRow | null> {
  const rows = await db.select().from(pairSessions).where(eq(pairSessions.id, id)).limit(1);
  return rows[0] ?? null;
}

/** Resolves the caller's role from the bearer token header; null if not a participant. */
export function roleFor(session: SessionRow, req: Request): Role | null {
  const token = req.headers.get("x-pl-token");
  if (!token || token.length > 80) return null;
  const h = hashToken(token);
  if (safeEqualHex(h, session.hostTokenHash)) return "host";
  if (session.guestTokenHash && safeEqualHex(h, session.guestTokenHash)) return "guest";
  return null;
}

/** status as seen by clients: pending sessions past their deadline read as "expired" */
export function effectiveStatus(s: SessionRow, now = new Date()): string {
  if ((s.status === "waiting" || s.status === "claimed") && s.expiresAt.getTime() < now.getTime()) return "expired";
  return s.status;
}

export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
