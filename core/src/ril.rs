//! RIL 紧凑动作语言（移植自 FlashCUA 的 `ril.py` / `Ril.swift`）：`click!500,300>type!"hi">key!enter`。
//! 边生成边执行：一个事件只有见到结束符（`>`、`»` 或字符串参数完整闭合）才交出，断流时半截事件绝不执行。
//! 解析结果是 `computer_use` 参数，动作映射、定位锁定与安全审查全部沿用原有链路。
use serde_json::{Map, Value, json};

#[derive(Debug, PartialEq)]
pub enum Step {
    /// 一个事件（`computer_use` 参数）
    Act(Value),
    /// 读不懂的事件：它和它之后的内容都不执行
    Bad(String),
}

/// 逐字读取程序
#[derive(Default)]
pub struct Reader {
    event: String,
    quoted: bool,
    escape: bool,
    depth: usize,
    closed: bool,
}

impl Reader {
    pub fn feed(&mut self, text: &str, out: &mut Vec<Step>) {
        for c in text.chars() {
            if self.closed {
                return;
            }
            if self.quoted {
                if self.escape {
                    self.escape = false;
                } else if c == '\\' {
                    self.escape = true;
                } else if c == '"' {
                    self.quoted = false;
                }
                self.event.push(c);
                continue;
            }
            match c {
                '«' if self.event.trim().is_empty() => {}
                '>' if self.depth == 0 => self.complete(out),
                '»' => {
                    self.complete(out);
                    self.closed = true;
                }
                _ => {
                    match c {
                        '"' => self.quoted = true,
                        '(' => self.depth += 1,
                        ')' => self.depth = self.depth.saturating_sub(1),
                        _ => {}
                    }
                    self.event.push(c);
                }
            }
        }
    }

    /// 程序参数完整结束：交出最后一个事件
    pub fn finish(&mut self, out: &mut Vec<Step>) {
        if !self.closed {
            self.complete(out);
            self.closed = true;
        }
    }

    fn complete(&mut self, out: &mut Vec<Step>) {
        let raw = std::mem::take(&mut self.event);
        let unbalanced = std::mem::take(&mut self.quoted) | (std::mem::take(&mut self.depth) > 0);
        let raw = raw.trim();
        if raw.is_empty() {
            return;
        }
        match parse(raw).filter(|_| !unbalanced) {
            Some(a) => out.push(Step::Act(a)),
            None => {
                out.push(Step::Bad(raw.chars().take(120).collect()));
                self.closed = true;
            }
        }
    }
}

enum Arg {
    Word(String),
    Text(String),
    Held(Vec<String>),
}

fn string(chars: &mut std::str::Chars) -> Option<String> {
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
}

fn arguments(text: &str) -> Option<Vec<Arg>> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    let mut word = String::new();
    let mut held: Option<Vec<String>> = None;
    // 刚读完字符串或组合键：后面只能是逗号或结束
    let mut sealed = false;
    let push = |word: &mut String, held: &mut Option<Vec<String>>, out: &mut Vec<Arg>| {
        let w = std::mem::take(word).trim().to_string();
        if !w.is_empty() {
            match held {
                Some(h) => h.push(w),
                None => out.push(Arg::Word(w)),
            }
        }
    };
    while let Some(c) = chars.next() {
        match c {
            ',' => {
                push(&mut word, &mut held, &mut out);
                sealed = false;
            }
            '"' if word.trim().is_empty() && !sealed => {
                word.clear();
                let s = string(&mut chars)?;
                match &mut held {
                    Some(h) => h.push(s),
                    None => out.push(Arg::Text(s)),
                }
                sealed = true;
            }
            '(' if held.is_none() && word.trim().is_empty() && !sealed => held = Some(Vec::new()),
            ')' if held.is_some() => {
                push(&mut word, &mut held, &mut out);
                out.push(Arg::Held(held.take()?));
                sealed = true;
            }
            c if sealed && !c.is_whitespace() => return None,
            c => word.push(c),
        }
    }
    push(&mut word, &mut held, &mut out);
    held.is_none().then_some(out)
}

/// 一个事件 `[*]name!args` → `computer_use` 参数。`*` 表示不可逆操作（需要确认）。
fn parse(raw: &str) -> Option<Value> {
    let (sensitive, raw) = raw.strip_prefix('*').map_or((false, raw), |r| (true, r.trim_start()));
    let (name, rest) = raw.split_once('!')?;
    let (mut numbers, mut words, mut texts, mut held) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for arg in arguments(rest)? {
        match arg {
            Arg::Word(w) => {
                if let Some(n) = w.parse::<f64>().ok().filter(|n| n.is_finite()) {
                    numbers.push(n);
                }
                words.push(w);
            }
            Arg::Text(t) => texts.push(t),
            Arg::Held(h) => held.extend(h),
        }
    }
    let n = |v: f64| if v.fract() == 0.0 && v.abs() < 1e9 { json!(v as i64) } else { json!(v) };
    let point = |i: usize| json!([n(numbers[i]), n(numbers[i + 1])]);
    let all_numbers = |count: usize| numbers.len() == count && words.len() == count;
    let mut a = Map::new();
    let action = match name.trim() {
        click @ ("click" | "right" | "middle" | "double" | "triple") => {
            let zoom = words.last().is_some_and(|w| w == "zoom");
            if numbers.len() != 2 || words.len() != 2 + usize::from(zoom) || texts.len() > 1 {
                return None;
            }
            a.insert("coordinate".into(), point(0));
            if let Some(label) = texts.first() {
                a.insert("target".into(), json!(label));
            }
            if zoom {
                a.insert("view".into(), json!("zoom"));
            }
            match click {
                "right" => "right_click",
                "middle" => "middle_click",
                "double" => "double_click",
                "triple" => "triple_click",
                _ => "left_click",
            }
        }
        "move" if all_numbers(2) && texts.is_empty() => {
            a.insert("coordinate".into(), point(0));
            "mouse_move"
        }
        "drag" if all_numbers(4) && texts.is_empty() => {
            a.insert("coordinate".into(), point(0));
            a.insert("coordinate2".into(), point(2));
            "left_click_drag"
        }
        "scroll" if (all_numbers(1) || all_numbers(3)) && texts.is_empty() && numbers[0] != 0.0 => {
            a.insert("pixels".into(), n(numbers[0]));
            if numbers.len() == 3 {
                a.insert("coordinate".into(), point(1));
            }
            "scroll"
        }
        "key" => {
            let keys: Vec<&String> = words.iter().chain(&texts).collect();
            if keys.is_empty() {
                return None;
            }
            a.insert("keys".into(), json!(keys));
            "key"
        }
        "type" if texts.len() == 1 && words.is_empty() => {
            a.insert("text".into(), json!(texts[0]));
            "type"
        }
        "wait" if all_numbers(1) && texts.is_empty() && numbers[0] >= 0.0 => {
            a.insert("time".into(), n(numbers[0]));
            "wait"
        }
        _ => return None,
    };
    if !held.is_empty() {
        a.insert("modifiers".into(), json!(held));
    }
    if sensitive {
        a.insert("sensitive".into(), json!(true));
    }
    a.insert("action".into(), json!(action));
    Some(Value::Object(a))
}

/// 从流式到达的原生参数 `{"program":"…` 里增量解出程序文本。
/// 开头不是这个形状时放弃（`rejected`），改走“参数收全后整体解析”的老路。
#[derive(Default)]
pub struct ProgramArg {
    at: usize,
    started: bool,
    pub closed: bool,
    pub rejected: bool,
}

impl ProgramArg {
    /// `args` 是目前收到的全部参数文本；返回新解出的部分
    pub fn feed(&mut self, args: &str) -> String {
        let mut out = String::new();
        if self.rejected || self.closed || (!self.started && !self.start(args)) {
            return out;
        }
        while let Some(c) = args[self.at..].chars().next() {
            match c {
                '"' => {
                    self.at += 1;
                    self.closed = true;
                    break;
                }
                '\\' => {
                    // 转义序列可能被分包切开：不完整就等下一段
                    let Some((decoded, used)) = escape(&args[self.at..]) else { break };
                    out.push(decoded);
                    self.at += used;
                }
                c => {
                    out.push(c);
                    self.at += c.len_utf8();
                }
            }
        }
        out
    }

    fn start(&mut self, args: &str) -> bool {
        let mut rest = args;
        for token in ["{", "\"program\"", ":", "\""] {
            rest = rest.trim_start();
            match rest.strip_prefix(token) {
                Some(r) => rest = r,
                None => {
                    self.rejected = !token.starts_with(rest);
                    return false;
                }
            }
        }
        self.at = args.len() - rest.len();
        self.started = true;
        true
    }
}

/// 一个完整的 JSON 转义 → (字符, 占用字节)
fn escape(s: &str) -> Option<(char, usize)> {
    let hex = |at: usize| u32::from_str_radix(s.get(at..at + 4)?, 16).ok();
    let simple = match *s.as_bytes().get(1)? {
        b'n' => '\n',
        b't' => '\t',
        b'r' => '\r',
        b'b' => '\u{8}',
        b'f' => '\u{c}',
        b'u' => {
            let high = hex(2)?;
            if !(0xD800..0xDC00).contains(&high) {
                return Some((char::from_u32(high).unwrap_or('\u{FFFD}'), 6));
            }
            if s.len() < 12 {
                return None;
            }
            let low = hex(8)?.checked_sub(0xDC00).filter(|l| *l < 0x400)?;
            return Some((char::from_u32(0x10000 + ((high - 0xD800) << 10) + low)?, 12));
        }
        _ => return s[1..].chars().next().map(|c| (c, 1 + c.len_utf8())),
    };
    Some((simple, 2))
}

/// 整段程序一次解析
pub fn read(program: &str) -> Vec<Step> {
    let (mut reader, mut out) = (Reader::default(), Vec::new());
    reader.feed(program, &mut out);
    reader.finish(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(s: &str) -> Value {
        match &read(s)[..] {
            [Step::Act(a)] => a.clone(),
            other => panic!("{s}: {other:?}"),
        }
    }

    #[test]
    fn every_event_maps_to_computer_use_arguments() {
        assert_eq!(act("«click!511,413»"), json!({ "action": "left_click", "coordinate": [511, 413] }));
        assert_eq!(act(r#"*click!5,6,"Pay, now>",(ctrl)"#), json!({ "action": "left_click", "coordinate": [5, 6], "target": "Pay, now>", "modifiers": ["ctrl"], "sensitive": true }));
        assert_eq!(act("double!1,2,zoom"), json!({ "action": "double_click", "coordinate": [1, 2], "view": "zoom" }));
        assert_eq!(act("drag!1,2,3,4")["coordinate2"], json!([3, 4]));
        assert_eq!(act("scroll!-3,500,400"), json!({ "action": "scroll", "pixels": -3, "coordinate": [500, 400] }));
        assert_eq!(act("key!ctrl,a")["keys"], json!(["ctrl", "a"]));
        assert_eq!(act(r#"key!ctrl,"+""#)["keys"], json!(["ctrl", "+"]));
        assert_eq!(act(r#"type!"a \"b\" >» \n中""#)["text"], "a \"b\" >» \n中");
        assert_eq!(act("wait!1.5")["time"], 1.5);
    }

    #[test]
    fn a_bad_event_stops_the_program() {
        for bad in ["click!1", "click!1,a", "click!1,2,3", "fly!1,2", "type!hello", r#"type!"open"#, "scroll!0", "key!", r#"type!"a"b"#, "click!1,2,(ctrl"] {
            let steps = read(&format!("{bad}>click!9,9"));
            assert!(matches!(&steps[..], [Step::Bad(_)]), "{bad}: {steps:?}");
        }
    }

    #[test]
    fn an_event_is_released_only_when_it_has_ended() {
        let (mut r, mut out) = (Reader::default(), Vec::new());
        r.feed("click!500,3", &mut out);
        assert!(out.is_empty(), "half a coordinate must never run");
        r.feed("00>click!1,", &mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn the_argument_string_decodes_across_any_split() {
        let args = serde_json::to_string(&json!({ "program": "type!\"中😀\\n\">click!1,2" })).unwrap().replace('中', "\\u4e2d").replace('😀', "\\ud83d\\ude00");
        for cut in (1..args.len()).filter(|&i| args.is_char_boundary(i)) {
            let mut arg = ProgramArg::default();
            let text = arg.feed(&args[..cut]) + &arg.feed(&args);
            assert_eq!(text, "type!\"中😀\\n\">click!1,2", "cut at {cut}");
            assert!(arg.closed);
        }
        let mut other = ProgramArg::default();
        assert!(other.feed(r#"{"arguments":{"program":"click!1,2"}}"#).is_empty() && other.rejected);
    }
}
