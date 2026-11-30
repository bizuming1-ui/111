import { index, integer, pgTable, serial, text, timestamp, varchar } from "drizzle-orm/pg-core";

/** 共享房间：房间号即分享链接中的 code */
export const rooms = pgTable("rooms", {
  id: serial("id").primaryKey(),
  code: varchar("code", { length: 24 }).notNull().unique(),
  title: text("title").notNull().default("我的屏幕"),
  /** browser = 浏览器 WebRTC 采集；agent = 原生采集代理 (Python/C/C++) 推流 */
  mode: varchar("mode", { length: 16 }).notNull().default("browser"),
  hostTokenHash: text("host_token_hash").notNull(),
  createdAt: timestamp("created_at").notNull().defaultNow(),
  endedAt: timestamp("ended_at"),
  peakViewers: integer("peak_viewers").notNull().default(0),
  totalViewers: integer("total_viewers").notNull().default(0),
});

export type Room = typeof rooms.$inferSelect;

/** AI 控制会话：与共享房间同号（code），控制端令牌只存哈希；代理令牌复用房间主持人令牌 */
export const controlSessions = pgTable("control_sessions", {
  id: serial("id").primaryKey(),
  code: varchar("code", { length: 24 }).notNull().unique(),
  controllerTokenHash: text("controller_token_hash").notNull(),
  agentInfo: text("agent_info"),
  createdAt: timestamp("created_at").notNull().defaultNow(),
  agentLastSeenAt: timestamp("agent_last_seen_at"),
  endedAt: timestamp("ended_at"),
  actionCount: integer("action_count").notNull().default(0),
});

/** 控制审计日志：每个下发给本机的动作都会留痕（含风险等级、审批结果、输出摘要） */
export const controlActions = pgTable(
  "control_actions",
  {
    id: serial("id").primaryKey(),
    sessionCode: varchar("session_code", { length: 24 }).notNull(),
    seq: integer("seq").notNull(),
    type: varchar("type", { length: 24 }).notNull(),
    summary: text("summary").notNull(),
    risk: varchar("risk", { length: 8 }).notNull(),
    status: varchar("status", { length: 12 }).notNull(),
    result: text("result"),
    durationMs: integer("duration_ms"),
    createdAt: timestamp("created_at").notNull().defaultNow(),
    finishedAt: timestamp("finished_at"),
  },
  (t) => [index("control_actions_session_idx").on(t.sessionCode, t.seq)]
);
