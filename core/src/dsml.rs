//! DeepSeek 原生 DSML 工具调用标记的解析。
//!
//! 即使请求里没有 `tools` 参数、提示词要求 `<tool_call>`，DeepSeek-V4.x 也可能在正文里输出原生标记：
//!
//! ```text
//! <｜｜DSML｜｜ calls>
//! <｜｜DSML｜｜ invoke name="computer_use">
//! <｜｜DSML｜｜ parameter name="action" string="true">terminate</｜｜DSML｜｜ parameter>
//! </｜｜DSML｜｜ invoke>
//! </｜｜DSML｜｜ calls>
//! ```
//!
//! 兼容：单/双（全角 `｜` 或半角 `|`）竖线；`calls` / `tool_calls` / `function_calls`；标签名前有无空格。
//! 格式依据官方 `encoding.py`（DeepSeek-V4.1）。
use serde_json::{Map, Value};

/// 一个 DSML 标签
pub(crate) struct Tag<'a> {
    pub close: bool,
    pub name: &'a str,
    pub attrs: &'a str,
    /// `>` 之后的下标
    pub end: usize,
}

pub(crate) enum Parsed<T> {
    Ready(T),
    /// 还需要更多数据
    Partial,
    /// 不是 DSML
    No,
}

fn is_pipe(c: char) -> bool {
    c == '｜' || c == '|'
}

/// 解析从 `<` 开始的 DSML 标签。
pub(crate) fn tag(s: &str) -> Parsed<Tag<'_>> {
    let Some(mut rest) = s.strip_prefix('<') else { return Parsed::No };
    let close = rest.starts_with('/');
    if close {
        rest = &rest[1..];
    }
    if rest.is_empty() {
        return Parsed::Partial;
    }
    let after = rest.trim_start_matches(is_pipe);
    if after.len() == rest.len() {
        return Parsed::No;
    }
    if after.len() < 4 {
        return if "DSML".starts_with(after) { Parsed::Partial } else { Parsed::No };
    }
    let Some(after) = after.strip_prefix("DSML") else { return Parsed::No };
    let body = after.trim_start_matches(is_pipe);
    if body.len() == after.len() {
        return if after.is_empty() { Parsed::Partial } else { Parsed::No };
    }
    // `>` 可能出现在引号里的属性值中
    let mut quoted = false;
    let Some(gt) = body.char_indices().find_map(|(i, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        (c == '>' && !quoted).then_some(i)
    }) else {
        return if body.len() > 400 { Parsed::No } else { Parsed::Partial };
    };
    let inner = body[..gt].trim();
    let (name, attrs) = inner.split_once(char::is_whitespace).unwrap_or((inner, ""));
    Parsed::Ready(Tag { close, name, attrs, end: s.len() - body.len() + gt + 1 })
}

/// 属性值：`name="…"`
fn attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let start = attrs.find(&format!("{key}=\""))? + key.len() + 2;
    let len = attrs[start..].find('"')?;
    Some(&attrs[start..start + len])
}

/// 从 `from` 起找下一个 DSML 标签，返回 (起点, 标签)。
fn next_tag(s: &str, from: usize) -> Parsed<(usize, Tag<'_>)> {
    let mut at = from;
    while let Some(i) = s[at..].find('<') {
        let p = at + i;
        match tag(&s[p..]) {
            Parsed::Ready(mut t) => {
                t.end += p;
                return Parsed::Ready((p, t));
            }
            Parsed::Partial => return Parsed::Partial,
            Parsed::No => at = p + 1,
        }
    }
    Parsed::Partial
}

fn decode(raw: &str, string: Option<&str>) -> Value {
    match string {
        Some("true") => Value::String(raw.into()),
        _ => serde_json::from_str(raw.trim()).unwrap_or_else(|_| Value::String(raw.into())),
    }
}

/// 解析结果：(工具名, 参数, 结束下标)
pub(crate) type Invoke = (String, Map<String, Value>, usize);

/// `s` 以 `invoke` 开标签起始。`complete_tail` = 流已结束且正常停止：
/// 允许缺少 `</invoke>`，但每个参数都必须已闭合。
pub(crate) fn invoke(s: &str, complete_tail: bool) -> Parsed<Invoke> {
    let open = match tag(s) {
        Parsed::Ready(t) if !t.close && t.name == "invoke" => t,
        Parsed::Ready(_) | Parsed::No => return Parsed::No,
        Parsed::Partial => return Parsed::Partial,
    };
    let Some(name) = attr(open.attrs, "name") else { return Parsed::No };
    let mut args = Map::new();
    let mut at = open.end;
    loop {
        let (start, t) = match next_tag(s, at) {
            Parsed::Ready(x) => x,
            _ => {
                // 流结束：剩下的只能是空白，否则说明参数被截断
                if complete_tail && !args.is_empty() && s[at..].trim().is_empty() {
                    return Parsed::Ready((name.into(), args, s.len()));
                }
                return Parsed::Partial;
            }
        };
        match (t.close, t.name) {
            (true, "invoke") => return Parsed::Ready((name.into(), args, t.end)),
            (false, "parameter") => {
                let Some(key) = attr(t.attrs, "name") else { return Parsed::No };
                let string = attr(t.attrs, "string");
                // 参数值一直到参数闭标签为止（值里可以含任意字符，包括 `<`）
                let mut from = t.end;
                let (value_end, after) = loop {
                    match next_tag(s, from) {
                        Parsed::Ready((p, c)) if c.close && c.name == "parameter" => break (p, c.end),
                        Parsed::Ready((_, c)) => from = c.end,
                        _ => return Parsed::Partial,
                    }
                };
                args.insert(key.into(), decode(&s[t.end..value_end], string));
                at = after;
            }
            // 下一个调用或外层结束：上一个缺了闭标签
            (false, "invoke") | (true, _) => {
                return Parsed::Ready((name.into(), args, start));
            }
            _ => at = t.end,
        }
    }
}

/// 正文里是否出现过 DSML 标记
pub fn contains(s: &str) -> bool {
    s.match_indices('<').any(|(i, _)| matches!(tag(&s[i..]), Parsed::Ready(_)))
}

/// 正文里可以展示给用户的长度：到第一个调用标记（`<tool_call>` 或 DSML，含被分包切开的半截标记）为止。
pub fn visible_len(s: &str) -> usize {
    const OPEN: &str = "<tool_call>";
    s.match_indices('<')
        .find(|&(i, _)| {
            let rest = &s[i..];
            rest.starts_with(OPEN) || OPEN.starts_with(rest) || !matches!(tag(rest), Parsed::No)
        })
        .map_or(s.len(), |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn block(p: &str, body: &str) -> String {
        body.replace("{p}", p)
    }

    #[test]
    fn parses_every_pipe_variant() {
        for p in ["｜", "｜｜", "|", "||"] {
            let text = block(p, "<{p}DSML{p} invoke name=\"computer_use\">\n<{p}DSML{p} parameter name=\"coordinate\" string=\"false\">[10, 20]</{p}DSML{p} parameter>\n<{p}DSML{p} parameter name=\"text\" string=\"true\">a <b> c</{p}DSML{p} parameter>\n</{p}DSML{p} invoke>");
            let Parsed::Ready((name, args, end)) = invoke(&text, false) else { panic!("{p}") };
            assert_eq!((name.as_str(), end), ("computer_use", text.len()));
            assert_eq!(Value::Object(args), json!({ "coordinate": [10, 20], "text": "a <b> c" }));
        }
    }

    #[test]
    fn partial_data_waits_and_truncated_values_never_run() {
        let text = "<｜DSML｜ invoke name=\"x\">\n<｜DSML｜ parameter name=\"a\" string=\"true\">rm -rf";
        assert!(matches!(invoke(text, false), Parsed::Partial));
        assert!(matches!(invoke(text, true), Parsed::Partial));
        let closed = format!("{text}</｜DSML｜ parameter>\n");
        assert!(matches!(invoke(&closed, false), Parsed::Partial));
        assert!(matches!(invoke(&closed, true), Parsed::Ready(_)));
    }

    #[test]
    fn visible_text_stops_before_markup() {
        assert_eq!(visible_len("Action: 好\n<tool"), "Action: 好\n".len());
        assert_eq!(visible_len("Action: go <｜｜DS"), "Action: go ".len());
        assert_eq!(visible_len("a < b and <div>"), "a < b and <div>".len());
        assert_eq!(visible_len("x <｜DSML｜ calls>"), 2);
    }
}
