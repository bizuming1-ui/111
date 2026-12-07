// WebCrypto helpers. Everything here runs in the browser; the server only ever
// sees ciphertext produced with keys derived from the QR's URL fragment.
const te = new TextEncoder();
const td = new TextDecoder();

/** TS 5.9 distinguishes ArrayBuffer-backed views; WebCrypto wants BufferSource. */
export const bs = (u: Uint8Array) => u as unknown as BufferSource;
export const utf8 = (s: string) => te.encode(s);
export const fromUtf8 = (u: Uint8Array) => td.decode(u);

export function randomBytes(n: number): Uint8Array {
  return crypto.getRandomValues(new Uint8Array(n));
}

export function concat(...parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let o = 0;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
}

export function toB64url(u: Uint8Array): string {
  let s = "";
  for (let i = 0; i < u.length; i += 0x8000) s += String.fromCharCode(...u.subarray(i, i + 0x8000));
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function fromB64url(s: string): Uint8Array {
  const b = atob(s.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((s.length + 3) % 4));
  const out = new Uint8Array(b.length);
  for (let i = 0; i < b.length; i++) out[i] = b.charCodeAt(i);
  return out;
}

export const toHex = (u: Uint8Array) => Array.from(u, (b) => b.toString(16).padStart(2, "0")).join("");

export interface SignalKeys {
  sig: CryptoKey;
  auth: CryptoKey;
}

/** HKDF(secret) → AES-GCM key for signaling + HMAC key proving knowledge of the QR secret. */
export async function deriveSignalKeys(secret: Uint8Array): Promise<SignalKeys> {
  const base = await crypto.subtle.importKey("raw", bs(secret), "HKDF", false, ["deriveKey"]);
  const salt = bs(utf8("pairlink/v1"));
  const sig = await crypto.subtle.deriveKey(
    { name: "HKDF", hash: "SHA-256", salt, info: bs(utf8("signal")) },
    base,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"],
  );
  const auth = await crypto.subtle.deriveKey(
    { name: "HKDF", hash: "SHA-256", salt, info: bs(utf8("auth")) },
    base,
    { name: "HMAC", hash: "SHA-256", length: 256 },
    false,
    ["sign", "verify"],
  );
  return { sig, auth };
}

/** iv(12) | ciphertext+tag */
export async function aesSeal(key: CryptoKey, plain: Uint8Array, aad: Uint8Array): Promise<Uint8Array> {
  const iv = randomBytes(12);
  const ct = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: bs(iv), additionalData: bs(aad) }, key, bs(plain)));
  return concat(iv, ct);
}

export async function aesOpen(key: CryptoKey, data: Uint8Array, aad: Uint8Array): Promise<Uint8Array> {
  if (data.length < 12 + 16) throw new Error("密文过短");
  const pt = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv: bs(data.subarray(0, 12)), additionalData: bs(aad) },
    key,
    bs(data.subarray(12)),
  );
  return new Uint8Array(pt);
}

export async function sealJson(key: CryptoKey, obj: unknown, aad: string): Promise<string> {
  return toB64url(await aesSeal(key, utf8(JSON.stringify(obj)), utf8(aad)));
}

export async function openJson<T>(key: CryptoKey, data: string, aad: string): Promise<T> {
  return JSON.parse(fromUtf8(await aesOpen(key, fromB64url(data), utf8(aad)))) as T;
}

export interface Ecdh {
  priv: CryptoKey;
  pub: Uint8Array; // raw uncompressed P-256 point, 65 bytes
}

export async function genEcdh(): Promise<Ecdh> {
  const kp = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, false, ["deriveBits"]);
  const pub = new Uint8Array(await crypto.subtle.exportKey("raw", kp.publicKey));
  return { priv: kp.privateKey, pub };
}

/** ECDH(P-256) → HKDF(salt = QR secret, info = transcript of both public keys) → AES-256-GCM */
export async function deriveAppKey(
  priv: CryptoKey,
  peerPub: Uint8Array,
  secret: Uint8Array,
  hostPub: Uint8Array,
  guestPub: Uint8Array,
): Promise<CryptoKey> {
  const peer = await crypto.subtle.importKey("raw", bs(peerPub), { name: "ECDH", namedCurve: "P-256" }, false, []);
  const bits = await crypto.subtle.deriveBits({ name: "ECDH", public: peer }, priv, 256);
  const base = await crypto.subtle.importKey("raw", bits, "HKDF", false, ["deriveKey"]);
  return crypto.subtle.deriveKey(
    { name: "HKDF", hash: "SHA-256", salt: bs(secret), info: bs(concat(utf8("pairlink/v1/app"), hostPub, guestPub)) },
    base,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"],
  );
}

export async function helloMac(auth: CryptoKey, roleByte: number, pub: Uint8Array): Promise<Uint8Array> {
  return new Uint8Array(await crypto.subtle.sign("HMAC", auth, bs(concat(Uint8Array.of(roleByte), pub))));
}

export function verifyHelloMac(auth: CryptoKey, roleByte: number, pub: Uint8Array, mac: Uint8Array): Promise<boolean> {
  return crypto.subtle.verify("HMAC", auth, bs(mac), bs(concat(Uint8Array.of(roleByte), pub)));
}
