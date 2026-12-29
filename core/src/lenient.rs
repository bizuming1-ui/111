//! 容错归一化：把模型偶尔写错形状的调用还原成唯一的规范形式。
//! 依据真实运行日志：`arguments` 里又套一层 `arguments`、`action:"click"` 配 `x/y`、
//! 坐标写成字符串 / 框 / 定位标记、少写一个 `]`。
//! 原则：只整理结构，绝不猜测模型没给出的坐标、动作或被截断的内容。
use serde_json::{Map, Value, json};

/// 反馈给模型的正确写法
pub const EXAMPLE: &str = r#"<tool_call>{"name":"computer_use","arguments":{"action":"left_click","coordinate":[500,300],"target":"label"}}</tool_call>"#;

const WRAPPERS: [&str; 5] = ["arguments", "parameters", "args", "input", "params"];

fn as_object(v: &Value) -> Option<Map<String, Value>> {
    match v {
        Value::Object(m) => Some(m.clone()),
        Value::String(s) => match serde_json::from_str::<Value>(s.trim()) {
            Ok(Value::Object(m)) => Some(m),
            _ => None,
        },
        _ => None,
    }
}

/// 剥掉多余的包装层：`{"arguments":{…}}`、`{"name":…,"arguments":…}`。
pub fn unwrap_call(name: &str, args: Value) -> (String, Value) {
    let mut name = name.trim().to_string();
    let mut map = match as_object(&args) {
        Some(m) => m,
        None => return (name, args),
    };
    for _ in 0..4 {
        // `open_app` 自己就有一个叫 `arguments` 的命令行参数
        if name == "open_app" && map.contains_key("target") {
            break;
        }
        let Some(key) = WRAPPERS.iter().find(|k| map.get(**k).is_some_and(|v| as_object(v).is_some())) else { break };
        // `delegate` 等工具没有同名参数；外层只允许再带 name / action 等少量字段
        let inner = as_object(&map[*key]).unwrap_or_default();
        let inner_name = map.get("name").and_then(Value::as_str).map(str::to_string);
        map.remove(*key);
        map.remove("name");
        // 外层其余字段保留（内层优先）
        let mut merged = inner;
        for (k, v) in std::mem::take(&mut map) {
            merged.entry(k).or_insert(v);
        }
        map = merged;
        if let Some(n) = inner_name.filter(|n| !n.is_empty()) {
            name = n;
        }
    }
    (name, Value::Object(map))
}

/// 从任意文字里抽出数字（忽略 `<…>` 定位标记与括号）
fn numbers(s: &str) -> Option<Vec<f64>> {
    let mut out = Vec::new();
    let mut in_tag = false;
    let mut word = String::new();
    for c in s.chars().chain(std::iter::once(' ')) {
        if c == '<' {
            in_tag = true;
        }
        if !in_tag && (c.is_ascii_digit() || c == '.' || c == '-') {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            out.push(word.parse().ok()?);
            word.clear();
        }
        if c == '>' {
            in_tag = false;
        } else if !in_tag && !(c.is_whitespace() || "[](){},;，".contains(c)) {
            // 出现其他文字：这不是坐标
            return None;
        }
    }
    Some(out)
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).filter(|n| n.is_finite())
}

/// 坐标：`[x,y]`、`[[x,y]]`、框 `[x1,y1,x2,y2]`（取中心）、`{"x":..,"y":..}`、字符串及定位标记。
pub fn point(v: &Value) -> Option<(f64, f64)> {
    let pick = |n: &[f64]| match n {
        [x, y] => Some((*x, *y)),
        [x1, y1, x2, y2] if x2 >= x1 && y2 >= y1 => Some((((x1 + x2) / 2.0).round(), ((y1 + y2) / 2.0).round())),
        _ => None,
    };
    match v {
        Value::Array(a) if a.len() == 1 => point(&a[0]),
        Value::Array(a) => pick(&a.iter().map(number).collect::<Option<Vec<_>>>()?),
        Value::Object(m) => Some((number(m.get("x")?)?, number(m.get("y")?)?)),
        Value::String(s) => pick(&numbers(s)?),
        _ => None,
    }
}

/// 从一段回答里读出 `{"found":true,"x":…,"y":…}`；模型改用工具调用格式回答时读它的 `coordinate`。
pub fn located(reply: &str) -> Option<(f64, f64)> {
    let v = repair_json(&reply[reply.find('{')?..=reply.rfind('}')?])?;
    if v["found"] == false {
        return None;
    }
    let map = v.get("arguments").unwrap_or(&v).as_object()?;
    coordinate(map).filter(|(x, y)| (0.0..=1000.0).contains(x) && (0.0..=1000.0).contains(y))
}

/// 一次调用的主坐标，依次尝试常见字段名。
pub fn coordinate(a: &Map<String, Value>) -> Option<(f64, f64)> {
    for k in ["coordinate", "point", "position", "coord", "start_box", "box"] {
        if let Some(p) = a.get(k).and_then(point) {
            return Some(p);
        }
    }
    if let (Some(x), Some(y)) = (a.get("x").and_then(number), a.get("y").and_then(number)) {
        return Some((x, y));
    }
    // `"x": [480, 320]` 或 `"x": "480,320"`
    a.get("x").filter(|_| !a.contains_key("y")).and_then(point)
}

/// 动作别名 → 规范动作名
pub fn action_name(raw: &str) -> String {
    let a = raw.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    match a.as_str() {
        "tap" | "leftclick" | "single_click" => "left_click",
        "doubleclick" | "double_left_click" => "double_click",
        "rightclick" => "right_click",
        "move" | "move_mouse" | "move_to" | "moveto" => "mouse_move",
        "drag_and_drop" | "left_drag" => "left_click_drag",
        "keypress" | "send_keys" | "key_press" | "press_key" | "keyboard" => "key",
        "type_text" | "input" | "input_text" => "type",
        "press_keys" => "key",
        "done" | "finish" | "complete" => "terminate",
        _ => return a,
    }
    .into()
}

/// 补齐缺失的 `]` `}`、去掉多余逗号后解析。停在字符串中间视为截断，不修。
pub fn repair_json(s: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str(s) {
        return Some(v);
    }
    let mut out = String::with_capacity(s.len() + 8);
    let mut stack = Vec::new();
    let (mut string, mut escape) = (false, false);
    let drop_comma = |out: &mut String| {
        let len = out.trim_end().len();
        if out[..len].ends_with(',') {
            out.truncate(len - 1);
        }
    };
    for c in s.trim().chars() {
        if string {
            out.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                string = false;
            }
            continue;
        }
        match c {
            '"' => string = true,
            '{' => stack.push('}'),
            '[' => stack.push(']'),
            '}' | ']' => {
                if !stack.contains(&c) {
                    continue; // 多出来的闭括号
                }
                drop_comma(&mut out);
                while let Some(top) = stack.pop() {
                    if top == c {
                        break;
                    }
                    out.push(top);
                }
            }
            _ => {}
        }
        out.push(c);
    }
    if string || out.trim_end().ends_with(':') {
        return None;
    }
    drop_comma(&mut out);
    out.extend(stack.iter().rev());
    serde_json::from_str(&out).ok()
}

/// 写进对话历史的规范形式：模型永远只看到正确的写法，不会被自己（或本地转换）的写法带偏。
pub fn canonical(name: &str, args: &Value) -> Value {
    let (name, args) = unwrap_call(name, args.clone());
    let Value::Object(mut a) = args else { return json!({ "name": name, "arguments": {} }) };
    let click = matches!(name.as_str(), "click" | "left_click" | "double_click" | "triple_click" | "right_click" | "middle_click" | "tap");
    let name = if click || name == "computer_use" {
        let action = a.get("action").and_then(Value::as_str).map(action_name).filter(|s| !s.is_empty());
        let action = action.unwrap_or_else(|| {
            if name != "click" && name != "computer_use" {
                return action_name(&name);
            }
            match (a.get("button").and_then(Value::as_str), a.get("count").and_then(Value::as_i64)) {
                (Some("right"), _) => "right_click",
                (Some("middle"), _) => "middle_click",
                (_, Some(2)) => "double_click",
                (_, Some(3)) => "triple_click",
                _ => "left_click",
            }
            .into()
        });
        let action = if action == "click" { "left_click".into() } else { action };
        a.remove("button");
        a.remove("count");
        if let Some((x, y)) = coordinate(&a).filter(|_| !a.contains_key("coordinates")) {
            for k in ["x", "y", "point", "position", "coord", "start_box", "box"] {
                a.remove(k);
            }
            let n = |v: f64| if v.fract() == 0.0 { json!(v as i64) } else { json!(v) };
            a.insert("coordinate".into(), json!([n(x), n(y)]));
        }
        a.insert("action".into(), json!(action));
        "computer_use".to_string()
    } else {
        name
    };
    json!({ "name": name, "arguments": a })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_the_double_nesting_seen_in_the_real_log() {
        let inner = json!({ "action": "left_click", "coordinate": [1, 2] });
        for wrapped in [
            json!({ "arguments": inner }),
            json!({ "arguments": { "arguments": inner } }),
            json!({ "name": "computer_use", "arguments": inner }),
            json!({ "arguments": inner.to_string() }),
        ] {
            assert_eq!(unwrap_call("computer_use", wrapped), ("computer_use".into(), inner.clone()));
        }
    }

    #[test]
    fn open_app_command_line_arguments_are_not_a_wrapper() {
        let a = json!({ "target": "app", "arguments": "{\"k\":1}" });
        assert_eq!(unwrap_call("open_app", a.clone()), ("open_app".into(), a));
    }

    #[test]
    fn reads_every_coordinate_shape_and_rejects_non_coordinates() {
        for v in [json!([10, 20]), json!([[10, 20]]), json!("[10, 20]"), json!("10,20"), json!({ "x": 10, "y": "20" }), json!([0, 10, 20, 30]), json!("<｜point｜>[[10,20]]<｜/point｜>")] {
            assert_eq!(point(&v), Some((10.0, 20.0)), "{v}");
        }
        for v in [json!(965), json!([965]), json!("search box 2"), json!([1, 2, 3])] {
            assert_eq!(point(&v), None, "{v}");
        }
    }

    #[test]
    fn repairs_brackets_but_never_truncated_strings() {
        assert_eq!(repair_json(r#"{"c":{"a":[1,2},"b":1,}"#), Some(json!({ "c": { "a": [1, 2] }, "b": 1 })));
        assert_eq!(repair_json(r#"{"command":"rm -rf"#), None);
        assert_eq!(repair_json(r#"{"a":"#), None);
    }

    #[test]
    fn refine_answers_are_read_as_normalized_coordinates() {
        assert_eq!(located(r#"{"found":true,"x":500,"y":250}"#), Some((500.0, 250.0)));
        assert_eq!(located("<tool_call>\n{\"name\":\"computer_use\",\"arguments\":{\"action\":\"left_click\",\"coordinate\":[10,20]}}\n</tool_call>"), Some((10.0, 20.0)));
        assert_eq!(located(r#"{"found":false}"#), None);
        assert_eq!(located(r#"{"found":true,"x":1500,"y":2}"#), None);
        assert_eq!(located("not visible"), None);
    }

    #[test]
    fn history_is_always_canonical() {
        assert_eq!(canonical("click", &json!({ "x": 5, "y": 6, "count": 2 })), json!({ "name": "computer_use", "arguments": { "action": "double_click", "coordinate": [5, 6] } }));
        assert_eq!(canonical("open_app", &json!({ "arguments": { "target": "calc" } })), json!({ "name": "open_app", "arguments": { "target": "calc" } }));
    }
}
