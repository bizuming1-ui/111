/* 独立参考实现（仅供差分自证，不参与运行时）。
 * 输入每行一个用例： D <阈值> <hexA> <hexB>  或  J <hex文本>
 * 输出：D -> 差异字节数；J -> JSON 对象闭合处的长度（未闭合为 -1） */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int nibble(char c) { return c <= '9' ? c - '0' : c - 'a' + 10; }

static size_t unhex(const char *s, unsigned char *out) {
    size_t n = 0;
    for (; s[0] && s[1]; s += 2) out[n++] = (unsigned char)(nibble(s[0]) << 4 | nibble(s[1]));
    return n;
}

static long diff_count(const unsigned char *a, const unsigned char *b, size_t n, int threshold) {
    long count = 0;
    for (size_t i = 0; i < n; i++) count += abs((int)a[i] - (int)b[i]) > threshold;
    return count;
}

static long json_end(const unsigned char *s, size_t n) {
    int depth = 0, in_string = 0, escaped = 0;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = s[i];
        if (in_string) {
            if (escaped) escaped = 0;
            else if (c == '\\') escaped = 1;
            else if (c == '"') in_string = 0;
        } else if (c == '"') in_string = 1;
        else if (c == '{') depth++;
        else if (c == '}' && depth > 0 && --depth == 0) return (long)i + 1;
    }
    return -1;
}

int main(void) {
    static char line[1 << 16], x[1 << 15], y[1 << 15];
    static unsigned char a[1 << 14], b[1 << 14];
    while (fgets(line, sizeof line, stdin)) {
        int threshold;
        if (line[0] == 'D' && sscanf(line + 2, "%d %32767s %32767s", &threshold, x, y) == 3) {
            size_t n = unhex(x, a);
            unhex(y, b);
            printf("%ld\n", diff_count(a, b, n, threshold));
        } else if (line[0] == 'J' && sscanf(line + 2, "%32767s", x) == 1) {
            size_t n = unhex(x, a);
            printf("%ld\n", json_end(a, n));
        }
    }
    return 0;
}
