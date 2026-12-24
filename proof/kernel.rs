//! 第二份独立参考实现（仅供差分自证），协议与 kernel.c 相同。
use std::io::{self, BufRead, Write};

fn unhex(s: &str) -> Vec<u8> {
    s.as_bytes()
        .chunks_exact(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
        .collect()
}

fn diff_count(a: &[u8], b: &[u8], threshold: i32) -> usize {
    a.iter().zip(b).filter(|(x, y)| i32::from(x.abs_diff(**y)) > threshold).count()
}

fn json_end(s: &[u8]) -> i64 {
    let (mut depth, mut in_string, mut escaped) = (0u32, false, false);
    for (i, &c) in s.iter().enumerate() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    return i as i64 + 1;
                }
            }
            _ => {}
        }
    }
    -1
}

fn main() {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let f: Vec<&str> = line.split_whitespace().collect();
        match f.as_slice() {
            ["D", t, a, b] => writeln!(out, "{}", diff_count(&unhex(a), &unhex(b), t.parse().unwrap())).unwrap(),
            ["J", s] => writeln!(out, "{}", json_end(&unhex(s))).unwrap(),
            _ => {}
        }
    }
}
