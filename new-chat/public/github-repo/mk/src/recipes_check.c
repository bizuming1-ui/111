/* recipes_check.c - v8: independent C implementation of crafting-grid matching (first registered recipe wins).
   stdin :  N, then N recipe lines  "S w h c0..c(w*h-1)"  or  "L k i0..i(k-1)",  then T, then T grids "gw gh v0..".   stdout: index of the match or -1 per grid */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { int list, w, h, n, c[16]; } R;
static R rs[2048]; static int nr;
static int cmpi(const void *a, const void *b) { return *(const int *)a - *(const int *)b; }
int main(void) {
  int nt;
  if (scanf("%d", &nr) != 1 || nr < 0 || nr > 2048) return 2;
  for (int i = 0; i < nr; i++) {
    char t; R *r = &rs[i]; memset(r, 0, sizeof *r);
    if (scanf(" %c", &t) != 1) return 3;
    if (t == 'L') { r->list = 1; if (scanf("%d", &r->n) != 1 || r->n > 16) return 4; for (int k = 0; k < r->n; k++) if (scanf("%d", &r->c[k]) != 1) return 4; qsort(r->c, r->n, sizeof(int), cmpi); }
    else { if (scanf("%d %d", &r->w, &r->h) != 2 || r->w * r->h > 16) return 5; for (int k = 0; k < r->w * r->h; k++) if (scanf("%d", &r->c[k]) != 1) return 5; }
  }
  if (scanf("%d", &nt) != 1) return 6;
  while (nt-- > 0) {
    int gw, gh, g[16], x0 = 99, y0 = 99, x1 = -1, y1 = -1, cnt = 0, ans = -1, flat[16], m = 0;
    if (scanf("%d %d", &gw, &gh) != 2 || gw * gh > 16) return 7;
    for (int k = 0; k < gw * gh; k++) if (scanf("%d", &g[k]) != 1) return 7;
    for (int y = 0; y < gh; y++) for (int x = 0; x < gw; x++) if (g[y * gw + x]) { cnt++; flat[m++] = g[y * gw + x]; if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
    if (cnt) {
      int w = x1 - x0 + 1, h = y1 - y0 + 1; qsort(flat, m, sizeof(int), cmpi);
      for (int i = 0; i < nr && ans < 0; i++) {
        R *r = &rs[i];
        if (r->list) { if (r->n == cnt && memcmp(flat, r->c, cnt * sizeof(int)) == 0) ans = i; }
        else if (r->w == w && r->h == h) for (int mir = 0; mir < 2 && ans < 0; mir++) {
          int ok = 1;
          for (int y = 0; y < h && ok; y++) for (int x = 0; x < w; x++) if (g[(y0 + y) * gw + x0 + x] != r->c[y * w + (mir ? w - 1 - x : x)]) { ok = 0; break; }
          if (ok) ans = i;
        }
      }
    }
    printf("%d\n", ans);
  }
  return 0;
}
