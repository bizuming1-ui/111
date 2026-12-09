/* ============================================================
 *  MineKaggle v14 "Helios"  -  helios.c   (C99, libm only)
 *  Kaggle-CPU twin of kernel() in v14/js/helios14.js.  This file is compiled TOGETHER with terrain.c (the v4 terrain stage that lives in the
 *  core `mc` as C_SOURCE): `#include "terrain.c"` gives us the static column_full() - the very function that generates the world - so the
 *  height-field the farm lights is the same terrain the browser meshes.
 *  Build:  gcc -O3 -march=native -ffp-contract=off -shared -fPIC helios.c -o libhelios.so -lm
 *  -ffp-contract=off matters: no fused multiply-add, so every double operation rounds exactly like JavaScript and
 *  kernel(JS) == hx_bake(C) byte for byte on identical tables (release gate: v14/tools/check_kernel.mjs + check_kernel.py).
 *  Layouts:  H  = G*G bytes, row-major  H[z*G + x],  G = N + 2P         out = N*N*2 bytes, (row z, col x) -> [r, g]
 * ============================================================ */
#include "terrain.c"

int hx_abi(void) { return 1; }

/* ground height (water level as floor) of the G x G grid, stride S blocks, rows [r0, r1)  - thread-safe, bands run in parallel */
void hx_heights(uint32_t seed, int X0, int Z0, int G, int S, uint8_t *H, int r0, int r1) {
  for (int gz = r0; gz < r1; gz++) for (int gx = 0; gx < G; gx++) {
    Col c; column_full(seed, X0 + gx * S, Z0 + gz * S, &c);
    int v = (uint8_t)c.ih; if (v < SEA) v = SEA;
    H[gz * G + gx] = (uint8_t)v;
  }
}

static inline int clampi(int v, int hi) { return v < 0 ? 0 : (v >= hi ? hi - 1 : v); }

/* sky openness (R) + soft sun visibility (G) for texel rows [r0, r1) */
void hx_bake(const uint8_t *H, int N, int S, int P, const double *dirs, int ND, int NS, double DS,
             const double *sun, int SD, int NT, double DT, uint8_t *out, int r0, int r1) {
  const int G = N + 2 * P;
  for (int j = r0; j < r1; j++) for (int i = 0; i < N; i++) {
    const int gx = i + P, gz = j + P, h0 = (int)H[gz * G + gx] + 1, v = (i & 1) | ((j & 1) << 1);
    double occ = 0.0; const double *db = dirs + (size_t)v * ND * 2;
    for (int d = 0; d < ND; d++) {
      const double dx = db[2 * d], dz = db[2 * d + 1]; double ms = 0.0;
      for (int k = 1; k <= NS; k++) {
        const double dist = k * DS;
        int x = clampi((int)floor(gx + (dx * dist) / S + 0.5), G), z = clampi((int)floor(gz + (dz * dist) / S + 0.5), G);
        const double sl = (double)((int)H[z * G + x] - h0) / dist; if (sl > ms) ms = sl;
      }
      occ += ms / sqrt(1.0 + ms * ms);
    }
    int r = (int)floor((1.0 - occ / ND) * 255.0 + 0.5); r = r < 0 ? 0 : (r > 255 ? 255 : r);
    int g = 255;
    if (SD > 0) {
      int cnt = 0; const double *sb = sun + (size_t)v * SD * 3;
      for (int s = 0; s < SD; s++) {
        const double ux = sb[3 * s], uz = sb[3 * s + 1], te = sb[3 * s + 2]; int vis = 1;
        for (int k = 1; k <= NT; k++) {
          const double dist = k * DT;
          int x = clampi((int)floor(gx + (ux * dist) / S + 0.5), G), z = clampi((int)floor(gz + (uz * dist) / S + 0.5), G);
          if ((double)H[z * G + x] > h0 + te * dist) { vis = 0; break; }
        }
        cnt += vis;
      }
      g = (int)floor(((double)cnt / SD) * 255.0 + 0.5); g = g < 0 ? 0 : (g > 255 ? 255 : g);
    }
    out[((size_t)j * N + i) * 2] = (uint8_t)r; out[((size_t)j * N + i) * 2 + 1] = (uint8_t)g;
  }
}
