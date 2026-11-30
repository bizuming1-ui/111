import { integer, pgTable, serial, text, timestamp, varchar } from "drizzle-orm/pg-core";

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
