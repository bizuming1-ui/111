//! 会话配置协商：把指令、人设、工具表交给 MOSS，并保证任何拒绝都有出路。
//!
//! 服务端只回一句“哪个字段不合法”，不说哪个工具、哪条限制。协商顺序：
//! 1. 整表：原样 → 精简参数结构 → 不带参数结构；
//! 2. 仍被拒：先确认服务端接不接受自定义工具，再分组二分，定位出问题的工具，
//!    对它改名（`pc_` 前缀，收到调用时还原）或压缩说明，仍不行才舍弃；
//! 3. 工具完全不可用：改用“文本动作”，模型直接输出 JSON，程序照样执行。
use crate::moss::{INSTRUCTION_LIMIT, PREFIX, TEXT_LIMIT, cut};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// 会话指令的逐级长度上限
const LIMITS: [usize; 3] = [INSTRUCTION_LIMIT, TEXT_LIMIT, 3900];
/// 少了这两个就无法完成任务
const REQUIRED: [&str; 2] = ["task_done", "click"];
/// 分组定位时的先后：服务端有总量限制时，先保住最常用的
const PRIORITY: [&str; 17] = ["task_done", "click", "type_text", "press_keys", "open_app", "observe", "wait", "scroll", "ask_user", "zoom", "drag", "focus_window", "list_windows", "hover", "wait_for", "run_powershell", "act"];
/// 压缩说明的级别
const COMPACT: u8 = 3;

/// 一个工具以什么形状注册。`level`：0 原样，1 精简参数结构，2 不带参数结构，3 再压缩说明。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub alias: bool,
    pub level: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Toolset {
    /// 全部原样注册
    #[default]
    Full,
    /// 按清单注册（降级、改名或舍弃过）
    Custom { list: Vec<Entry> },
    /// 服务端不接受自定义工具：模型在回复里直接写 JSON 动作
    Text,
}

/// 服务端接受过的配置形状。程序会保存下来，下次一次通过。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub limit: usize,
    pub persona: bool,
    pub tools: Toolset,
}

impl Default for Profile {
    fn default() -> Self {
        Profile { limit: LIMITS[0], persona: true, tools: Toolset::Full }
    }
}

impl Profile {
    pub fn text_tools(&self) -> bool {
        self.tools == Toolset::Text
    }

    /// 给人看的一句话：注册了多少工具、改了什么。
    pub fn summary(&self, tools: &[Value]) -> String {
        let names = |list: &[&str]| list.join(", ");
        match &self.tools {
            Toolset::Full => format!("{} tools registered", tools.len()),
            Toolset::Text => "text actions (server accepts no custom tools)".into(),
            Toolset::Custom { list } => {
                let mut out = format!("{} of {} tools registered", list.len(), tools.len());
                let renamed: Vec<&str> = list.iter().filter(|e| e.alias).map(|e| e.name.as_str()).collect();
                if !renamed.is_empty() {
                    out += &format!("; renamed: {}", names(&renamed));
                }
                let reduced = list.iter().filter(|e| e.level > 0).count();
                if reduced > 0 {
                    out += &format!("; simplified: {reduced}");
                }
                let missing: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).filter(|n| !list.iter().any(|e| e.name == *n)).collect();
                if !missing.is_empty() {
                    out += &format!("; unavailable: {}", names(&missing));
                }
                out
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Rejected {
    /// `instructions` 或 `tools`
    pub field: &'static str,
    pub reason: String,
}

fn persona(tools: bool) -> Value {
    // 无工具的旁路会话（复核、子任务）要给完整文字回答
    let prompt = if tools { "You are Nimbus, a silent computer-use agent. Act through tool calls; keep any spoken words to a few syllables." } else { "Answer the request directly and completely. No small talk." };
    json!({ "name": "Nimbus", "prompt": prompt })
}

fn name(t: &Value) -> &str {
    t["name"].as_str().unwrap_or("")
}

fn first_sentence(text: &str, max: usize) -> String {
    text.split(". ").next().unwrap_or("").chars().take(max).collect()
}

/// `name: type (required)` 列表
fn arguments(t: &Value, detail: bool) -> Vec<String> {
    let required: Vec<&str> = t["parameters"]["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    t["parameters"]["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, p)| {
            let mut hint = format!("{name}: {}", p["type"].as_str().unwrap_or("string"));
            if required.contains(&name.as_str()) {
                hint += " (required)";
            }
            if let Some(values) = p["enum"].as_array().or_else(|| p["items"]["enum"].as_array()) {
                hint += &format!(" one of {}", values.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("|"));
            }
            if detail && let Some(d) = p["description"].as_str() {
                hint += &format!(" - {d}");
            }
            hint
        })
        .collect()
}

/// 按级别生成一个工具定义。去掉的 `enum`、`description` 写进说明，模型仍看得到。
fn shape(t: &Value, level: u8) -> Value {
    if level == 0 {
        return t.clone();
    }
    let description = t["description"].as_str().unwrap_or("");
    let hints = arguments(t, level < COMPACT);
    let mut text = if level >= COMPACT { first_sentence(description, 120) } else { description.to_string() };
    if !hints.is_empty() {
        text += &format!("\nArguments: {}", hints.join("; "));
    }
    if level >= COMPACT {
        text = text.chars().take(190).collect();
    }
    let mut out = json!({ "type": "function", "name": t["name"], "description": text });
    if level == 1 {
        let mut properties = serde_json::Map::new();
        for (name, p) in t["parameters"]["properties"].as_object().into_iter().flatten() {
            let kind = p["type"].as_str().unwrap_or("string");
            let mut plain = json!({ "type": kind });
            if kind == "array" {
                plain["items"] = json!({ "type": p["items"]["type"].as_str().unwrap_or("string") });
            }
            properties.insert(name.clone(), plain);
        }
        let mut parameters = json!({ "type": "object", "properties": properties });
        if t["parameters"]["required"].as_array().is_some_and(|r| !r.is_empty()) {
            parameters["required"] = t["parameters"]["required"].clone();
        }
        out["parameters"] = parameters;
    }
    out
}

fn render(tools: &[Value], list: &[Entry]) -> Value {
    list.iter()
        .filter_map(|e| {
            let mut out = shape(tools.iter().find(|t| name(t) == e.name)?, e.level);
            if e.alias {
                out["name"] = json!(format!("{PREFIX}{}", e.name));
            }
            Some(out)
        })
        .collect()
}

fn registered(tools: &[Value], set: &Toolset) -> Option<Value> {
    match set {
        Toolset::Full => Some(json!(tools)),
        Toolset::Custom { list } => Some(render(tools, list)),
        Toolset::Text => None,
    }
}

/// 文本动作模式追加到会话指令末尾的说明。
fn catalog(tools: &[Value]) -> String {
    let mut out = String::from("\n\n[Tool protocol]\nNative tool calls are unavailable in this session. To act, reply ONLY with JSON objects, one per action, nothing else, e.g. {\"do\":\"click\",\"x\":500,\"y\":300,\"target\":\"OK\"}. \"do\" is the action name. Actions:\n");
    for t in tools.iter().filter(|t| name(t) != "act") {
        out += &format!("- {} ({}): {}\n", name(t), arguments(t, false).join("; "), first_sentence(t["description"].as_str().unwrap_or(""), 90));
    }
    out
}

fn instructions_for(base: &str, limit: usize, tools: &[Value], text: bool) -> String {
    if !text || tools.is_empty() {
        return cut(base, limit);
    }
    let extra = catalog(tools);
    cut(base, limit.saturating_sub(extra.chars().count()).max(1000)) + &extra
}

/// 会话配置协商。通常一次完整配置就被接受；被拒时按字段拆开定位。
/// 只发 `persona`、`instructions`、`tools`。
///
/// `apply` 发送一条 `session.update` 的 `session` 对象并等回执：`Ok(None)` 为接受，`Ok(Some(原因))` 为拒绝。
/// `profile` 传入起点，成功时改为实际被接受的形状。返回值是降级说明（空 = 原样接受）。
pub fn configure<E>(instructions: &str, tools: &[Value], profile: &mut Profile, mut apply: impl FnMut(Value) -> Result<Option<String>, E>) -> Result<Result<Vec<String>, Rejected>, E> {
    let text_mode = profile.text_tools() && !tools.is_empty();
    let mut full = json!({ "instructions": instructions_for(instructions, profile.limit, tools, text_mode) });
    if profile.persona {
        full["persona"] = persona(!tools.is_empty());
    }
    if !tools.is_empty() {
        full["tools"] = registered(tools, &profile.tools).unwrap_or_else(|| json!([]));
    }
    let Some(first) = apply(full)? else { return Ok(Ok(Vec::new())) };
    let mut notes = vec![format!("combined settings rejected: {first}")];

    // 指令：必需。太长就缩短（安全规则在开头部分，缩短后仍保留）
    let mut reason = first;
    let mut accepted = false;
    for limit in LIMITS.into_iter().filter(|&l| l <= profile.limit) {
        match apply(json!({ "instructions": instructions_for(instructions, limit, tools, text_mode) }))? {
            None => {
                if limit < LIMITS[0] {
                    notes.push(format!("instructions limited to {limit} characters"));
                }
                (profile.limit, accepted) = (limit, true);
                break;
            }
            Some(e) => reason = e,
        }
    }
    if !accepted {
        return Ok(Err(Rejected { field: "instructions", reason }));
    }

    // 人设：可选。被拒就用服务端默认人设
    if profile.persona
        && let Some(e) = apply(json!({ "persona": persona(!tools.is_empty()) }))?
    {
        profile.persona = false;
        notes.push(format!("persona skipped: {e}"));
    }

    if tools.is_empty() || text_mode {
        return Ok(Ok(notes));
    }
    // 记住的形状先试一次
    if let Some(list) = registered(tools, &profile.tools)
        && apply(json!({ "tools": list }))?.is_none()
    {
        return Ok(Ok(notes));
    }
    match negotiate(tools, &mut notes, &mut apply)? {
        Some(set) => profile.tools = set,
        None => {
            // 清掉可能残留的试探工具，把动作协议写进指令
            apply(json!({ "tools": [] }))?;
            let text = instructions_for(instructions, profile.limit, tools, true);
            if let Some(e) = apply(json!({ "instructions": text }))? {
                return Ok(Err(Rejected { field: "tools", reason: e }));
            }
            profile.tools = Toolset::Text;
            notes.push("custom tools unavailable: switched to text actions".into());
        }
    }
    Ok(Ok(notes))
}

struct Search<'a, E> {
    tools: &'a [Value],
    accepted: Vec<Entry>,
    /// 服务端当前实际持有的清单（被拒的更新不生效）
    held: Vec<Entry>,
    notes: &'a mut Vec<String>,
    apply: &'a mut dyn FnMut(Value) -> Result<Option<String>, E>,
}

impl<E> Search<'_, E> {
    fn try_list(&mut self, list: &[Entry]) -> Result<Option<String>, E> {
        let outcome = (self.apply)(json!({ "tools": render(self.tools, list) }))?;
        if outcome.is_none() {
            self.held = list.to_vec();
        }
        Ok(outcome)
    }

    /// 把一组工具并入已接受清单；失败就对半拆。
    fn grow(&mut self, group: &[Entry]) -> Result<(), E> {
        let mut list = self.accepted.clone();
        list.extend_from_slice(group);
        if self.try_list(&list)?.is_none() {
            self.accepted = list;
            return Ok(());
        }
        if group.len() > 1 {
            let (a, b) = group.split_at(group.len() / 2);
            self.grow(a)?;
            return self.grow(b);
        }
        self.place(&group[0])
    }

    /// 单个工具被拒：单独试原样，不行就换形状；单独能过则说明是总量限制。
    fn place(&mut self, entry: &Entry) -> Result<(), E> {
        let variants = [(false, 0), (false, COMPACT), (true, 0), (true, COMPACT)];
        let mut fit = None;
        for (alias, level) in variants {
            let candidate = Entry { name: entry.name.clone(), alias, level };
            match self.try_list(std::slice::from_ref(&candidate))? {
                None => {
                    fit = Some(candidate);
                    break;
                }
                Some(e) => self.notes.push(format!("{}{} level {level} rejected: {e}", if alias { PREFIX } else { "" }, entry.name)),
            }
        }
        let Some(fit) = fit else {
            self.notes.push(format!("tool {} unavailable", entry.name));
            return Ok(());
        };
        let mut list = self.accepted.clone();
        list.push(fit);
        if self.try_list(&list)?.is_none() {
            self.accepted = list;
            return Ok(());
        }
        // 总量超限：全部压缩后再放一次
        for e in &mut list {
            e.level = COMPACT;
        }
        match self.try_list(&list)? {
            None => self.accepted = list,
            Some(e) => self.notes.push(format!("tool {} does not fit: {e}", entry.name)),
        }
        Ok(())
    }
}

/// 找出服务端接受的工具清单；`None` = 自定义工具整体不可用。
fn negotiate<E>(tools: &[Value], notes: &mut Vec<String>, apply: &mut dyn FnMut(Value) -> Result<Option<String>, E>) -> Result<Option<Toolset>, E> {
    let all = |level: u8| tools.iter().map(|t| Entry { name: name(t).to_string(), alias: false, level }).collect::<Vec<_>>();
    for level in 0..=2 {
        match apply(json!({ "tools": render(tools, &all(level)) }))? {
            None => return Ok(Some(if level == 0 { Toolset::Full } else { Toolset::Custom { list: all(level) } })),
            Some(e) => notes.push(format!("tool list level {level} rejected: {e}")),
        }
    }
    let ping = json!([{ "type": "function", "name": format!("{PREFIX}ping"), "description": "Connection test" }]);
    if let Some(e) = apply(json!({ "tools": ping }))? {
        notes.push(format!("minimal tool rejected: {e}"));
        return Ok(None);
    }
    let rank = |n: &str| PRIORITY.iter().position(|p| *p == n).unwrap_or(PRIORITY.len());
    let mut order = all(0);
    order.sort_by_key(|e| rank(&e.name));
    let mut search = Search { tools, accepted: Vec::new(), held: Vec::new(), notes, apply };
    search.grow(&order)?;
    let missing = REQUIRED.iter().any(|r| tools.iter().any(|t| name(t) == *r) && !search.accepted.iter().any(|e| e.name == *r));
    if missing {
        return Ok(None);
    }
    // 按原顺序排列（工具表保持稳定），并确保服务端持有的就是最终清单
    let mut list = search.accepted.clone();
    list.sort_by_key(|e| tools.iter().position(|t| name(t) == e.name));
    if search.held != list && search.try_list(&list)?.is_some() {
        list = search.accepted.clone();
        if search.try_list(&list)?.is_some() {
            return Ok(None);
        }
    }
    Ok(Some(Toolset::Custom { list }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moss;

    fn all_tools() -> Vec<Value> {
        moss::tools(&crate::prompt::schema(true), true)
    }

    struct Server {
        tools: Vec<Value>,
        updates: usize,
    }

    /// 按 `bad` 判定拒绝的假服务端；被拒的更新不改变它持有的工具表。
    fn run(instructions: &str, profile: &mut Profile, bad: impl Fn(&Value) -> bool) -> (Result<Vec<String>, Rejected>, Server) {
        let mut server = Server { tools: vec![], updates: 0 };
        let out = configure::<()>(instructions, &all_tools(), profile, |s| {
            server.updates += 1;
            assert!(server.updates < 200, "negotiation does not terminate");
            assert!(s.as_object().unwrap().keys().all(|k| ["persona", "instructions", "tools"].contains(&k.as_str())));
            if bad(&s) {
                return Ok(Some("invalid session configuration".to_string()));
            }
            if let Some(t) = s["tools"].as_array() {
                server.tools = t.clone();
            }
            Ok(None)
        })
        .unwrap();
        (out, server)
    }

    fn list(s: &Value) -> Vec<&str> {
        s["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).collect()
    }

    #[test]
    fn accepted_settings_take_one_round_trip() {
        let mut p = Profile::default();
        let (out, server) = run(&"长".repeat(20000), &mut p, |s| s["instructions"].as_str().is_some_and(|i| i.chars().count() > INSTRUCTION_LIMIT));
        assert_eq!((out, p, server.updates), (Ok(vec![]), Profile::default(), 1));
        assert_eq!(server.tools.len(), all_tools().len());
    }

    #[test]
    fn long_instructions_and_persona_are_downgraded() {
        let mut p = Profile::default();
        let (out, _) = run(&"长".repeat(20000), &mut p, |s| s["instructions"].as_str().is_some_and(|i| i.chars().count() > 8000));
        assert!(out.is_ok() && p.limit == TEXT_LIMIT && p.tools == Toolset::Full);
        let mut p = Profile::default();
        let (out, _) = run("x", &mut p, |s| s.get("persona").is_some());
        assert!(out.is_ok() && !p.persona && p.tools == Toolset::Full);
    }

    #[test]
    fn schema_restrictions_downgrade_the_whole_list() {
        let mut p = Profile::default();
        let (out, server) = run("x", &mut p, |s| s["tools"].to_string().contains("\"enum\""));
        assert!(out.is_ok());
        assert_eq!(server.tools.len(), all_tools().len());
        assert!(json!(server.tools).to_string().contains("one of left|right|middle"));
    }

    /// 用户日志里的情形：整表无论怎么简化都被拒，原因是个别工具名。
    #[test]
    fn reserved_names_are_found_and_renamed() {
        let mut p = Profile::default();
        let reserved = ["wait", "recall", "delegate", "observe"];
        let (out, server) = run("x", &mut p, |s| list(s).iter().any(|n| reserved.contains(n)));
        assert!(out.is_ok(), "{out:?}");
        assert_eq!(server.tools.len(), all_tools().len(), "nothing is lost");
        let names: Vec<&str> = server.tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(names.contains(&"pc_wait") && names.contains(&"pc_delegate") && names.contains(&"click"));
        assert!(server.tools[0].get("parameters").is_some(), "accepted tools keep their full schema");
        // 记住的形状下一次直接通过
        let (out, again) = run("x", &mut p, |s| list(s).iter().any(|n| reserved.contains(n)));
        assert_eq!((out, again.updates), (Ok(vec![]), 1));
    }

    #[test]
    fn total_size_count_and_description_limits_are_survived() {
        let limits: [fn(&Value) -> bool; 3] = [
            |s| s.get("tools").is_some() && s["tools"].to_string().len() > 5000,
            |s| s["tools"].as_array().is_some_and(|t| t.len() > 8),
            |s| s["tools"].as_array().is_some_and(|t| t.iter().any(|t| t["description"].as_str().is_some_and(|d| d.chars().count() > 200))),
        ];
        for bad in limits {
            let mut p = Profile::default();
            let (out, server) = run("x", &mut p, bad);
            assert!(out.is_ok(), "{out:?}");
            assert!(!bad(&json!({ "tools": server.tools })), "the server holds an accepted list");
            let names: Vec<&str> = server.tools.iter().filter_map(|t| t["name"].as_str()).collect();
            assert!(REQUIRED.iter().all(|r| names.contains(r)), "{names:?}");
        }
    }

    #[test]
    fn no_custom_tools_falls_back_to_text_actions() {
        let mut p = Profile::default();
        let (out, server) = run("base", &mut p, |s| s["tools"].as_array().is_some_and(|t| !t.is_empty()));
        assert!(out.is_ok() && p.text_tools() && server.tools.is_empty());
        let mut sent = Vec::new();
        configure::<()>("base", &all_tools(), &mut p, |s| {
            sent.push(s);
            Ok(None)
        })
        .unwrap()
        .unwrap();
        assert!(sent.len() == 1 && sent[0]["instructions"].as_str().unwrap().contains("- click ("));
        assert!(p.summary(&all_tools()).contains("text actions"));
    }

    #[test]
    fn unrecoverable_fields_and_transport_errors() {
        let (out, _) = run("x", &mut Profile::default(), |s| s.get("instructions").is_some());
        assert_eq!(out.unwrap_err().field, "instructions");
        // 连 tools 字段都不收：仍然可用（文本动作）
        let mut p = Profile::default();
        let (out, _) = run("x", &mut p, |s| s.get("tools").is_some());
        assert!(out.is_ok() && p.text_tools());
        assert_eq!(configure("x", &[], &mut Profile::default(), |_| Err("down")), Err("down"));
    }
}
