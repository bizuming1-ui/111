//! “一边思考一边执行”与“桌面视频流”的纯逻辑部分。
//! Windows 程序与浏览器模拟器编译的是同一份代码。
use serde_json::{Value, json};

/// `act` 批量动作里允许出现的步骤（危险或需要读结果的工具仍需单独调用）。
pub const STEP_TOOLS: &[&str] = &["click", "hover", "type_text", "press_keys", "scroll", "drag", "open_app", "focus_window", "wait", "wait_for", "zoom", "observe"];

/// 从尚未写完的 `{"steps":[{…},{…` 里取出所有已经完整的步骤对象。
pub fn complete_steps(partial: &str) -> Vec<String> {
    let bytes = partial.as_bytes();
    let (mut depth, mut in_string, mut escaped) = (0i32, false, false);
    let (mut string_start, mut last_key) = (0usize, "");
    let (mut in_steps, mut object_start) = (false, None);
    let mut out = Vec::new();
    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
                if depth == 1 {
                    last_key = &partial[string_start..i];
                }
            }
            continue;
        }
        match b {
            b'"' => {
                in_string = true;
                string_start = i + 1;
            }
            b'[' | b'{' => {
                if b == b'[' && depth == 1 && last_key == "steps" {
                    in_steps = true;
                }
                if b == b'{' && in_steps && depth == 2 {
                    object_start = Some(i);
                }
                depth += 1;
            }
            b']' | b'}' => {
                depth -= 1;
                if b == b'}' && in_steps && depth == 2 && let Some(start) = object_start.take() {
                    out.push(partial[start..=i].to_string());
                }
                if b == b']' && in_steps && depth == 1 {
                    break;
                }
            }
            _ => {}
        }
    }
    out
}

/// 一个步骤对象 → (工具名, 参数)。不认识的步骤返回 None。
pub fn step_call(step: &str) -> Option<(String, String)> {
    let Value::Object(mut args) = serde_json::from_str::<Value>(step).ok()? else { return None };
    let name = args.remove("do")?.as_str()?.to_string();
    STEP_TOOLS.contains(&name.as_str()).then(|| (name, Value::Object(args).to_string()))
}

/// 第 `index` 个步骤展开成独立的工具调用：沿用既有的确认、接管、复核流水线。
pub fn step_to_call(id: &str, index: usize, step: &str) -> Value {
    let (name, args) = step_call(step).unwrap_or_else(|| ("act".into(), step.to_string()));
    json!({ "id": format!("{id}_s{index}"), "type": "function", "function": { "name": name, "arguments": args } })
}

/// 一次性（非流式）返回的 `act` 调用展开；不是 `act` 或没有步骤时原样返回。
pub fn expand(call: &Value) -> Vec<Value> {
    if call["function"]["name"] != "act" {
        return vec![call.clone()];
    }
    let raw = call["function"]["arguments"].as_str().unwrap_or("");
    let id = call["id"].as_str().unwrap_or("act");
    let steps = complete_steps(raw);
    if steps.is_empty() {
        return vec![call.clone()];
    }
    steps.iter().enumerate().map(|(i, s)| step_to_call(id, i, s)).collect()
}

/// 哪些模型接受 `{"type":"video"}` 帧序列。
pub fn accepts_video(model: &str, engine: &str) -> bool {
    let m = model.to_lowercase();
    engine == "bailian" && !m.contains("realtime") && !m.contains("omni") && ["qwen3.5", "qwen3.6", "qwen3.7", "qwen3.8", "qwen4", "-vl"].iter().any(|p| m.contains(p))
}

#[derive(Debug, PartialEq)]
pub struct Clip {
    /// 依次选中的帧（下标可重复：画面静止的时段）
    pub frames: Vec<usize>,
    /// 告诉模型相邻帧相隔 1/fps 秒
    pub fps: f64,
}

/// 接口要求帧列表至少 4 张。
pub const MIN_CLIP: usize = 4;

/// `times` 是各个“画面发生变化”的帧的时间（毫秒，递增）。在 [首帧, now] 上等间隔取样，
/// 让模型看到真实的时间节奏。画面从未变化时返回 None（只发截图即可）。
pub fn sample_clip(times: &[u64], now: u64, max: usize) -> Option<Clip> {
    if times.len() < 2 || max < MIN_CLIP {
        return None;
    }
    let start = times[0];
    let end = now.max(*times.last()?);
    let span = end.saturating_sub(start);
    if span == 0 {
        return None;
    }
    // 约每 250 ms 一帧，上限 max；太长的过程自动拉大间隔
    let count = ((span as usize).div_ceil(250) + 1).clamp(MIN_CLIP, max);
    let frames: Vec<usize> = (0..count)
        .map(|i| {
            let t = start + span * i as u64 / (count as u64 - 1);
            times.partition_point(|&x| x <= t).saturating_sub(1)
        })
        .collect();
    let fps = ((count - 1) as f64 * 1000.0 / span as f64).clamp(0.1, 10.0);
    Some(Clip { frames, fps: (fps * 100.0).round() / 100.0 })
}

/// 视频片段的消息部件（百炼 OpenAI 兼容格式）。
pub fn video_part(jpegs: &[&str], fps: f64) -> Value {
    json!({ "type": "video", "video": jpegs.iter().map(|j| format!("data:image/jpeg;base64,{j}")).collect::<Vec<_>>(), "fps": fps })
}

/// 接口拒绝视频时去掉视频部件，保留截图后重发。返回是否改动过。
pub fn strip_video(messages: &mut [Value]) -> bool {
    let mut removed = false;
    for m in messages {
        if let Some(parts) = m.get_mut("content").and_then(Value::as_array_mut) {
            let before = parts.len();
            parts.retain(|p| p["type"] != "video");
            removed |= parts.len() != before;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_released_one_by_one_while_streaming() {
        let full = r#"{"steps":[{"do":"click","x":1,"y":2,"target":"a } ] \" b"},{"do":"press_keys","keys":["enter"]}]}"#;
        let mut seen = 0;
        let mut at = Vec::new();
        for end in 1..=full.len() {
            let n = complete_steps(&full[..end]).len();
            if n > seen {
                seen = n;
                at.push(end);
            }
        }
        assert_eq!(seen, 2);
        assert!(at[0] < full.len() - 30, "first step must be available before the reply ends");
        let calls = expand(&json!({ "id": "c", "function": { "name": "act", "arguments": full } }));
        assert_eq!(calls[0]["function"]["name"], "click");
        assert_eq!(calls[1]["id"], "c_s1");
        assert!(calls[1]["function"]["arguments"].as_str().unwrap().contains("enter"));
    }

    #[test]
    fn dangerous_tools_cannot_hide_in_a_batch() {
        assert!(step_call(r#"{"do":"run_powershell","command":"rm x"}"#).is_none());
        let c = step_to_call("c", 0, r#"{"do":"run_powershell"}"#);
        assert_eq!(c["function"]["name"], "act");
    }

    #[test]
    fn clip_keeps_real_time_spacing() {
        assert_eq!(sample_clip(&[100], 5000, 8), None);
        let c = sample_clip(&[0, 900, 1000], 2000, 8).unwrap();
        assert_eq!(c.frames.len(), 8);
        assert_eq!(c.frames.first(), Some(&0));
        assert_eq!(c.frames.last(), Some(&2));
        assert_eq!(c.fps, 3.5);
        assert_eq!(sample_clip(&[0, 50], 100, 8).unwrap().frames.len(), 4);
    }

    #[test]
    fn video_only_for_models_that_take_it() {
        assert!(accepts_video("qwen3.8-flash", "bailian"));
        assert!(!accepts_video("qwen3.8-omni-flash-realtime", "bailian"));
        assert!(!accepts_video("qwen4-35b-a3b", "local"));
        let mut m = vec![json!({ "role": "user", "content": [{ "type": "text", "text": "t" }, video_part(&["a", "b", "c", "d"], 2.0)] })];
        assert!(strip_video(&mut m));
        assert_eq!(m[0]["content"].as_array().unwrap().len(), 1);
    }
}

/// 去掉显式缓存标记（服务端拒绝或自建服务时）。
pub fn strip_cache_marks(messages: &mut [Value]) -> bool {
    let mut removed = false;
    for m in messages {
        let Some(parts) = m.get_mut("content").and_then(Value::as_array_mut) else { continue };
        let mut hit = false;
        for p in parts.iter_mut() {
            if let Some(o) = p.as_object_mut() {
                hit |= o.remove("cache_control").is_some();
            }
        }
        if hit {
            removed = true;
            if parts.len() == 1 && parts[0]["type"] == "text" {
                let t = parts[0]["text"].clone();
                m["content"] = t;
            }
        }
    }
    removed
}
