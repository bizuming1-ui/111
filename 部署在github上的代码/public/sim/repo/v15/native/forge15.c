/* ======================================================================================================================
 *  MineKaggle v15 "Meridian"  -  forge15.c  (v14 forge.c, same bytes, ~3x faster per pass)   (C99 + pthreads, no libm: INTEGER-ONLY, so Rust (forge.rs) must give the same bytes)
 *
 *  Bakes the terrain light of the pre-baked window into one RGBA atlas that the page samples in its world shader:
 *      tile 0..2   horizon slope towards 12 sun azimuths (30 deg apart)   -> long-range mountain shadows beyond the shadow map
 *      tile 3      R = ground height*4   G = sky visibility (horizon-based AO, Monte-Carlo, refined pass by pass)
 *                  B = convexity / cavity   A = 255
 *  Input is the padded column map of the v11 core (w x w x 3 bytes: [ground height, biome, top block], index (x*w + z)*3).
 *
 *  Commands (key=value arguments):
 *    forge bake     cols= out= w= pad= size= [threads= passes= minpasses= seconds= target= state=]
 *    forge daemon   cols= w= pad= size= state= [threads= target= seconds=]   keep-warm refinement loop (SIGTERM = save + exit)
 *    forge selftest                                                          FNV-1a of a built-in fixture (the Rust twin must print the same)
 *
 *  Every pass adds 8 stratified, hash-jittered azimuths per texel to the sky-visibility accumulator, so more passes = a smoother, more
 *  exact ambient occlusion.  The accumulator is persisted (state=) and re-used by the next run with the same terrain.
 *  Build:  gcc -O3 -march=native -pthread -o forge forge.c
 * ====================================================================================================================== */
#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
#include <time.h>
#include <signal.h>
#include <unistd.h>

#define NSUN 12
#define NDIR 1024
#define AODIRS 8
#define RADIUS 144
#define AO_R 64
#define SEA 22
#define MAXSTEP 96
#define SLOPE_LO (-512)
#define SLOPE_HI 4096
#define ROT_C 1073721611LL
#define ROT_S 6588356LL

static int32_t DX[NDIR], DZ[NDIR];
static int DIST[MAXSTEP], NSTEP, NAO;
static int16_t OFX[NDIR][MAXSTEP], OFZ[NDIR][MAXSTEP];   /* v15: per-direction sample offsets, (dx*d)>>16 computed once */
static int32_t *OFL;                                      /* v15: the same offsets folded into one linear index (ox*w+oz), built per window width */
static uint32_t INV[MAXSTEP + 160];                       /* v15: exact reciprocals: trunc(n/d) == (|n|*INV[d])>>26 for |n| <= 255*1024, 1 <= d <= 144 */
static int32_t FALL[MAXSTEP];                             /* v15: AO falloff AO_R^2 - d^2 per step */
static uint16_t SIN256[8193];

static uint32_t isqrt64(uint64_t v) {
  uint64_t r = 0, b = 1ULL << 62;
  while (b > v) b >>= 2;
  while (b) { if (v >= r + b) { v -= r + b; r = (r >> 1) + b; } else r >>= 1; b >>= 2; }
  return (uint32_t)r;
}

static void init_tables(void) {
  int64_t x = 1LL << 30, z = 0;
  for (int i = 0; i < NDIR; i++) {
    DX[i] = (int32_t)((x + 8192) >> 14); DZ[i] = (int32_t)((z + 8192) >> 14);
    int64_t nx = (x * ROT_C - z * ROT_S) >> 30, nz = (x * ROT_S + z * ROT_C) >> 30; x = nx; z = nz;
  }
  int d = 1; NSTEP = 0;
  while (d <= RADIUS && NSTEP < MAXSTEP) { DIST[NSTEP++] = d; int nd = d * 17 / 16; d = nd > d ? nd : d + 1; }
  NAO = 0; for (int k = 0; k < NSTEP; k++) { if (DIST[k] < AO_R) NAO = k + 1; FALL[k] = AO_R * AO_R - DIST[k] * DIST[k]; }
  for (int q = 0; q < NDIR; q++) for (int k = 0; k < NSTEP; k++) { OFX[q][k] = (int16_t)(((int64_t)DX[q] * DIST[k]) >> 16); OFZ[q][k] = (int16_t)(((int64_t)DZ[q] * DIST[k]) >> 16); }
  for (int q = 1; q < MAXSTEP + 160; q++) INV[q] = (uint32_t)((1ULL << 26) / (uint64_t)q) + 1u;
  for (int s = 0; s <= 8192; s++) {      /* 256 * sin(atan(s / 1024)) */
    uint64_t s2 = (uint64_t)s * (uint64_t)s;
    SIN256[s] = (uint16_t)isqrt64((s2 << 16) / (1048576ULL + s2));
  }
}

static inline uint32_t hmix(uint32_t p, uint32_t x, uint32_t z) {
  uint32_t h = p * 0x9E3779B1u ^ x * 0x85EBCA6Bu ^ z * 0xC2B2AE35u;
  h ^= h >> 15; h *= 0x2C1B3C6Du; h ^= h >> 12; h *= 0x297A2D39u; h ^= h >> 15;
  return h;
}

static uint32_t fnv1a(const uint8_t *b, size_t n) {
  uint32_t h = 0x811C9DC5u;
  for (size_t i = 0; i < n; i++) { h ^= b[i]; h *= 16777619u; }
  return h;
}

typedef struct {
  int w, pad, size;
  const uint8_t *hs;          /* w*w   ground height, water flattened to sea level */
  uint8_t *sun;               /* size*size*NSUN  encoded horizon slopes */
  uint8_t *h0, *cav;          /* size*size */
  uint32_t *acc;              /* size*size  sky visibility accumulator (256 per direction) */
  uint32_t pass;              /* pass index of the running pass */
  int phase;                  /* 0 = static maps, 1 = AO pass */
  int nthreads, rows_per_job;
  volatile int next_row;
} Job;

/* trunc(diff*1024 / d) without a divide: the quotient error is < 2^-8 while the fractional part is at most 1 - 1/144, so the floor is exact (checked exhaustively in `selftest`) */
static inline int32_t slope(int diff, int d) {
  const int32_t n = diff * 1024;
  if (n >= 0) return (int32_t)(((uint64_t)n * INV[d]) >> 26);
  return -(int32_t)(((uint64_t)(-n) * INV[d]) >> 26);
}

static inline int32_t horizon(const uint8_t *hs, int w, int px, int pz, int h0, int dir) {
  int32_t best = SLOPE_LO;
  const int16_t *ox = OFX[dir], *oz = OFZ[dir];
  for (int k = 0; k < NSTEP; k++) {
    const int sx = px + ox[k], sz = pz + oz[k];
    if (sx < 0 || sz < 0 || sx >= w || sz >= w) break;
    const int32_t s = slope((int)hs[(size_t)sx * w + sz] - h0, DIST[k]);
    if (s > best) best = s;
  }
  return best;
}

/* sky-visibility horizon: only the first 64 blocks count, each sample attenuated by (1 - d^2/64^2) (HBAO falloff).
   v15: interior texels (>= 64 blocks from every border) take a branch-free path over one linear index; the border keeps the checked v14 loop. */
static inline int32_t horizon_ao(const uint8_t *hs, int w, int px, int pz, int h0, int dir, int interior) {
  int32_t best = 0;
  if (interior) {
    const uint8_t *c = hs + (size_t)px * w + pz; const int32_t *ol = OFL + (size_t)dir * MAXSTEP;
    for (int k = 0; k < NAO; k++) {
      const int diff = (int)c[ol[k]] - h0;
      if (diff <= 0) continue;
      int32_t s = (int32_t)(((uint64_t)((uint32_t)diff * 1024u) * INV[DIST[k]]) >> 26);
      s = (int32_t)(((uint32_t)s * (uint32_t)FALL[k]) >> 12);
      if (s > best) best = s;
    }
    return best;
  }
  const int16_t *ox = OFX[dir], *oz = OFZ[dir];
  for (int k = 0; k < NAO; k++) {
    const int sx = px + ox[k], sz = pz + oz[k];
    if (sx < 0 || sz < 0 || sx >= w || sz >= w) break;
    int32_t s = slope((int)hs[(size_t)sx * w + sz] - h0, DIST[k]);
    if (s <= 0) continue;
    s = (int32_t)(((uint32_t)s * (uint32_t)FALL[k]) >> 12);
    if (s > best) best = s;
  }
  return best;
}

static void row_static(Job *J, int tx) {
  const int w = J->w, size = J->size, pad = J->pad;
  for (int tz = 0; tz < size; tz++) {
    const int px = tx + pad, pz = tz + pad; const size_t t = (size_t)tx * size + tz;
    const int h0 = J->hs[(size_t)px * w + pz];
    J->h0[t] = (uint8_t)(h0 * 4 > 255 ? 255 : h0 * 4);
    for (int k = 0; k < NSUN; k++) {
      int32_t s = horizon(J->hs, w, px, pz, h0, (k * NDIR) / NSUN);
      if (s > SLOPE_HI) s = SLOPE_HI;
      J->sun[t * NSUN + k] = (uint8_t)(((s - SLOPE_LO) * 255) / (SLOPE_HI - SLOPE_LO));
    }
    const int nb = J->hs[(size_t)(px + 1) * w + pz] + J->hs[(size_t)(px - 1) * w + pz] + J->hs[(size_t)px * w + pz + 1] + J->hs[(size_t)px * w + pz - 1];
    int c = 128 + (4 * h0 - nb) * 24; J->cav[t] = (uint8_t)(c < 0 ? 0 : c > 255 ? 255 : c);
  }
}

static void row_ao(Job *J, int tx) {
  const int w = J->w, size = J->size, pad = J->pad;
  for (int tz = 0; tz < size; tz++) {
    const int px = tx + pad, pz = tz + pad; const size_t t = (size_t)tx * size + tz;
    const int h0 = J->hs[(size_t)px * w + pz];
    const uint32_t base = hmix(J->pass, (uint32_t)tx, (uint32_t)tz) & (NDIR - 1);
    const int interior = px >= AO_R && pz >= AO_R && px < w - AO_R && pz < w - AO_R;
    uint32_t a = 0;
    for (int j = 0; j < AODIRS; j++) {
      int32_t s = horizon_ao(J->hs, w, px, pz, h0, (int)((base + (uint32_t)j * (NDIR / AODIRS)) & (NDIR - 1)), interior);
      if (s > 8192) s = 8192;
      a += 256u - (((uint32_t)SIN256[s] * SIN256[s]) >> 8);      /* cos^2(horizon) = cosine-weighted visible fraction of the sector */
    }
    J->acc[t] += a;
  }
}

static void *worker(void *arg) {
  Job *J = (Job *)arg;
  for (;;) {
    int r0 = __sync_fetch_and_add(&J->next_row, J->rows_per_job);
    if (r0 >= J->size) break;
    int r1 = r0 + J->rows_per_job; if (r1 > J->size) r1 = J->size;
    for (int r = r0; r < r1; r++) { if (J->phase == 0) row_static(J, r); else row_ao(J, r); }
  }
  return NULL;
}

static void run_phase(Job *J, int phase, uint32_t pass) {
  J->phase = phase; J->pass = pass; J->next_row = 0; J->rows_per_job = 4;
  int n = J->nthreads; if (n < 1) n = 1; if (n > 64) n = 64;
  pthread_t th[64];
  int made = 0;
  for (int i = 1; i < n; i++) { if (pthread_create(&th[made], NULL, worker, J) == 0) made++; }
  worker(J);
  for (int i = 0; i < made; i++) pthread_join(th[i], NULL);
}

static double now_wall(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }
static double now_cpu(void) { struct timespec t; clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &t); return t.tv_sec + t.tv_nsec * 1e-9; }

/* ------------------------------------------------------------------------------------------------ atlas */
static uint8_t *build_atlas(const Job *J, uint32_t passes, size_t *len) {
  const int T = J->size, A = 2 * T;
  *len = (size_t)A * A * 4;
  uint8_t *img = (uint8_t *)calloc(*len, 1);
  if (!img) return NULL;
  const uint64_t den = 256ULL * AODIRS * (passes ? passes : 1);
  for (int tx = 0; tx < T; tx++) for (int tz = 0; tz < T; tz++) {
    const size_t t = (size_t)tx * T + tz;
    for (int q = 0; q < 3; q++) {
      uint8_t *p = img + (((size_t)((q >> 1) * T + tz)) * A + (size_t)((q & 1) * T + tx)) * 4;
      for (int c = 0; c < 4; c++) p[c] = J->sun[t * NSUN + q * 4 + c];
    }
    uint8_t *p = img + (((size_t)(T + tz)) * A + (size_t)(T + tx)) * 4;
    uint64_t ao = passes ? (uint64_t)J->acc[t] * 255ULL / den : 255ULL; if (ao > 255) ao = 255;
    p[0] = J->h0[t]; p[1] = (uint8_t)ao; p[2] = J->cav[t]; p[3] = 255;
  }
  return img;
}

static void delta_code(uint8_t *img, int A) {          /* PNG "Sub" filter along x per channel (the page undoes it with a running sum) */
  for (int r = 0; r < A; r++) { uint8_t *row = img + (size_t)r * A * 4; for (int i = A * 4 - 1; i >= 4; i--) row[i] = (uint8_t)(row[i] - row[i - 4]); }
}

/* ------------------------------------------------------------------------------------------------ state */
typedef struct { char magic[8]; uint32_t w, pad, size, cols_fnv, passes, reserved; } StateHdr;

static uint32_t state_load(const char *path, Job *J, uint32_t cfnv) {
  FILE *f = path && *path ? fopen(path, "rb") : NULL; if (!f) return 0;
  StateHdr h; uint32_t passes = 0;
  size_t n = (size_t)J->size * J->size;
  if (fread(&h, sizeof h, 1, f) == 1 && memcmp(h.magic, "MKFORGE1", 8) == 0 && h.w == (uint32_t)J->w && h.pad == (uint32_t)J->pad && h.size == (uint32_t)J->size && h.cols_fnv == cfnv) {
    if (fread(J->acc, 4, n, f) == n) passes = h.passes; else memset(J->acc, 0, n * 4);
  }
  fclose(f); return passes;
}

static void state_save(const char *path, const Job *J, uint32_t cfnv, uint32_t passes) {
  if (!path || !*path) return;
  char tmp[1024]; snprintf(tmp, sizeof tmp, "%s.tmp", path);
  FILE *f = fopen(tmp, "wb"); if (!f) return;
  StateHdr h; memset(&h, 0, sizeof h); memcpy(h.magic, "MKFORGE1", 8); h.w = J->w; h.pad = J->pad; h.size = J->size; h.cols_fnv = cfnv; h.passes = passes;
  size_t n = (size_t)J->size * J->size; int ok = fwrite(&h, sizeof h, 1, f) == 1 && fwrite(J->acc, 4, n, f) == n;
  fclose(f); if (ok) rename(tmp, path); else remove(tmp);
}

/* ------------------------------------------------------------------------------------------------ CLI */
static const char *arg_s(int ac, char **av, const char *k, const char *def) {
  size_t n = strlen(k);
  for (int i = 2; i < ac; i++) if (strncmp(av[i], k, n) == 0 && av[i][n] == '=') return av[i] + n + 1;
  return def;
}
static double arg_d(int ac, char **av, const char *k, double def) { const char *s = arg_s(ac, av, k, NULL); return s ? atof(s) : def; }

static volatile sig_atomic_t g_stop = 0;
static void on_term(int s) { (void)s; g_stop = 1; }

static int setup(Job *J, uint8_t **hs_out, const uint8_t *cols, int w, int pad, int size, int threads) {
  memset(J, 0, sizeof *J); J->w = w; J->pad = pad; J->size = size; J->nthreads = threads;
  size_t n = (size_t)size * size;
  uint8_t *hs = (uint8_t *)malloc((size_t)w * w);
  J->sun = (uint8_t *)malloc(n * NSUN); J->h0 = (uint8_t *)malloc(n); J->cav = (uint8_t *)malloc(n); J->acc = (uint32_t *)calloc(n, 4);
  if (!hs || !J->sun || !J->h0 || !J->cav || !J->acc) return 0;
  for (size_t i = 0; i < (size_t)w * w; i++) { int h = cols[i * 3]; hs[i] = (uint8_t)(h < SEA ? SEA : h); }
  J->hs = hs; *hs_out = hs;
  OFL = (int32_t *)malloc((size_t)NDIR * MAXSTEP * sizeof(int32_t)); if (!OFL) return 0;
  for (int q = 0; q < NDIR; q++) for (int k = 0; k < MAXSTEP; k++) OFL[(size_t)q * MAXSTEP + k] = k < NSTEP ? (int32_t)OFX[q][k] * w + (int32_t)OFZ[q][k] : 0;
  return 1;
}

static uint8_t *read_file(const char *p, size_t *n) {
  FILE *f = fopen(p, "rb"); if (!f) return NULL;
  fseek(f, 0, SEEK_END); long L = ftell(f); fseek(f, 0, SEEK_SET);
  uint8_t *b = (uint8_t *)malloc((size_t)L + 1); if (!b) { fclose(f); return NULL; }
  if (fread(b, 1, (size_t)L, f) != (size_t)L) { fclose(f); free(b); return NULL; }
  fclose(f); *n = (size_t)L; return b;
}

static uint8_t *fixture(int w) {                       /* deterministic synthetic terrain (integers only) */
  uint8_t *c = (uint8_t *)calloc((size_t)w * w * 3, 1);
  for (int x = 0; x < w; x++) for (int z = 0; z < w; z++) {
    uint32_t a = hmix(7u, (uint32_t)(x >> 3), (uint32_t)(z >> 3)) & 31u, b = hmix(9u, (uint32_t)(x >> 4), (uint32_t)(z >> 4)) & 31u;
    int h = 14 + (int)((a + b) >> 1) + (int)(((x * 5 + z * 3) >> 2) & 7) + ((x > 20 && x < 26) ? 22 : 0);
    c[((size_t)x * w + z) * 3] = (uint8_t)(h > 63 ? 63 : h);
  }
  return c;
}

int main(int ac, char **av) {
  if (ac < 2) { fprintf(stderr, "usage: forge bake|daemon|selftest key=value ...\n"); return 2; }
  init_tables();
  const char *cmd = av[1];
  const int selftest = strcmp(cmd, "selftest") == 0;
  int w = (int)arg_d(ac, av, "w", 0), pad = (int)arg_d(ac, av, "pad", 0), size = (int)arg_d(ac, av, "size", 0);
  int threads = (int)arg_d(ac, av, "threads", 1);
  uint32_t maxp = (uint32_t)arg_d(ac, av, "passes", 32), minp = (uint32_t)arg_d(ac, av, "minpasses", 4);
  double secs = arg_d(ac, av, "seconds", 0), target = arg_d(ac, av, "target", 1.0);
  const char *state = arg_s(ac, av, "state", "");
  uint8_t *cols = NULL; size_t cn = 0;
  if (selftest) {                                       /* v15: the reciprocal division must equal C's truncating divide for every input it can see */
    for (int d = 1; d <= RADIUS; d++) for (int diff = -255; diff <= 255; diff++) if (slope(diff, d) != diff * 1024 / d) { printf("fnv=BADDIV d=%d diff=%d\n", d, diff); return 6; }
  }
  if (selftest) { w = 76; pad = 18; size = 40; maxp = minp = 3; threads = 2; secs = 0; state = ""; cols = fixture(w); }
  else {
    const char *cp = arg_s(ac, av, "cols", ""); cols = read_file(cp, &cn);
    if (!cols || w <= 0 || size <= 0 || pad < 1 || w < size + 2 * pad || cn < (size_t)w * w * 3) { fprintf(stderr, "forge: bad input (cols/w/pad/size)\n"); return 3; }
  }
  Job J; uint8_t *hs = NULL;
  if (!setup(&J, &hs, cols, w, pad, size, threads)) { fprintf(stderr, "forge: out of memory\n"); return 4; }
  const uint32_t cfnv = fnv1a(cols, (size_t)w * w * 3);
  double t0 = now_wall(), c0 = now_cpu();
  run_phase(&J, 0, 0);
  uint32_t passes = selftest ? 0 : state_load(state, &J, cfnv);
  const uint32_t start = passes;
  printf("forge: %s  %dx%d texels  %d threads  %d steps/ray  radius %d  resumed at pass %u\n", cmd, size, size, threads, NSTEP, RADIUS, passes); fflush(stdout);
  const int daemon = strcmp(cmd, "daemon") == 0;
  if (daemon) { signal(SIGTERM, on_term); signal(SIGINT, on_term); }
  double lastSave = now_wall();
  for (;;) {
    if (!daemon && passes >= (selftest ? maxp : (start > maxp ? start : maxp))) break;
    if (!daemon && !selftest && secs > 0 && passes - start >= minp && now_wall() - t0 > secs) break;
    if (daemon && (g_stop || (secs > 0 && now_wall() - t0 > secs))) break;
    double tp = now_wall(), cp0 = now_cpu();
    run_phase(&J, 1, passes);
    passes++;
    double wall = now_wall() - tp;
    double cpu = now_cpu() - cp0;
    if (target < 0.995 && target > 0.05) { double sl = wall * (1.0 - target) / target; if (sl > 0.5) sl = 0.5; struct timespec ts; ts.tv_sec = (time_t)sl; ts.tv_nsec = (long)((sl - (double)(time_t)sl) * 1e9); nanosleep(&ts, NULL); }
    if (!selftest && ((passes - start) % 8 == 0 || (passes - start) <= 2)) {
      printf("forge: pass %u  %.0f ms  cpu %.0f%% of %d cores\n", passes, wall * 1000.0, 100.0 * cpu / (wall > 1e-9 ? wall : 1e-9) / (threads > 0 ? threads : 1), threads); fflush(stdout);
    }
    if (daemon && now_wall() - lastSave > 20.0) { state_save(state, &J, cfnv, passes); lastSave = now_wall(); }
  }
  if (!selftest) state_save(state, &J, cfnv, passes);
  size_t len = 0; uint8_t *img = build_atlas(&J, passes, &len);
  if (!img) { fprintf(stderr, "forge: out of memory\n"); return 4; }
  uint32_t fn = fnv1a(img, len);
  double wall = now_wall() - t0, cpu = now_cpu() - c0;
  if (selftest) { printf("fnv=%08x passes=%u size=%d\n", fn, passes, size); return 0; }
  if (!daemon) {
    const char *op = arg_s(ac, av, "out", "");
    delta_code(img, 2 * size);
    FILE *f = fopen(op, "wb"); if (!f || fwrite(img, 1, len, f) != len) { fprintf(stderr, "forge: cannot write %s\n", op); return 5; }
    fclose(f);
    printf("forge: done  passes=%u (+%u)  atlas=%dx%d  fnv=%08x  wall=%.2fs cpu=%.2fs (%.0f%% of %d cores)\n", passes, passes - start, 2 * size, 2 * size, fn, wall, cpu, 100.0 * cpu / (wall > 1e-9 ? wall : 1e-9) / threads, threads);
  } else printf("forge: daemon stopped after %u passes\n", passes);
  return 0;
}
