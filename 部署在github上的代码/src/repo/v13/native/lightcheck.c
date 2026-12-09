/* lightcheck.c - v13 "Zenith" independent audit of the light kernel (C99).
 * Reads light_fixture.bin (a 3x3-chunk window shipped in the repo: block ids + the page's OPAQUE / LBLOCK / EMIT tables), solves sky light and
 * block light FROM SCRATCH with its own plain breadth-first flood (no code shared with perf13.js), and prints FNV-1a of both arrays:
 *       LIGHT sky=xxxxxxxx blk=yyyyyyyy
 * The Python loader requires this to equal the value the JS kernel produced at release time (manifest.json -> light.fnv).
 * layout: "MKL1", int32 nx, ny, nz, u8 OPAQUE[256], u8 LBLOCK[256], u8 EMIT[256], u8 blocks[nx*ny*nz] with idx = (x*nz + z)*ny + y.
 * build:  gcc -O2 -o lightcheck lightcheck.c        run: ./lightcheck light_fixture.bin                                                  */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

static uint32_t fnv(const uint8_t *a, size_t n) { uint32_t h = 0x811C9DC5u; for (size_t i = 0; i < n; i++) { h ^= a[i]; h *= 16777619u; } return h; }

int main(int argc, char **argv) {
  if (argc < 2) { fprintf(stderr, "usage: lightcheck fixture.bin\n"); return 2; }
  FILE *f = fopen(argv[1], "rb"); if (!f) { fprintf(stderr, "cannot open %s\n", argv[1]); return 2; }
  uint8_t head[16], OP[256], LB[256], EM[256];
  if (fread(head, 1, 16, f) != 16 || memcmp(head, "MKL1", 4)) { fprintf(stderr, "bad fixture\n"); return 2; }
  int32_t nx, ny, nz; memcpy(&nx, head + 4, 4); memcpy(&ny, head + 8, 4); memcpy(&nz, head + 12, 4);
  size_t N = (size_t)nx * ny * nz;
  uint8_t *blocks = malloc(N), *sky = calloc(N, 1), *blk = calloc(N, 1); int32_t *q = malloc(sizeof(int32_t) * N * 4); uint16_t *hm = malloc(sizeof(uint16_t) * nx * nz);
  if (fread(OP, 1, 256, f) != 256 || fread(LB, 1, 256, f) != 256 || fread(EM, 1, 256, f) != 256 || fread(blocks, 1, N, f) != N) { fprintf(stderr, "short fixture\n"); return 2; }
  fclose(f);
  for (int c = 0; c < nx * nz; c++) { int h = ny; while (h > 0 && !LB[blocks[(size_t)c * ny + h - 1]]) h--; hm[c] = (uint16_t)h; }
  /* ---- sky: open columns are 15; the flood then runs through everything that is not opaque */
  size_t qn = 0;
  for (int x = 0; x < nx; x++) for (int z = 0; z < nz; z++) { size_t c = (size_t)x * nz + z; for (int y = hm[c]; y < ny; y++) {
      sky[c * ny + y] = 15;
      /* game rule: open sky enters the voxels below a heightmap step only SIDEWAYS (never straight down through leaves), so only cells beside a taller column are seeds */
      int need = (x > 0 && hm[c - nz] > y) || (x < nx - 1 && hm[c + nz] > y) || (z > 0 && hm[c - 1] > y) || (z < nz - 1 && hm[c + 1] > y);
      if (need) q[qn++] = (int32_t)(c * ny + y);
    } }
  for (int pass = 0; pass < 2; pass++) {
    uint8_t *arr = pass ? blk : sky;
    if (pass) { qn = 0; for (size_t i = 0; i < N; i++) if (EM[blocks[i]]) { arr[i] = EM[blocks[i]]; q[qn++] = (int32_t)i; } }
    for (size_t qi = 0; qi < qn; qi++) {
      int32_t i = q[qi]; int L = arr[i]; if (L <= 1) continue;
      int y = i % ny, t = i / ny, z = t % nz, x = t / nz, nb[6], k = 0;
      nb[0] = x > 0 ? i - nz * ny : -1; nb[1] = x < nx - 1 ? i + nz * ny : -1; nb[2] = z > 0 ? i - ny : -1; nb[3] = z < nz - 1 ? i + ny : -1; nb[4] = y > 0 ? i - 1 : -1; nb[5] = y < ny - 1 ? i + 1 : -1;
      for (; k < 6; k++) { int n = nb[k]; if (n >= 0 && arr[n] < L - 1 && !OP[blocks[n]]) { arr[n] = (uint8_t)(L - 1); if (qn < N * 4) q[qn++] = n; } }
    }
  }
  printf("LIGHT sky=%08x blk=%08x\n", fnv(sky, N), fnv(blk, N));
  return 0;
}
