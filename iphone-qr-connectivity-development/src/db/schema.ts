import { index, integer, pgTable, serial, text, timestamp } from "drizzle-orm/pg-core";

/**
 * One row per QR pairing. The server never learns the pairing secret (it lives
 * only in the QR's URL fragment) – it relays ciphertext and enforces that a QR
 * can be claimed by exactly one device.
 */
export const pairSessions = pgTable("pair_sessions", {
  id: text("id").primaryKey(),
  hostTokenHash: text("host_token_hash").notNull(),
  guestTokenHash: text("guest_token_hash"),
  guestLabel: text("guest_label"),
  /** waiting → claimed → connected | closed */
  status: text("status").notNull().default("waiting"),
  signalCount: integer("signal_count").notNull().default(0),
  createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
  expiresAt: timestamp("expires_at", { withTimezone: true }).notNull(),
  claimedAt: timestamp("claimed_at", { withTimezone: true }),
  connectedAt: timestamp("connected_at", { withTimezone: true }),
});

export const pairSignals = pgTable(
  "pair_signals",
  {
    id: serial("id").primaryKey(),
    sessionId: text("session_id")
      .notNull()
      .references(() => pairSessions.id, { onDelete: "cascade" }),
    sender: text("sender").notNull(),
    kind: text("kind").notNull(),
    /** AES-GCM ciphertext (base64url) – opaque to the server */
    payload: text("payload").notNull(),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [index("pair_signals_session_idx").on(t.sessionId, t.id)],
);
