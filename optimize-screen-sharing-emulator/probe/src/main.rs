//! screenbeam-probe —— 零依赖（仅 std）MJPEG 流探针。
//!
//! 用法：screenbeam-probe http://host:port/v/<房间号> [秒数=10]
//!       screenbeam-probe http://host:port/api/rooms/<房间号>/stream 5
//!
//! 通过原始 TCP 发起 HTTP/1.1 请求，解析 multipart/x-mixed-replace，
//! 统计：首帧延迟、帧率、平均帧大小、吞吐、最大帧间隔。
//! 注意：仅支持 http://（无 TLS）。https 站点请在本机/内网地址上探测。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

struct Target {
    host: String,
    port: u16,
    path: String,
}

fn parse(url: &str) -> Result<Target, String> {
    let rest = url.strip_prefix("http://").ok_or("仅支持 http:// 地址（本探针不含 TLS）")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().map_err(|_| "端口无效")?),
        None => (hostport.to_string(), 80),
    };
    // /v/<code> → /api/rooms/<code>/stream
    let path = if let Some(code) = path.strip_prefix("/v/") {
        format!("/api/rooms/{}/stream", code.trim_end_matches('/'))
    } else {
        path.to_string()
    };
    Ok(Target { host, port, path })
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if hay.len() < needle.len() || from > hay.len() - needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

/// 从缓冲区取出一个完整的 JPEG 部件，返回其长度并消费缓冲区
fn take_part(buf: &mut Vec<u8>) -> Option<usize> {
    let head_end = find(buf, b"\r\n\r\n", 0)?;
    let head = String::from_utf8_lossy(&buf[..head_end]).to_ascii_lowercase();
    let len: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok())?;
    let body_start = head_end + 4;
    if buf.len() < body_start + len {
        return None;
    }
    buf.drain(..body_start + len);
    Some(len)
}

/// 解码 HTTP/1.1 分块传输：把 raw 中完整的 chunk 搬到 body，返回是否遇到结束块
fn decode_chunks(raw: &mut Vec<u8>, body: &mut Vec<u8>) -> bool {
    loop {
        let Some(line_end) = find(raw, b"\r\n", 0) else { return false };
        let line = String::from_utf8_lossy(&raw[..line_end]).to_string();
        let Ok(size) = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16) else {
            raw.clear();
            return false;
        };
        if size == 0 {
            return true;
        }
        let end = line_end + 2 + size + 2;
        if raw.len() < end {
            return false;
        }
        body.extend_from_slice(&raw[line_end + 2..line_end + 2 + size]);
        raw.drain(..end);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: {} http://host:port/v/<房间号> [秒数]", args[0]);
        std::process::exit(2);
    }
    let secs: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
    let t = match parse(&args[1]) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("错误: {e}");
            std::process::exit(2);
        }
    };
    let started = Instant::now();
    let mut s = match TcpStream::connect((t.host.as_str(), t.port)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("连接失败: {e}");
            std::process::exit(1);
        }
    };
    s.set_read_timeout(Some(Duration::from_millis(500))).ok();
    let req = format!("GET {} HTTP/1.1\r\nHost: {}:{}\r\nAccept: */*\r\nConnection: close\r\n\r\n", t.path, t.host, t.port);
    s.write_all(req.as_bytes()).expect("发送请求失败");

    let mut raw: Vec<u8> = Vec::new();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunked = false;
    let mut tmp = [0u8; 64 * 1024];
    let (mut frames, mut bytes) = (0u64, 0u64);
    let mut first: Option<Duration> = None;
    let (mut last, mut max_gap) = (Instant::now(), Duration::ZERO);
    let mut header_done = false;

    while started.elapsed() < Duration::from_secs(secs) {
        match s.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&tmp[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(e) => {
                eprintln!("读取失败: {e}");
                break;
            }
        }
        if !header_done {
            if let Some(i) = find(&raw, b"\r\n\r\n", 0) {
                let head = String::from_utf8_lossy(&raw[..i]).to_string();
                chunked = head.to_ascii_lowercase().contains("transfer-encoding: chunked");
                if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
                    eprintln!("服务器返回异常: {}", head.lines().next().unwrap_or(""));
                    std::process::exit(1);
                }
                raw.drain(..i + 4);
                header_done = true;
            } else {
                continue;
            }
        }
        if chunked {
            decode_chunks(&mut raw, &mut buf);
        } else {
            buf.append(&mut raw);
        }
        while let Some(len) = take_part(&mut buf) {
            let now = Instant::now();
            if first.is_none() {
                first = Some(started.elapsed());
            } else {
                max_gap = max_gap.max(now - last);
            }
            last = now;
            frames += 1;
            bytes += len as u64;
        }
    }
    let el = started.elapsed().as_secs_f64();
    println!("== ScreenBeam MJPEG 探针 ==");
    println!("目标        : {}:{}{}", t.host, t.port, t.path);
    println!("时长        : {el:.1}s");
    println!("帧数        : {frames}");
    match first {
        Some(f) => println!("首帧延迟    : {} ms", f.as_millis()),
        None => println!("首帧延迟    : 未收到帧（主持人可能尚未推流）"),
    }
    if frames > 0 {
        println!("平均帧率    : {:.1} fps", frames as f64 / el);
        println!("平均帧大小  : {:.1} KB", bytes as f64 / frames as f64 / 1024.0);
        println!("吞吐        : {:.0} kbps", bytes as f64 * 8.0 / el / 1000.0);
        println!("最大帧间隔  : {} ms", max_gap.as_millis());
    }
}
