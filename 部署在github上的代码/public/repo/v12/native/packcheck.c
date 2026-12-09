/* packcheck.c - MineKaggle v12: independent C audit of a raw material pack (MKP1).
 * Re-implements the container parser and checks, without sharing a line with the Rust generator or the JS applier:
 *   - magic, header length, declared body length, FNV-1a of the body
 *   - every tile lies inside the body
 *   - mean colour of each tile is within 3/255 of the 16 px art mean stored in the header ("m")
 *   - tile-able tiles (w bit0 = x, bit1 = y): the wrap-around seam is no rougher than the tile interior
 *   - no tile is flat (height plane has real relief) except the intentionally smooth ones
 * usage: packcheck pack.raw      exit code 0 = pass
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <math.h>

static uint32_t fnv1a(const uint8_t *p, size_t n) { uint32_t h = 0x811C9DC5u; for (size_t i = 0; i < n; i++) { h ^= p[i]; h *= 16777619u; } return h; }

static const char *find_after(const char *s, const char *key) { const char *p = strstr(s, key); return p ? p + strlen(key) : NULL; }

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: packcheck pack.raw\n"); return 2; }
    FILE *f = fopen(argv[1], "rb"); if (!f) { perror("open"); return 2; }
    fseek(f, 0, SEEK_END); long len = ftell(f); fseek(f, 0, SEEK_SET);
    uint8_t *d = (uint8_t *)malloc(len + 1); if (fread(d, 1, len, f) != (size_t)len) return 2; fclose(f); d[len] = 0;
    if (len < 8 || memcmp(d, "MKP1", 4)) { printf("FAIL bad magic\n"); return 1; }
    uint32_t jl = d[4] | (d[5] << 8) | (d[6] << 16) | ((uint32_t)d[7] << 24);
    if (8 + (long)jl > len) { printf("FAIL header longer than file\n"); return 1; }
    char *js = (char *)malloc(jl + 1); memcpy(js, d + 8, jl); js[jl] = 0;
    const uint8_t *body = d + 8 + jl; size_t blen = (size_t)len - 8 - jl;
    const char *p = find_after(js, "\"core\":"); int C = p ? atoi(p) : 0;
    p = find_after(js, "\"body\":"); size_t decl = p ? (size_t)strtoull(p, NULL, 10) : 0;
    p = strstr(js, "],\"body\":"); const char *q = p ? find_after(p, "\"fnv\":") : NULL; uint32_t decl_fnv = q ? (uint32_t)strtoull(q, NULL, 10) : 0;
    if (C < 16 || C > 1024) { printf("FAIL bad core %d\n", C); return 1; }
    if (decl != blen) { printf("FAIL body length %zu != declared %zu\n", blen, decl); return 1; }
    if (fnv1a(body, blen) != decl_fnv) { printf("FAIL body FNV-1a mismatch\n"); return 1; }
    size_t S = (size_t)C * C; int tiles = 0, bad = 0; double worst_mean = 0, worst_seam = 0;
    const char *cur = js;
    for (;;) {
        const char *n = strstr(cur, "{\"n\":\""); if (!n) break;
        char name[48] = {0}; sscanf(n + 6, "%47[^\"]", name);
        const char *w = find_after(n, "\"w\":"), *m = find_after(n, "\"m\":["), *o = find_after(n, "\"o\":");
        if (!w || !m || !o) break;
        int wrap = atoi(w); double mr, mg, mb; sscanf(m, "%lf,%lf,%lf", &mr, &mg, &mb); size_t off = (size_t)strtoull(o, NULL, 10);
        cur = o; tiles++;
        if (off + 5 * S > blen) { printf("FAIL tile %s outside body\n", name); bad++; continue; }
        const uint8_t *rgb = body + off, *h = body + off + 3 * S;
        double sr = 0, sg = 0, sb = 0; for (size_t k = 0; k < S; k++) { sr += rgb[k * 3]; sg += rgb[k * 3 + 1]; sb += rgb[k * 3 + 2]; }
        double dm = fmax(fabs(sr / S - mr), fmax(fabs(sg / S - mg), fabs(sb / S - mb))); if (dm > worst_mean) worst_mean = dm;
        if (dm > 3.0) { printf("FAIL tile %s mean colour off by %.2f\n", name, dm); bad++; }
        double hs = 0, hm = 0; for (size_t k = 0; k < S; k++) hm += h[k]; hm /= S; for (size_t k = 0; k < S; k++) hs += (h[k] - hm) * (h[k] - hm);
        if (sqrt(hs / S) < 2.0) { printf("FAIL tile %s has no relief\n", name); bad++; }
        if (wrap & 1) {   /* x seam: column C-1 vs column 0, compared with typical neighbouring-column difference */
            double es = 0, is = 0; for (int y = 0; y < C; y++) { es += abs((int)rgb[(y * C) * 3 + 1] - (int)rgb[(y * C + C - 1) * 3 + 1]); is += abs((int)rgb[(y * C + C / 2) * 3 + 1] - (int)rgb[(y * C + C / 2 + 1) * 3 + 1]); }
            double r = es / (is + 8.0 * C / 16.0); if (r > worst_seam) worst_seam = r; if (es > is * 2.2 + 40.0 * C / 16.0) { printf("FAIL tile %s x-seam\n", name); bad++; }
        }
        if (wrap & 2) {
            double es = 0, is = 0; for (int x = 0; x < C; x++) { es += abs((int)rgb[x * 3 + 1] - (int)rgb[((C - 1) * C + x) * 3 + 1]); is += abs((int)rgb[((C / 2) * C + x) * 3 + 1] - (int)rgb[((C / 2 + 1) * C + x) * 3 + 1]); }
            double r = es / (is + 8.0 * C / 16.0); if (r > worst_seam) worst_seam = r; if (es > is * 2.2 + 40.0 * C / 16.0) { printf("FAIL tile %s y-seam\n", name); bad++; }
        }
    }
    printf("%s: %d tiles, core %d, body FNV-1a %08x ok, worst mean-colour error %.2f/255, worst seam ratio %.2f\n", bad ? "FAIL" : "OK", tiles, C, decl_fnv, worst_mean, worst_seam);
    return bad ? 1 : 0;
}
