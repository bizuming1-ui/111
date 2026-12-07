/** Frame types carried inside PairLink frames (see native/rust/src/lib.rs for the framing itself). */
export const T = {
  HELLO: 1, // plaintext: pub(65) | hmac(32) | utf8 label
  CHAT: 2, // AES-GCM(utf8 text)
  FMETA: 3, // AES-GCM(json {id,name,size,mime,chunks})
  FCHUNK: 4, // AES-GCM(u32be id | bytes)
  FEND: 5, // AES-GCM(json {id,sha256})
  PING: 6, // AES-GCM(f64 timestamp)
  PONG: 7, // AES-GCM(echo)
  BYE: 8, // AES-GCM(empty)
} as const;

export const CHUNK_SIZE = 16 * 1024;
export const MAX_FILE_BYTES = 100 * 1024 * 1024;
export const MAX_CHAT_CHARS = 4000;

/** 64 icons: each SAS byte (mod 64) selects one. */
export const SAS_ICONS = [
  "🦊", "🐼", "🐸", "🐙", "🦄", "🐳", "🦋", "🐝",
  "🐢", "🦉", "🐧", "🦁", "🐯", "🐨", "🐵", "🐰",
  "🍎", "🍋", "🍇", "🍉", "🍓", "🍒", "🥑", "🌽",
  "🍕", "🍩", "🍪", "🎈", "🎲", "🎸", "🎺", "🚀",
  "⚓", "🔑", "🔔", "💡", "📌", "🎁", "⭐", "🌙",
  "🌞", "🌈", "🔥", "🧊", "🌵", "🌻", "🍀", "🌊",
  "⛵", "🚲", "🏀", "⚽", "🎯", "🧩", "🔮", "🧲",
  "🪁", "🪐", "🛸", "🧭", "🗻", "🌋", "🎻", "🥁",
];

export function formatSasCode(code: number): string {
  const s = String(code).padStart(6, "0");
  return `${s.slice(0, 3)} ${s.slice(3)}`;
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export function deviceLabel(): string {
  if (typeof navigator === "undefined") return "设备";
  const ua = navigator.userAgent;
  const dev = /iPhone/.test(ua) ? "iPhone" : /iPad/.test(ua) ? "iPad" : /Android/.test(ua) ? "Android" : /Macintosh/.test(ua) ? "Mac" : /Windows/.test(ua) ? "Windows" : "设备";
  const br = /CriOS|Chrome\//.test(ua) ? "Chrome" : /FxiOS|Firefox\//.test(ua) ? "Firefox" : /EdgiOS|Edg\//.test(ua) ? "Edge" : /Safari\//.test(ua) ? "Safari" : "浏览器";
  return `${dev} · ${br}`;
}
