//! 点击标签校准（移植自 AirCue 的 `ClickAlignment`）：控件树没有信息时，
//! 用本地 OCR 找到模型所说的文字，把落点纠正到唯一匹配处。只做确定性判断，有歧义就放弃。
use crate::geom::{Point, Rect};

#[derive(Debug, PartialEq)]
pub enum Align {
    /// 落点本来就在该文字上
    Confirmed,
    /// 纠正到附近唯一匹配的文字中心
    Corrected(Point),
    /// 附近有多处同名文字
    Ambiguous,
    NotFound,
}

/// 比较用的键：忽略大小写、空白与两端符号
fn key(s: &str) -> String {
    let flat: String = s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
    flat.trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

/// 一行里拼起来恰好等于标签的连续词组的外接矩形（工具栏常把几个按钮识别成一行）
fn runs(line: &[(String, Rect)], wanted: &str, out: &mut Vec<Rect>) {
    let mut i = 0;
    while i < line.len() {
        let mut text = String::new();
        for j in i..line.len() {
            text += &line[j].0;
            let k = key(&text);
            if k == wanted {
                let union = line[i..=j].iter().map(|w| w.1).reduce(|a, b| {
                    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                    Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
                });
                out.extend(union);
                i = j;
                break;
            }
            if k.len() > wanted.len() {
                break;
            }
        }
        i += 1;
    }
}

/// `lines`：OCR 行，每行是 (词, 屏幕矩形)。`screen` 用于限定“附近”的范围。
pub fn align(p: Point, label: &str, lines: &[Vec<(String, Rect)>], screen: Rect) -> Align {
    let wanted = key(label);
    if wanted.is_empty() {
        return Align::NotFound;
    }
    let mut found = Vec::new();
    for line in lines {
        runs(line, &wanted, &mut found);
    }
    found.retain(|r| {
        let c = r.center();
        r.h <= screen.h / 4 && (c.x - p.x).abs() <= screen.w / 6 && (c.y - p.y).abs() <= screen.h / 6
    });
    if found.iter().any(|r| Rect::new(r.x - 3, r.y - 3, r.w + 6, r.h + 6).contains(p)) {
        return Align::Confirmed;
    }
    match found.as_slice() {
        [] => Align::NotFound,
        // 纠正只接受很近的唯一匹配：几百像素外的同名文字多半是标题或说明，挪过去就是点错
        [one] if (one.center().x - p.x).abs() > screen.w / 12 || (one.center().y - p.y).abs() > screen.h / 12 => Align::NotFound,
        [one] => Align::Corrected(one.center()),
        _ => Align::Ambiguous,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(t: &str, x: i32, y: i32) -> (String, Rect) {
        (t.into(), Rect::new(x, y, 60, 20))
    }

    #[test]
    fn corrects_only_unique_nearby_matches() {
        let screen = Rect::new(0, 0, 1920, 1080);
        let lines = vec![vec![word("文", 100, 100), word("件", 160, 100), word("Edit", 260, 100)]];
        assert_eq!(align(Point { x: 120, y: 110 }, "文件", &lines, screen), Align::Confirmed);
        assert_eq!(align(Point { x: 300, y: 160 }, "edit", &lines, screen), Align::Corrected(Point { x: 290, y: 110 }));
        assert_eq!(align(Point { x: 1800, y: 900 }, "Edit", &lines, screen), Align::NotFound);
        // 唯一匹配但离得远（190 px）：不猜
        assert_eq!(align(Point { x: 480, y: 110 }, "Edit", &lines, screen), Align::NotFound);
        let twice = vec![vec![word("OK", 100, 100)], vec![word("OK", 100, 180)]];
        assert_eq!(align(Point { x: 130, y: 150 }, "OK", &twice, screen), Align::Ambiguous);
        assert_eq!(align(Point { x: 1, y: 1 }, "…", &twice, screen), Align::NotFound);
    }
}
