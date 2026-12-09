
let fnv = 2166136261 >>> 0;
for (let i = 0; i < 4096; i++) {
  const u = ((i * 7919) % 1000) / 1000, v = ((i * 104729) % 1000) / 1000;
  const q = Math.floor(mk9f(u, v, 4, 5, 17) * 1e6 + 0.5) >>> 0;
  for (let k = 0; k < 4; k++) { fnv ^= (q >>> (8 * k)) & 255; fnv = Math.imul(fnv, 16777619) >>> 0; }
}
console.log((fnv >>> 0).toString(16).padStart(8, "0"));
