import { DEFAULT_RELAY } from "./relay";

/** Your GitHub Pages address (user: bizuming1-ui, repo: 111). Used for the QR when the app is not itself served from a public host. */
export const DEFAULT_PUBLIC = "https://bizuming1-ui.github.io/111/";

export interface Settings {
  publicUrl: string;
  relayUrl: string;
  turnUrl: string;
  turnUser: string;
  turnCred: string;
}

const KEY = "pairlink.settings.v2";
export const DEFAULT_SETTINGS: Settings = { publicUrl: "", relayUrl: DEFAULT_RELAY, turnUrl: "", turnUser: "", turnCred: "" };

export function loadSettings(): Settings {
  try {
    return { ...DEFAULT_SETTINGS, ...(JSON.parse(localStorage.getItem(KEY) || "{}") as Partial<Settings>) };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

export function saveSettings(s: Settings) {
  try {
    localStorage.setItem(KEY, JSON.stringify(s));
  } catch {
    /* private mode */
  }
}

/** STUN for NAT discovery (Cloudflare/Google/Tencent so at least one is reachable from most networks) + optional TURN. */
export function iceServers(s: Settings): RTCIceServer[] {
  const list: RTCIceServer[] = [
    { urls: ["stun:stun.cloudflare.com:3478", "stun:stun.l.google.com:19302", "stun:stun.qq.com:3478"] },
  ];
  if (s.turnUrl.trim()) {
    list.push({ urls: s.turnUrl.split(",").map((u) => u.trim()).filter(Boolean), username: s.turnUser, credential: s.turnCred });
  }
  return list;
}

const PUBLIC_HOST = /(github\.io|pages\.dev|netlify\.app|vercel\.app|surge\.sh|gitlab\.io)$/i;

export interface PublicBase {
  url: string;
  /** true when this page itself is served from a host a phone can open */
  selfServed: boolean;
  source: "settings" | "self" | "fallback";
}

export function publicBase(s: Settings): PublicBase {
  const selfServed = PUBLIC_HOST.test(location.hostname);
  const norm = (u: string) => (u.endsWith("/") || u.includes("#") ? u : u + "/").split("#")[0];
  if (s.publicUrl.trim()) return { url: norm(s.publicUrl.trim()), selfServed, source: "settings" };
  if (selfServed) return { url: location.origin + location.pathname.replace(/[^/]*$/, ""), selfServed, source: "self" };
  return { url: DEFAULT_PUBLIC, selfServed, source: "fallback" };
}
