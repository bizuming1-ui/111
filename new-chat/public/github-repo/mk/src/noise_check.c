/* noise_check.c - v9: independent C implementation of the tile-able noise behind the photoreal material synthesiser.
   Prints the FNV-1a of 4096 fbm samples.  node prints the same number from the page's own JavaScript (extracted verbatim);
   the two must agree to the last bit or the game keeps its v8 atlas.   gcc -O2 -ffp-contract=off noise_check.c -lm */
#include <stdio.h>
#include <stdint.h>
#include <math.h>
static double hh(int x, int y, int s) {
  uint32_t h = (((uint32_t)x * 73856093u) ^ ((uint32_t)y * 19349663u) ^ ((uint32_t)s * 83492791u)) * 0x9E3779B1u;
  h ^= h >> 15; h *= 0x85EBCA6Bu; h ^= h >> 13; return (double)h / 4294967296.0;
}
static double nz(double x, double y, int px, int py, int s) {
  double fx = floor(x), fy = floor(y); int xi = (int)fx, yi = (int)fy; double u = x - fx, v = y - fy;
  int x0 = ((xi % px) + px) % px, x1 = (x0 + 1) % px, y0 = ((yi % py) + py) % py, y1 = (y0 + 1) % py;
  double a = hh(x0, y0, s), b = hh(x1, y0, s), c = hh(x0, y1, s), d = hh(x1, y1, s);
  double su = u * u * u * (u * (u * 6 - 15) + 10), sv = v * v * v * (v * (v * 6 - 15) + 10);
  return a + (b - a) * su + (c - a) * sv + (a - b - c + d) * su * sv;
}
static double fb(double u, double v, int f, int oct, int s) {
  double sum = 0, amp = 1, tot = 0; int fr = f;
  for (int o = 0; o < oct; o++) { sum += amp * nz(u * fr, v * fr, fr, fr, s + o * 17); tot += amp; amp *= 0.5; fr *= 2; }
  return sum / tot;
}
int main(void) {
  uint32_t fnv = 2166136261u;
  for (int i = 0; i < 4096; i++) {
    double u = ((i * 7919) % 1000) / 1000.0, v = ((i * 104729) % 1000) / 1000.0;
    uint32_t q = (uint32_t)floor(fb(u, v, 4, 5, 17) * 1e6 + 0.5);
    for (int k = 0; k < 4; k++) { fnv ^= (q >> (8 * k)) & 255u; fnv *= 16777619u; }
  }
  printf("%08x\n", fnv); return 0;
}
