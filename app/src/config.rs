//! 设置、历史、技能与 Agent。文件位置与格式和 PowerShell 版完全一致。
use crate::win::{self, R};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub const DEFAULT_ENDPOINT: &str = "https://{workspaceId}.cn-beijing.maas.aliyuncs.com/compatible-mode/v1";
pub const DEFAULT_MODEL: &str = "qwen3.8-flash";

pub fn home() -> PathBuf {
    let base = std::env::var_os("NIMBUS_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(|| ".".into())).join("Nimbus"));
    let _ = std::fs::create_dir_all(&base);
    base
}

pub fn is_realtime(model: &str) -> bool {
    model.to_lowercase().contains("realtime")
}

#[derive(Clone, Default)]
pub struct RouteCfg {
    pub base_url: String,
    pub key: String,
    pub model: String,
}

#[derive(Clone, Default)]
pub struct Config {
    pub values: Map<String, Value>,
    pub api_key: String,
    pub extra_keys: Vec<String>,
    pub routes: Vec<RouteCfg>,
    pub key_source: String,
    pub moss_key: String,
}

fn defaults() -> Map<String, Value> {
    json!({
        "baseUrl": DEFAULT_ENDPOINT, "model": DEFAULT_MODEL, "workspaceId": "", "provider": "bailian",
        "effort": "max", "approval": "smart", "speed": "fast", "hud": "mini", "vision": true, "maxSteps": 60,
        "agent": "general", "eager": true, "disabledSkills": [],
        "race": 2, "hedgeMs": 800, "rescueMs": 15000, "fastSettle": true, "instant": true, "journal": true, "explicitCache": true,
        "perception": true, "realtimeModel": "qwen3.8-omni-flash-realtime", "hires": true,
        "omniMode": "translate", "omniGate": "auto", "omniFps": 2, "smartWait": true,
        "engine": "auto", "prewarm": "auto", "unified": true, "interleave": false,
        "subagents": true, "duplicateHedge": "adaptive", "precision": "auto",
        "videoStream": "auto", "videoFrames": 8, "capture": "auto", "batch": true, "userPause": true,
        "translator": "auto", "talkKey": "space", "mossIdleSec": 8, "mossDailyCredits": 300, "mossVoiceReply": true, "mossLongSide": 1280, "voiceEffort": "low", "mossUrl": ""
    })
    .as_object()
    .unwrap()
    .clone()
}

pub fn parse_route(line: &str) -> R<RouteCfg> {
    let p: Vec<&str> = line.split('|').map(str::trim).collect();
    if p.len() < 2 || p.len() > 3 || p[1].is_empty() {
        return Err("Each route is: endpoint | API key | model (optional)".into());
    }
    if !safe_url(p[0]) {
        return Err("Route endpoint must start with https://".into());
    }
    let model = p.get(2).copied().unwrap_or("");
    if !model.is_empty() && !valid(model, "._:/-", 80) {
        return Err("Route model name is invalid".into());
    }
    Ok(RouteCfg { base_url: p[0].into(), key: p[1].into(), model: model.into() })
}

fn safe_url(u: &str) -> bool {
    u.starts_with("https://") || ["http://localhost:", "http://localhost/", "http://127.0.0.1:", "http://127.0.0.1/"].iter().any(|p| u.starts_with(p))
}

fn valid(s: &str, extra: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

fn read_saved() -> (Map<String, Value>, bool) {
    let path = home().join("config.json");
    let Ok(text) = std::fs::read_to_string(&path) else { return (Map::new(), false) };
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => (m, false),
        _ => (Map::new(), true),
    }
}

/// 旧版 Qwen 配置：沿用 Key 与地域；自定义代理地址丢弃旧 Key。
fn convert_legacy_qwen(saved: &mut Map<String, Value>) {
    let old = saved.get("baseUrl").and_then(Value::as_str).unwrap_or("").to_string();
    if !old.is_empty() {
        let host = old.strip_prefix("wss://").and_then(|r| r.trim_end_matches('/').strip_suffix("/api-ws/v1/realtime"));
        match host {
            Some(h) if h.ends_with(".maas.aliyuncs.com") => {
                saved.insert("baseUrl".into(), json!(format!("https://{h}/compatible-mode/v1")));
            }
            _ => {
                for k in ["baseUrl", "secret", "extraSecrets", "routeSecrets"] {
                    saved.remove(k);
                }
            }
        }
    }
    saved.remove("model");
    saved.insert("provider".into(), json!("bailian"));
}

impl Config {
    pub fn load() -> Self {
        let mut c = Config { values: defaults(), key_source: "none".into(), ..Default::default() };
        let (mut saved, _) = read_saved();
        if !saved.is_empty() {
            if saved.get("provider").and_then(Value::as_str) == Some("qwen") {
                convert_legacy_qwen(&mut saved);
            }
            if saved.get("profile").and_then(Value::as_i64) != Some(2) && saved.get("effort").and_then(Value::as_str) == Some("low") {
                saved.remove("effort");
            }
            c.moss_key = saved.get("mossSecret").and_then(Value::as_str).and_then(|s| win::unprotect_secret(s).ok()).unwrap_or_default();
            let legacy = saved.get("provider").and_then(Value::as_str) != Some("bailian");
            for (k, v) in c.values.iter_mut() {
                if legacy && matches!(k.as_str(), "baseUrl" | "model" | "provider") {
                    continue;
                }
                if let Some(s) = saved.get(k).filter(|s| !s.is_null()) {
                    *v = s.clone();
                }
            }
            if !legacy {
                let secret = |v: &Value| v.as_str().and_then(|s| win::unprotect_secret(s).ok());
                c.extra_keys = saved.get("extraSecrets").and_then(Value::as_array).map(|a| a.iter().filter_map(secret).collect()).unwrap_or_default();
                c.routes = saved.get("routeSecrets").and_then(Value::as_array).map(|a| a.iter().filter_map(secret).filter_map(|l| parse_route(&l).ok()).collect()).unwrap_or_default();
                if let Some(k) = saved.get("secret").and_then(secret) {
                    c.api_key = k;
                    c.key_source = "saved".into();
                }
            }
        }
        if c.model().to_lowercase().starts_with("deepseek") {
            c.set("model", json!(DEFAULT_MODEL));
        }
        if c.api_key.is_empty() && let Ok(k) = std::env::var("DASHSCOPE_API_KEY") && !k.is_empty() {
            c.api_key = k;
            c.key_source = "env".into();
        }
        if c.moss_key.is_empty() && let Ok(k) = std::env::var("MOSS_API_KEY") {
            c.moss_key = k;
        }
        if c.workspace().is_empty() && let Ok(w) = std::env::var("DASHSCOPE_WORKSPACE_ID") {
            c.set("workspaceId", json!(w));
        }
        c
    }

    pub fn set(&mut self, k: &str, v: Value) {
        self.values.insert(k.into(), v);
    }
    pub fn string(&self, k: &str, d: &str) -> String {
        self.values.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(d).to_string()
    }
    pub fn flag(&self, k: &str) -> bool {
        self.values.get(k).and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn int(&self, k: &str, d: i64) -> i64 {
        self.values.get(k).and_then(Value::as_i64).unwrap_or(d)
    }
    pub fn model(&self) -> String {
        self.string("model", DEFAULT_MODEL)
    }
    pub fn base_url(&self) -> String {
        self.string("baseUrl", DEFAULT_ENDPOINT)
    }
    pub fn workspace(&self) -> String {
        self.string("workspaceId", "")
    }
    pub fn effort(&self) -> String {
        self.string("effort", "max")
    }
    pub fn speed(&self) -> String {
        self.string("speed", "fast")
    }
    pub fn api_keys(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for k in std::iter::once(&self.api_key).chain(&self.extra_keys) {
            if !k.is_empty() && !out.contains(k) {
                out.push(k.clone());
            }
        }
        out
    }
    pub fn is_qwen4(&self, model: &str) -> bool {
        let m = model.to_lowercase();
        ["qwen4", "qwen-4", "qwen_4", "qwen:4"].iter().any(|p| m.contains(p))
    }
    pub fn engine_of(&self, url: &str, model: &str) -> String {
        if url.starts_with("https://") && url[8..].split('/').next().is_some_and(|h| h.ends_with(".aliyuncs.com")) {
            return "bailian".into();
        }
        let choice = self.string("engine", "auto");
        if choice == "local" || choice == "bailian" {
            return choice;
        }
        if url.starts_with("http://") && safe_url(url) && self.is_qwen4(model) { "local".into() } else { "bailian".into() }
    }
    pub fn model_base(&self) -> R<String> {
        let mut url = self.base_url().trim().trim_end_matches('/').to_string();
        if url.contains("{workspaceId}") {
            if self.workspace().is_empty() {
                return Err("Enter your Workspace ID in Settings (Model Studio console, same region as the API Key)".into());
            }
            url = url.replace("{workspaceId}", &self.workspace());
        }
        Ok(url.trim_end_matches("/chat/completions").to_string())
    }
    pub fn explicit_cache(&self) -> bool {
        if is_realtime(&self.model()) {
            return false;
        }
        match self.values.get("explicitCache") {
            Some(Value::Bool(false)) => false,
            Some(Value::String(s)) if s == "force" => true,
            _ => self.engine_of(&self.base_url(), "") == "bailian" && self.base_url().contains(".aliyuncs.com/"),
        }
    }

    pub fn public(&self) -> Value {
        let mut v = self.values.clone();
        v.insert("hasKey".into(), json!(!self.api_key.is_empty()));
        v.insert("keyCount".into(), json!(self.api_keys().len()));
        v.insert("routeCount".into(), json!(self.routes.len()));
        v.insert("keySource".into(), json!(self.key_source));
        v.insert("hasMossKey".into(), json!(!self.moss_key.is_empty()));
        v.insert("profile".into(), json!(2));
        Value::Object(v)
    }
}

pub fn save(incoming: &Value) -> R<()> {
    let path = home().join("config.json");
    let (mut saved, broken) = read_saved();
    if broken {
        let _ = std::fs::copy(&path, path.with_extension("json.bak"));
    }
    match saved.get("provider").and_then(Value::as_str) {
        Some("qwen") => convert_legacy_qwen(&mut saved),
        Some("bailian") => {}
        _ => {
            for k in ["secret", "extraSecrets", "routeSecrets", "baseUrl", "model"] {
                saved.remove(k);
            }
            saved.insert("provider".into(), json!("bailian"));
        }
    }
    if saved.get("model").and_then(Value::as_str).is_some_and(|m| m.starts_with("deepseek")) {
        saved.remove("model");
    }
    if saved.get("profile").and_then(Value::as_i64) != Some(2) {
        if saved.get("effort").and_then(Value::as_str) == Some("low") {
            saved.remove("effort");
        }
        saved.insert("profile".into(), json!(2));
    }
    let text = |k: &str| incoming.get(k).and_then(Value::as_str).map(str::trim).unwrap_or("");
    let choices: &[(&str, &[&str])] = &[
        ("omniMode", &["translate", "full", "observe"]), ("omniGate", &["auto", "always"]), ("engine", &["auto", "bailian", "local"]),
        ("prewarm", &["auto", "on", "off"]), ("duplicateHedge", &["adaptive", "immediate"]), ("effort", &["none", "low", "high", "max"]),
        ("approval", &["strict", "smart", "auto"]), ("speed", &["turbo", "fast", "balanced", "deliberate"]), ("hud", &["mini", "minimize", "keep"]),
        ("precision", &["auto", "max", "off"]),
        ("videoStream", &["auto", "off"]), ("capture", &["auto", "gdi"]),
        ("translator", &["auto", "omni"]), ("talkKey", &["space", "ctrl+space", "off"]), ("voiceEffort", &["keep", "none", "low", "high", "max"]),
    ];
    for (k, allowed) in choices {
        if allowed.contains(&text(k)) {
            saved.insert((*k).into(), json!(text(k)));
        }
    }
    for k in ["smartWait", "unified", "interleave", "subagents", "eager", "instant", "journal", "explicitCache", "perception", "hires", "vision", "fastSettle", "batch", "userPause", "mossVoiceReply"] {
        if let Some(b) = incoming.get(k).and_then(Value::as_bool) {
            saved.insert(k.into(), json!(b));
        }
    }
    if incoming.get("workspaceId").is_some_and(|v| !v.is_null()) {
        let w = text("workspaceId");
        if !w.is_empty() && !valid(w, "_-", 80) {
            return Err("Workspace ID may only contain letters, digits, underscore and hyphen".into());
        }
        saved.insert("workspaceId".into(), json!(w));
    }
    if valid(text("realtimeModel"), "._-", 80) {
        saved.insert("realtimeModel".into(), json!(text("realtimeModel")));
    }
    let number = |k: &str| incoming.get(k).and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
    if let Some(r) = number("race").filter(|r| (1..=4).contains(r)) {
        saved.insert("race".into(), json!(r));
    }
    if let Some(h) = number("hedgeMs").filter(|h| [0, 300, 800, 2000].contains(h)) {
        saved.insert("hedgeMs".into(), json!(h));
    }
    if let Some(n) = number("videoFrames").filter(|n| (4..=24).contains(n)) {
        saved.insert("videoFrames".into(), json!(n));
    }
    if let Some(n) = number("omniFps").filter(|n| (1..=8).contains(n)) {
        saved.insert("omniFps".into(), json!(n));
    }
    for (k, range) in [("mossIdleSec", 5..=120), ("mossDailyCredits", 0..=100_000), ("mossLongSide", 640..=1920)] {
        if let Some(n) = number(k).filter(|n| range.contains(n)) {
            saved.insert(k.into(), json!(n));
        }
    }
    if !text("mossKey").is_empty() {
        saved.insert("mossSecret".into(), json!(win::protect_secret(text("mossKey"))?));
    }
    let agent = text("agent");
    if !agent.is_empty() && agent.len() <= 64 && agent.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        saved.insert("agent".into(), json!(agent));
    }
    if let Some(list) = incoming.get("disabledSkills").and_then(Value::as_array) {
        saved.insert("disabledSkills".into(), json!(list));
    }
    if !text("model").is_empty() {
        saved.insert("model".into(), json!(text("model")));
    }
    let url = text("baseUrl");
    if !url.is_empty() {
        if !safe_url(url) {
            return Err("Endpoint must start with https://".into());
        }
        let current = saved.get("baseUrl").and_then(Value::as_str).unwrap_or(DEFAULT_ENDPOINT).to_string();
        if url != current {
            if text("apiKey").is_empty() {
                saved.remove("secret");
            }
            saved.remove("extraSecrets");
        }
        saved.insert("baseUrl".into(), json!(url));
    }
    if let Some(n) = number("maxSteps").filter(|&n| n != 0) {
        saved.insert("maxSteps".into(), json!(n.clamp(5, 200)));
    }
    if !text("apiKey").is_empty() {
        saved.insert("secret".into(), json!(win::protect_secret(text("apiKey"))?));
    }
    let extra = text("extraKeys");
    if extra == "-" {
        saved.remove("extraSecrets");
    } else if !extra.is_empty() {
        let mut keys: Vec<&str> = Vec::new();
        for k in extra.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|k| !k.is_empty()) {
            if !keys.contains(&k) && keys.len() < 8 {
                keys.push(k);
            }
        }
        let protected: R<Vec<String>> = keys.iter().map(|k| win::protect_secret(k)).collect();
        saved.insert("extraSecrets".into(), json!(protected?));
    }
    let routes = text("routes");
    if routes == "-" {
        saved.remove("routeSecrets");
    } else if !routes.is_empty() {
        let mut out = Vec::new();
        for line in routes.lines().map(str::trim).filter(|l| !l.is_empty()).take(6) {
            parse_route(line)?;
            out.push(win::protect_secret(line)?);
        }
        saved.insert("routeSecrets".into(), json!(out));
    }
    std::fs::write(&path, serde_json::to_string_pretty(&Value::Object(saved)).unwrap()).map_err(|e| e.to_string())
}

// ── 最近任务 ──
pub fn history() -> Vec<Value> {
    std::fs::read_to_string(home().join("history.json")).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()).map(|v| match v {
        Value::Array(a) => a,
        Value::Null => vec![],
        other => vec![other],
    }).unwrap_or_default()
}

pub fn add_history(item: Value) {
    let mut all = vec![item];
    all.extend(history());
    all.truncate(40);
    let _ = std::fs::write(home().join("history.json"), serde_json::to_string(&all).unwrap());
}

pub fn remove_history(session: &str) -> usize {
    let mut all = history();
    let before = all.len();
    all.retain(|h| h["session"].as_str() != Some(session));
    let _ = std::fs::write(home().join("history.json"), serde_json::to_string(&all).unwrap());
    before - all.len()
}

// ── 技能与 Agent ──
pub fn item_file(kind: &str) -> R<&'static str> {
    match kind {
        "skill" => Ok("SKILL.md"),
        "agent" => Ok("AGENT.md"),
        _ => Err("Kind must be skill or agent".into()),
    }
}

#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub title: String,
    pub description: String,
    pub tools: Vec<String>,
    pub body: String,
    pub source: &'static str,
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && n.split('-').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

pub fn parse_item(content: &str) -> R<Item> {
    let text = content.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let rest = text.strip_prefix("---\n").ok_or("Missing --- front matter (name, description)")?;
    let (header, body) = rest.split_once("\n---").ok_or("Missing --- front matter (name, description)")?;
    let body = body.trim().to_string();
    let mut meta: Vec<(String, String)> = Vec::new();
    for line in header.lines() {
        if let Some((k, v)) = line.split_once(':').filter(|(k, _)| !k.is_empty() && !k.starts_with(' ') && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
            let v = v.trim().trim_matches(['"', '\'']);
            meta.push((k.to_lowercase(), if matches!(v, ">" | "|" | ">-" | "|-") { String::new() } else { v.into() }));
        } else if line.starts_with([' ', '\t']) && let Some(last) = meta.last_mut() {
            last.1 = format!("{} {}", last.1, line.trim()).trim().to_string();
        }
    }
    let get = |k: &str| meta.iter().find(|m| m.0 == k).map(|m| m.1.trim().to_string()).unwrap_or_default();
    let name = get("name");
    if !valid_name(&name) {
        return Err("name may only use lowercase letters, digits and hyphens (max 64)".into());
    }
    let description = get("description");
    if description.is_empty() || description.chars().count() > 1024 {
        return Err("description is required (max 1024 chars)".into());
    }
    if body.is_empty() {
        return Err("Body must not be empty".into());
    }
    let title = Some(get("title")).filter(|t| !t.is_empty()).unwrap_or_else(|| name.clone());
    let tools = get("tools").trim_matches(['[', ']']).split([',', ' ']).filter(|t| !t.is_empty()).map(String::from).collect();
    Ok(Item { name, title, description, tools, body, source: "builtin" })
}

fn assets_under(prefix: &str) -> impl Iterator<Item = &'static (&'static str, &'static [u8])> {
    let prefix = prefix.to_string();
    crate::ASSETS.iter().filter(move |a| a.0.starts_with(&prefix))
}

pub fn catalog(kind: &str) -> Vec<Item> {
    assets_under(&format!("catalog/{kind}s/")).filter_map(|a| parse_item(std::str::from_utf8(a.1).ok()?).ok()).collect()
}

pub fn catalog_content(kind: &str, name: &str) -> R<String> {
    if !valid_name(name) {
        return Err("Invalid name".into());
    }
    let path = format!("catalog/{kind}s/{name}/{}", item_file(kind)?);
    crate::ASSETS.iter().find(|a| a.0 == path).map(|a| String::from_utf8_lossy(a.1).into_owned()).ok_or_else(|| "Not in the library".into())
}

fn user_dir(kind: &str) -> PathBuf {
    home().join(format!("{kind}s"))
}

pub fn installed(kind: &str) -> Vec<Item> {
    let mut items: Vec<Item> = assets_under(&format!("{kind}s/")).filter_map(|a| parse_item(std::str::from_utf8(a.1).ok()?).ok()).collect();
    let Ok(file) = item_file(kind) else { return items };
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(user_dir(kind)).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    dirs.sort();
    for dir in dirs {
        let Ok(text) = std::fs::read_to_string(dir.join(file)) else { continue };
        let Ok(mut item) = parse_item(&text) else { continue };
        if dir.file_name().and_then(|n| n.to_str()) == Some(item.name.as_str()) && !items.iter().any(|i| i.name == item.name) {
            item.source = "user";
            items.push(item);
        }
    }
    items
}

pub fn install(kind: &str, content: &str) -> R<String> {
    if content.len() > 64 * 1024 {
        return Err("Content is larger than 64 KB".into());
    }
    let item = parse_item(content)?;
    let file = item_file(kind)?;
    let dir: PathBuf = user_dir(kind).join(&item.name);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(Path::new(&dir).join(file), content).map_err(|e| e.to_string())?;
    Ok(item.name)
}

pub fn remove_item(kind: &str, name: &str) -> R<()> {
    item_file(kind)?;
    if !valid_name(name) {
        return Err("Invalid name".into());
    }
    let dir = user_dir(kind).join(name);
    if !dir.is_dir() {
        return Err("Only user-installed items can be removed".into());
    }
    std::fs::remove_dir_all(dir).map_err(|e| e.to_string())
}

/// 支持 GitHub 页面链接与 raw 链接。
pub fn fetch_remote(url: &str, kind: &str) -> R<String> {
    let file = item_file(kind)?;
    let mut u = url.trim().to_string();
    if !u.starts_with("https://") {
        return Err("Only https links are supported".into());
    }
    if let Some(rest) = u.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        if parts.len() < 2 {
            return Err("Not a repository link".into());
        }
        let (owner, repo) = (parts[0], parts[1]);
        u = match parts.get(2) {
            Some(&"blob") => format!("https://raw.githubusercontent.com/{owner}/{repo}/{}", parts[3..].join("/")),
            Some(&"tree") => format!("https://raw.githubusercontent.com/{owner}/{repo}/{}/{file}", parts[3..].join("/")),
            _ => format!("https://raw.githubusercontent.com/{owner}/{repo}/main/{file}"),
        };
    }
    let r = crate::net::request("GET", &u, "", &[], 20_000, Default::default())?;
    if r.status != 200 {
        return Err(format!("Download failed (HTTP {})", r.status));
    }
    let bytes = r.body(70_000)?;
    if bytes.len() > 64 * 1024 {
        return Err("Content is larger than 64 KB".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn library(c: &Config) -> Value {
    let disabled = c.values.get("disabledSkills").cloned().unwrap_or(json!([]));
    let mut out = json!({ "agent": c.string("agent", "general"), "disabledSkills": disabled });
    for kind in ["skill", "agent"] {
        let have = installed(kind);
        out[format!("{kind}s")] = json!(have.iter().map(|i| json!({"name": i.name, "title": i.title, "description": i.description, "source": i.source, "tools": i.tools})).collect::<Vec<_>>());
        out[format!("{kind}Catalog")] = json!(catalog(kind).iter().filter(|i| !have.iter().any(|h| h.name == i.name)).map(|i| json!({"name": i.name, "title": i.title, "description": i.description})).collect::<Vec<_>>());
    }
    out
}

/// 当前 Agent 与已启用技能拼进系统提示。
pub fn prompt_extras(c: &Config) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut allowed = Vec::new();
    let agent = c.string("agent", "general");
    if let Some(a) = installed("agent").into_iter().find(|a| a.name == agent) {
        out += &format!("\n[Role: {}]\n{}\n", a.title, a.body);
        allowed = a.tools;
    }
    let disabled: Vec<String> = c.values.get("disabledSkills").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let skills: Vec<Item> = installed("skill").into_iter().filter(|s| !disabled.contains(&s.name)).collect();
    if !skills.is_empty() {
        out += "\n[Skills] Call load_skill(name) before doing work a skill covers:\n";
        for s in skills {
            out += &format!("- {}: {}\n", s.name, s.description);
        }
    }
    (out, allowed)
}
