//! 模型事件与 SSE 增量解析（Windows 程序与浏览器模拟器编译的是同一份）。
use crate::stream;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Debug)]
pub enum Ev {
    Reasoning(String),
    Text(String),
    Pending,
    Tool(Value),
    Usage([u64; 5]),
    Done(String),
    Error(u32, String),
}

/// 流式增量累积；某个工具调用的参数一完整就立刻交出（边生成边执行）。
#[derive(Default)]
pub struct Sse {
    /// 补造调用 id 用的时间戳（由调用方给出，核心库不读系统时钟）
    pub stamp: u64,
    calls: Vec<(String, String, String, bool)>,
    finish: String,
    /// `act` 调用里已经交出去的步骤数
    released: HashMap<usize, usize>,
}

impl Sse {
    pub fn new(stamp: u64) -> Self {
        Sse { stamp, ..Default::default() }
    }

    /// `act` 的步骤写完一个就交出一个：模型还在思考后续步骤时，前面的已经在执行。
    fn steps(&mut self, i: usize) -> Vec<Ev> {
        let c = &mut self.calls[i];
        if c.0.is_empty() {
            c.0 = format!("call_{i}_{}", self.stamp);
        }
        let steps = stream::complete_steps(&c.2);
        let done = self.released.entry(i).or_default();
        let out = steps.iter().enumerate().skip(*done).map(|(n, s)| Ev::Tool(stream::step_to_call(&c.0, n, s))).collect();
        *done = (*done).max(steps.len());
        out
    }

    fn complete(&mut self, upto: usize) -> Vec<Ev> {
        let mut out = Vec::new();
        for i in 0..upto.min(self.calls.len()) {
            if !self.calls[i].3 && self.calls[i].1 == "act" {
                out.extend(self.steps(i));
                if self.released.get(&i).copied().unwrap_or(0) > 0 {
                    self.calls[i].3 = true;
                }
            }
            let c = &mut self.calls[i];
            if !c.3 && !c.1.is_empty() {
                let args = if c.2.trim().is_empty() { "{}".to_string() } else { c.2.clone() };
                if serde_json::from_str::<Value>(&args).is_ok() {
                    c.3 = true;
                    let id = if c.0.is_empty() { format!("call_{i}_{}", self.stamp) } else { c.0.clone() };
                    out.push(Ev::Tool(json!({ "id": id, "type": "function", "function": { "name": c.1, "arguments": args } })));
                }
            }
        }
        out
    }

    pub fn feed(&mut self, data: &str) -> Vec<Ev> {
        if data == "[DONE]" {
            return self.close();
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { return vec![] };
        if let Some(e) = v.get("error") {
            return vec![Ev::Error(e["status"].as_u64().unwrap_or(0) as u32, e["message"].as_str().unwrap_or("server error").into())];
        }
        let mut out = Vec::new();
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        if let Some(t) = delta["reasoning_content"].as_str().or(delta["reasoning"].as_str()).filter(|t| !t.is_empty()) {
            out.push(Ev::Reasoning(t.into()));
        }
        if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            out.push(Ev::Text(t.into()));
        }
        for tc in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = tc["index"].as_u64().unwrap_or(0) as usize;
            if index >= 64 {
                continue;
            }
            if index >= self.calls.len() {
                out.extend(self.complete(self.calls.len()));
                self.calls.resize(index + 1, Default::default());
                out.push(Ev::Pending);
            }
            let c = &mut self.calls[index];
            if let Some(id) = tc["id"].as_str().filter(|s| !s.is_empty()) {
                c.0 = id.into();
            }
            if let Some(n) = tc["function"]["name"].as_str().filter(|s| !s.is_empty()) {
                c.1 = n.into();
            }
            if let Some(a) = tc["function"]["arguments"].as_str() {
                c.2.push_str(a);
                if c.1 == "act" {
                    if a.contains('}') {
                        out.extend(self.steps(index));
                    }
                } else if a.trim_end().ends_with('}') {
                    out.extend(self.complete(index + 1));
                }
            }
        }
        if let Some(f) = choice["finish_reason"].as_str() {
            self.finish = f.into();
            // 长度截断时残缺命令绝不执行
            if f != "length" {
                out.extend(self.complete(self.calls.len()));
            }
        }
        if v["usage"].is_object() {
            let u = &v["usage"];
            let n = |x: &Value| x.as_u64().unwrap_or(0);
            out.push(Ev::Usage([
                n(&u["total_tokens"]),
                n(&u["prompt_tokens_details"]["cached_tokens"]),
                n(&u["prompt_tokens"]),
                n(&u["completion_tokens"]),
                n(&u["prompt_tokens_details"]["cache_creation_input_tokens"]),
            ]));
        }
        out
    }

    pub fn close(&mut self) -> Vec<Ev> {
        if self.finish.is_empty() {
            return vec![Ev::Error(0, "Response stream ended early".into())];
        }
        vec![Ev::Done(self.finish.clone())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_runs_when_arguments_complete_and_not_when_truncated() {
        let mut s = Sse::default();
        let ev = s.feed(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"click","arguments":"{\"x\":1}"}}]}}]}"#);
        assert!(ev.iter().any(|e| matches!(e, Ev::Tool(_))));
        let mut s = Sse::default();
        s.feed(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"run_powershell","arguments":"{\"command\":\"Remove"}}]},"finish_reason":"length"}]}"#);
        assert!(s.close().iter().all(|e| !matches!(e, Ev::Tool(_))));
    }

    #[test]
    fn batch_steps_are_released_while_the_reply_is_still_streaming() {
        let mut s = Sse::default();
        let ev = s.feed(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"act","arguments":"{\"steps\":[{\"do\":\"click\",\"x\":1},"}}]}}]}"#);
        assert_eq!(ev.iter().filter(|e| matches!(e, Ev::Tool(_))).count(), 1);
        let ev = s.feed(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"do\":\"wait\",\"ms\":5}]}"}}]},"finish_reason":"tool_calls"}]}"#);
        assert_eq!(ev.iter().filter(|e| matches!(e, Ev::Tool(_))).count(), 1);
    }
}
