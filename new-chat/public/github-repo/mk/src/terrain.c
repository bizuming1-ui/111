/* ============================================================
 *  MineKaggle v4  -  terrain.c   (C99, libm only)
 *  Stage 1 of the world pipeline.  Chunk-addressable: every voxel is a pure
 *  function of (seed, x, y, z) - it is bit-identical to gen.js (JavaScript).
 *  Build:  gcc -O2 -ffp-contract=off -shared -fPIC terrain.c -lm
 *  Chunk layout: idx = (lx*16 + lz)*NY + y
 * ============================================================ */
#include <stdint.h>
#include <math.h>
#include <string.h>
#include <stdlib.h>

enum {
  AIR=0, STONE=1, GRASS=2, DIRT=3, BEDROCK=6, WATER=7, SAND=9, GRAVEL=10,
  COAL_ORE=13, IRON_ORE=14, GOLD_ORE=15, DIAMOND_ORE=16, SNOW=17, ICE=18, LAVA=25, SANDSTONE=33
};
enum { B_OCEAN=0, B_BEACH=1, B_PLAINS=2, B_FOREST=3, B_DESERT=4, B_TUNDRA=5, B_MOUNTAIN=6, B_TAIGA=7 };
#define NY 64
#define SEA 22
#define CS 16

static inline uint32_t hash3(int x, int y, int z, uint32_t s) {
  uint32_t h = s ^ ((uint32_t)x * 374761393u) ^ ((uint32_t)y * 668265263u) ^ ((uint32_t)z * 2246822519u);
  h = (h ^ (h >> 13)) * 1274126177u;
  h ^= h >> 16;
  h = h * 2654435761u;
  h ^= h >> 15;
  return h;
}
static inline double rnd(uint32_t h) { return (double)(h & 0xFFFFFFu) / 16777216.0; }
static inline double fade(double t) { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }
static inline double lerp(double a, double b, double t) { return a + (b - a) * t; }
static inline double clamp01(double v) { return v < 0 ? 0 : (v > 1 ? 1 : v); }
static inline double smooth(double a, double b, double v) { double t = clamp01((v - a) / (b - a)); return t * t * (3 - 2 * t); }

static double noise2(double x, double z, uint32_t s) {
  int xi = (int)floor(x), zi = (int)floor(z);
  double xf = x - xi, zf = z - zi, u = fade(xf), v = fade(zf);
  double a = rnd(hash3(xi, 0, zi, s)), b = rnd(hash3(xi + 1, 0, zi, s));
  double c = rnd(hash3(xi, 0, zi + 1, s)), d = rnd(hash3(xi + 1, 0, zi + 1, s));
  return lerp(lerp(a, b, u), lerp(c, d, u), v);
}
static double noise3(double x, double y, double z, uint32_t s) {
  int xi = (int)floor(x), yi = (int)floor(y), zi = (int)floor(z);
  double xf = x - xi, yf = y - yi, zf = z - zi, u = fade(xf), v = fade(yf), w = fade(zf);
  double c000 = rnd(hash3(xi, yi, zi, s)),         c100 = rnd(hash3(xi + 1, yi, zi, s));
  double c010 = rnd(hash3(xi, yi + 1, zi, s)),     c110 = rnd(hash3(xi + 1, yi + 1, zi, s));
  double c001 = rnd(hash3(xi, yi, zi + 1, s)),     c101 = rnd(hash3(xi + 1, yi, zi + 1, s));
  double c011 = rnd(hash3(xi, yi + 1, zi + 1, s)), c111 = rnd(hash3(xi + 1, yi + 1, zi + 1, s));
  double x00 = lerp(c000, c100, u), x10 = lerp(c010, c110, u), x01 = lerp(c001, c101, u), x11 = lerp(c011, c111, u);
  return lerp(lerp(x00, x10, v), lerp(x01, x11, v), w);
}
static double fbm2(double x, double z, int oct, uint32_t s) {
  double sum = 0, amp = 1, norm = 0, f = 1;
  for (int i = 0; i < oct; i++) { sum += amp * noise2(x * f, z * f, s + (uint32_t)i * 101u); norm += amp; amp *= 0.5; f *= 2.0; }
  return sum / norm;
}
static double fbm3(double x, double y, double z, int oct, uint32_t s) {
  double sum = 0, amp = 1, norm = 0, f = 1;
  for (int i = 0; i < oct; i++) { sum += amp * noise3(x * f, y * f, z * f, s + (uint32_t)i * 131u); norm += amp; amp *= 0.5; f *= 2.0; }
  return sum / norm;
}

typedef struct { int ih, bio, top, fill, fdepth; double tempH, hills; } Col;

static void column_full(uint32_t seed, int x, int z, Col *o) {
  double fx = x, fz = z;
  double cont  = fbm2(fx * 0.011, fz * 0.011, 4, seed + 11u);
  double mount = fbm2(fx * 0.022 + 100.0, fz * 0.022 + 100.0, 4, seed + 23u);
  double hills = fbm2(fx * 0.045, fz * 0.045, 3, seed + 37u);
  double temp  = fbm2(fx * 0.017 + 500.0, fz * 0.017 + 500.0, 3, seed + 51u);
  double humid = fbm2(fx * 0.019 + 900.0, fz * 0.019 + 900.0, 3, seed + 67u);
  double t = (cont - 0.5) * 3.2;
  double h = SEA + 8.0 + t * 15.0 + (hills - 0.5) * 10.0;
  double mf = smooth(0.52, 0.72, mount) * smooth(0.42, 0.58, cont);
  h += mf * 30.0 * (0.55 + hills * 0.9);
  if (h > NY - 4) h = NY - 4;
  if (h < 4) h = 4;
  int ih = (int)h;
  double tempH = temp - (h > 40 ? (h - 40) * 0.012 : 0.0);
  int bio;
  if (ih < SEA - 1) bio = B_OCEAN;
  else if (ih <= SEA + 1) bio = B_BEACH;
  else if (ih >= SEA + 17) bio = B_MOUNTAIN;
  else if (tempH < 0.42) bio = humid > 0.5 ? B_TAIGA : B_TUNDRA;
  else if (tempH > 0.57 && humid < 0.50) bio = B_DESERT;
  else if (humid > 0.5) bio = B_FOREST;
  else bio = B_PLAINS;
  int top = DIRT, fill = DIRT, fdepth = 3;
  switch (bio) {
    case B_OCEAN: { double gn = noise2(fx * 0.08, fz * 0.08, seed + 77u); top = gn > 0.62 ? GRAVEL : SAND; fill = top == GRAVEL ? GRAVEL : SAND; fdepth = 3; break; }
    case B_BEACH: top = SAND; fill = SAND; fdepth = 3; break;
    case B_DESERT: top = SAND; fill = SANDSTONE; fdepth = 4; break;
    case B_TUNDRA: top = SNOW; fill = DIRT; fdepth = 3; break;
    case B_TAIGA: top = GRASS; fill = DIRT; fdepth = 3; break;
    case B_MOUNTAIN:
      if (ih >= 46 || tempH < 0.36) { top = SNOW; fill = STONE; fdepth = 0; }
      else if (noise2(fx * 0.12, fz * 0.12, seed + 79u) > 0.6) { top = GRAVEL; fill = STONE; fdepth = 0; }
      else if (ih < 38) { top = GRASS; fill = DIRT; fdepth = 2; }
      else { top = STONE; fill = STONE; fdepth = 0; }
      break;
    default: top = GRASS; fill = DIRT; fdepth = 3 + (int)(hills * 2); break;
  }
  o->ih = ih; o->bio = bio; o->top = top; o->fill = fill; o->fdepth = fdepth; o->tempH = tempH; o->hills = hills;
}

int abi_version(void) { return 4; }

/* terrain of one chunk: blocks[16*16*64], biomes[256], heights[256] */
void gen_chunk(uint32_t seed, int cx, int cz, uint8_t *blocks, uint8_t *biomes, uint8_t *heights) {
  memset(blocks, 0, CS * CS * NY);
  for (int lx = 0; lx < CS; lx++) for (int lz = 0; lz < CS; lz++) {
    int x = cx * CS + lx, z = cz * CS + lz; double fx = x, fz = z;
    Col c; column_full(seed, x, z, &c);
    int ih = c.ih, bio = c.bio, fdepth = c.fdepth; double tempH = c.tempH;
    biomes[lx * CS + lz] = (uint8_t)bio; heights[lx * CS + lz] = (uint8_t)ih;
    uint8_t *col = blocks + (lx * CS + lz) * NY;
    for (int y = 0; y < NY; y++) {
      uint8_t b = AIR;
      if (y == 0) b = BEDROCK;
      else if (y <= 2 && rnd(hash3(x, y, z, seed + 5u)) < (y == 1 ? 0.7 : 0.3)) b = BEDROCK;
      else if (y < ih) {
        int depth = ih - y;
        b = STONE;
        if (depth <= fdepth) b = (uint8_t)c.fill;
        if (b == STONE) {
          if (y <= 11 && noise3(fx * 0.23, y * 0.23, fz * 0.23, seed + 201u) > 0.968) b = DIAMOND_ORE;
          else if (y <= 18 && noise3(fx * 0.20, y * 0.20, fz * 0.20, seed + 211u) > 0.952) b = GOLD_ORE;
          else if (y <= 36 && noise3(fx * 0.19, y * 0.19, fz * 0.19, seed + 221u) > 0.93) b = IRON_ORE;
          else if (y <= 54 && noise3(fx * 0.17, y * 0.17, fz * 0.17, seed + 231u) > 0.905) b = COAL_ORE;
          else if (noise3(fx * 0.11, y * 0.11, fz * 0.11, seed + 241u) > 0.935) b = GRAVEL;
          else if (noise3(fx * 0.10, y * 0.10, fz * 0.10, seed + 251u) > 0.94) b = DIRT;
        }
        if (y >= 3 && y < ih - 2 && depth > fdepth) {
          double a = fbm3(fx * 0.040, y * 0.062, fz * 0.040, 2, seed + 301u);
          int carve = a > 0.69;
          if (!carve) {
            double p = noise3(fx * 0.028, y * 0.045, fz * 0.028, seed + 311u) - 0.5;
            double q = noise3(fx * 0.028, y * 0.045 + 50.0, fz * 0.028, seed + 317u) - 0.5;
            carve = (p * p + q * q) < 0.0007;
          }
          if (carve) b = (y <= 4) ? LAVA : AIR;
        }
      } else if (y == ih) b = (uint8_t)c.top;
      else if (y <= SEA) { b = WATER; if (y == SEA && bio == B_OCEAN && tempH < 0.30) b = ICE; }
      col[y] = b;
    }
    if (ih < SEA && col[ih] == GRASS) col[ih] = DIRT;
  }
}

/* region of ncx*ncz chunks, chunk-major: chunk (i,j) at offset (i*ncz + j)*16384 */
void gen_region(uint32_t seed, int cx0, int cz0, int ncx, int ncz, uint8_t *blocks, uint8_t *biomes, uint8_t *heights) {
  for (int i = 0; i < ncx; i++) for (int j = 0; j < ncz; j++) {
    size_t k = (size_t)i * ncz + j;
    gen_chunk(seed, cx0 + i, cz0 + j, blocks + k * (CS * CS * NY), biomes + k * (CS * CS), heights + k * (CS * CS));
  }
}

/* column map [x0,x0+w) x [z0,z0+h): 3 bytes per column (ih, biome, top) - row index x*h+z */
void gen_columns(uint32_t seed, int x0, int z0, int w, int h, uint8_t *out) {
  for (int i = 0; i < w; i++) for (int j = 0; j < h; j++) {
    Col c; column_full(seed, x0 + i, z0 + j, &c);
    uint8_t *o = out + ((size_t)i * h + j) * 3; o[0] = (uint8_t)c.ih; o[1] = (uint8_t)c.bio; o[2] = (uint8_t)c.top;
  }
}

/* deterministic spawn search: square rings, integer maths only (identical to findGlobalSpawn in JS) */
void find_spawn(uint32_t seed, int *ox, int *oz) {
  int bestx = 0, bestz = 0, have = 0, bs = 1000000000;
  for (int r = 0; r < 700; r += 6) {
    for (int i = -r; i <= r; i += 6) {
      int pts[4][2] = {{i, -r}, {i, r}, {-r, i}, {r, i}};
      for (int q = 0; q < 4; q++) {
        int x = pts[q][0], z = pts[q][1]; Col c; column_full(seed, x, z, &c);
        if (c.ih < SEA + 2 || c.ih > 40 || c.bio == B_OCEAN || c.bio == B_BEACH || c.bio == B_MOUNTAIN) continue;
        int ok = 1; static const int d4[4][2] = {{6, 0}, {-6, 0}, {0, 6}, {0, -6}};
        for (int k = 0; k < 4; k++) { Col e; column_full(seed, x + d4[k][0], z + d4[k][1], &e); if (e.ih < SEA + 1 || abs(e.ih - c.ih) > 4) ok = 0; }
        if (!ok) continue;
        int score = r + ((c.bio == B_PLAINS || c.bio == B_FOREST) ? 0 : 30);
        if (score < bs) { bs = score; bestx = x; bestz = z; have = 1; }
      }
    }
    if (have && r > bs + 30) break;
  }
  *ox = bestx; *oz = bestz;
}

/* FNV-1a over a byte buffer (integrity / parity checksums shared with JS) */
uint32_t fnv1a(const uint8_t *p, size_t n) { uint32_t h = 0x811C9DC5u; for (size_t i = 0; i < n; i++) { h ^= p[i]; h *= 16777619u; } return h; }
