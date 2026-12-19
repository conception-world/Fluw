use super::{FreeKey, FreeModel, Provider};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

pub const UNAUTHORIZED: &str = "The router refused the session";
const TIMEOUT: Duration = Duration::from_secs(10);
pub const NVIDIA_URL: &str = "https://integrate.api.nvidia.com/v1";
const NOT_CHAT: [&str; 16] = ["embed", "guard", "safety", "rerank", "retriever", "clip", "detector", "pii", "calibration", "decider", "decision", "translate", "reward", "starcoder", "santacoder", "codegen"];
static VENDOR_KIND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(embed(ding)?s?|bge|whisper|asr|stt|transcri(be|ption)|sensevoice(small|large)?|voxtral|tts|cosyvoice\d*|wan\d*|[ti]2v|diffusion|sd(xl)?\d*|flux|dall-?e?\d*|dalle\d*|kolors|imagen\d*|photomaker(v\d+)?)$|video").unwrap()
});
pub const STRATEGY_FILE: &str = "strategy";

pub struct Service {
    pub platform: &'static str,
    pub url: &'static str,
    pub free: &'static str,
    pub fields: &'static [&'static str],
}

const KEY: &[&str] = &["API key"];

pub const SERVICES: [Service; 7] = [
    Service { platform: "google", url: "https://aistudio.google.com/apikey", free: "Gemini Flash and Flash-Lite models. Pro models are paid", fields: KEY },
    Service { platform: "nvidia", url: "https://build.nvidia.com/settings/api-keys", free: "Hosted models with a rate limit of about 40 requests a minute", fields: KEY },
    Service { platform: "openrouter", url: "https://openrouter.ai/settings/keys", free: "Models marked free: 50 requests a day, or 1,000 after a $10 top-up", fields: KEY },
    Service { platform: "cloudflare", url: "https://developers.cloudflare.com/workers-ai/get-started/rest-api/", free: "10,000 neurons a day, reset at 00:00 UTC. The token needs Workers AI Read and Edit", fields: &["Account ID", "API token"] },
    Service { platform: "zhipu", url: "https://z.ai/manage-apikey/apikey-list", free: "GLM Flash models", fields: KEY },
    Service { platform: "groq", url: "https://console.groq.com/keys", free: "Free plan with a rate limit for each model", fields: KEY },
    Service { platform: "cohere", url: "https://dashboard.cohere.com/api-keys", free: "Trial key: 1,000 calls a month, not for commercial use", fields: KEY },
];

fn service(platform: &str) -> Option<&'static Service> {
    SERVICES.iter().find(|s| s.platform == platform)
}

pub struct Reply {
    pub status: u16,
    pub body: Value,
}

pub struct Link<'a> {
    pub port: u16,
    pub token: &'a str,
    pub hide: &'a [&'a str],
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

const UNREADABLE: &str = "The router sent an unreadable reply";

fn unchunk(mut rest: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let end = find(rest, b"\r\n").ok_or(UNREADABLE)?;
        let size = std::str::from_utf8(&rest[..end]).ok().and_then(|s| usize::from_str_radix(s.split(';').next().unwrap_or("").trim(), 16).ok()).ok_or(UNREADABLE)?;
        if size == 0 {
            return Ok(out);
        }
        let start = end + 2;
        out.extend_from_slice(rest.get(start..start + size).ok_or(UNREADABLE)?);
        rest = rest.get(start + size..).filter(|r| r.starts_with(b"\r\n")).map(|r| &r[2..]).ok_or(UNREADABLE)?;
    }
}

fn length_of(header: &str) -> Option<usize> {
    header.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok())
}

pub fn call(port: u16, token: Option<&str>, method: &str, path: &str, body: Option<&Value>) -> Result<Reply, String> {
    let payload = body.map(Value::to_string).unwrap_or_default();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json\r\nAccept-Encoding: identity\r\n");
    if let Some(token) = token {
        head.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if body.is_some() || method != "GET" {
        head.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", payload.len()));
    }
    head.push_str("\r\n");
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, TIMEOUT).map_err(|_| "The router isn't answering".to_string())?;
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(payload.as_bytes())).map_err(|_| "The router isn't answering".to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|_| "The router isn't answering".to_string())?;
    let split = find(&raw, b"\r\n\r\n").ok_or(UNREADABLE)?;
    let header = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status = header.split_whitespace().nth(1).and_then(|s| s.parse::<u16>().ok()).ok_or(UNREADABLE)?;
    let rest = &raw[split + 4..];
    let bytes = if header.contains("transfer-encoding: chunked") {
        unchunk(rest)?
    } else {
        match length_of(&header) {
            Some(n) if rest.len() != n => return Err(UNREADABLE.into()),
            _ => rest.to_vec(),
        }
    };
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Ok(Reply { status, body })
}

fn authed(link: &Link, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let reply = call(link.port, Some(link.token), method, path, body)?;
    match reply.status {
        200..=299 if reply.body.is_null() => Err(UNREADABLE.into()),
        200..=299 => Ok(reply.body),
        401 => Err(UNAUTHORIZED.into()),
        status => Err(reply.body.pointer("/error/message").and_then(Value::as_str).map(|m| redact(m, link.hide).chars().take(200).collect()).unwrap_or_else(|| format!("The router answered {status}"))),
    }
}

pub(crate) fn redact(text: &str, secrets: &[&str]) -> String {
    secrets.iter().filter(|s| !s.is_empty()).fold(text.to_string(), |t, s| t.replace(s, "•••"))
}

pub fn alive(port: u16) -> bool {
    call(port, None, "GET", "/livez", None).is_ok_and(|r| r.status == 200)
}

pub fn session(port: u16) -> Result<String, String> {
    let reply = call(port, None, "POST", "/api/auth/desktop-session", Some(&json!({})))?;
    reply.body.get("token").and_then(Value::as_str).filter(|_| reply.status == 200).map(String::from).ok_or_else(|| "The router refused to open a session".into())
}

pub fn mask(server_mask: &str) -> String {
    match server_mask.split_once("...") {
        Some((head, tail)) => format!("{}•••••••{}", head.chars().take(4).collect::<String>(), tail.chars().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<String>()),
        None => server_mask.to_string(),
    }
}

fn used(entry: &Value) -> String {
    let requests = entry.pointer("/monthlyUsage/requests").and_then(Value::as_u64).unwrap_or(0);
    match entry.get("monthlyRequestCap").and_then(Value::as_u64).filter(|c| *c > 0) {
        Some(cap) => format!("{requests} / {cap} requests this month"),
        None => format!("{requests} requests this month"),
    }
}

fn key_from(entry: &Value) -> Option<FreeKey> {
    Some(FreeKey {
        id: entry.get("id")?.to_string(),
        platform: entry.get("platform")?.as_str()?.to_string(),
        label: entry.get("label").and_then(Value::as_str).unwrap_or_default().to_string(),
        masked: mask(entry.get("maskedKey").and_then(Value::as_str).unwrap_or_default()),
        used: used(entry),
    })
}

pub fn providers(link: &Link) -> Result<Vec<Provider>, String> {
    let body = authed(link, "GET", "/api/keys/providers", None)?;
    let mut list: Vec<Provider> = body
        .get("providers")
        .and_then(Value::as_array)
        .ok_or(UNREADABLE)
        .map(|all| {
            all.iter()
                .filter(|p| p.get("supportsChat").and_then(Value::as_bool).unwrap_or(false) && !p.get("keyless").and_then(Value::as_bool).unwrap_or(false))
                .filter_map(|p| {
                    let found = service(p.get("platform")?.as_str()?)?;
                    Some(Provider { platform: found.platform.into(), name: p.get("name")?.as_str()?.into(), url: found.url.into(), free: found.free.into(), fields: found.fields.iter().map(|f| f.to_string()).collect() })
                })
                .collect()
        })?;
    list.sort_by_key(|p| SERVICES.iter().position(|s| s.platform == p.platform));
    Ok(list)
}

pub fn keys(link: &Link) -> Result<Vec<FreeKey>, String> {
    let body = authed(link, "GET", "/api/keys", None)?;
    let all = body.as_array().ok_or(UNREADABLE)?;
    Ok(all.iter().filter(|k| !k.get("keyless").and_then(Value::as_bool).unwrap_or(false) && !nvidia_endpoint(k)).filter_map(key_from).collect())
}

pub fn add_key(link: &Link, platform: &str, key: &str, label: &str) -> Result<(), String> {
    authed(&Link { hide: &[key], ..*link }, "POST", "/api/keys", Some(&json!({ "platform": platform, "key": key, "label": label }))).map(|_| ())
}

pub fn remove_key(link: &Link, id: &str) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err("That key doesn't exist".into());
    }
    authed(link, "DELETE", &format!("/api/keys/{id}"), None).map(|_| ())
}

pub fn group_models(rows: &[Value], names: &HashMap<String, String>) -> Vec<FreeModel> {
    let mut out: Vec<FreeModel> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for row in rows {
        let text = |field: &str| row.get(field).and_then(Value::as_str);
        let (Some(id), Some(platform)) = (text("canonicalId"), text("platform")) else { continue };
        let platform = if platform == "custom" && text("endpointScope") == Some(NVIDIA_URL) { "nvidia" } else { platform };
        let keyed = row.get("keyCount").and_then(Value::as_u64).unwrap_or(0) > 0;
        if !keyed && service(platform).is_none() {
            continue;
        }
        let usable = row.get("enabled").and_then(Value::as_bool).unwrap_or(false) && keyed;
        let service = names.get(platform).cloned().unwrap_or_else(|| platform.to_string());
        let index = *at.entry(id.to_string()).or_insert_with(|| {
            out.push(FreeModel { id: id.to_string(), name: text("groupLabel").unwrap_or(id).to_string(), available: false, platforms: Vec::new() });
            out.len() - 1
        });
        let model = &mut out[index];
        model.available |= usable;
        if !model.platforms.contains(&service) {
            model.platforms.push(service);
        }
    }
    out.sort_by_key(|m| m.name.to_lowercase());
    out
}

pub fn models(link: &Link) -> Result<Vec<FreeModel>, String> {
    let providers = authed(link, "GET", "/api/keys/providers", None)?;
    let names: HashMap<String, String> = providers
        .get("providers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p.get("platform")?.as_str()?.to_string(), p.get("name")?.as_str()?.to_string())))
        .collect();
    let rows = authed(link, "GET", "/api/fallback", None)?;
    Ok(group_models(rows.as_array().ok_or(UNREADABLE)?, &names))
}

fn nvidia_endpoint(key: &Value) -> bool {
    key.get("platform").and_then(Value::as_str) == Some("custom") && key.get("baseUrl").and_then(Value::as_str).is_some_and(|u| u.trim().trim_end_matches('/') == NVIDIA_URL)
}

fn size(token: &str) -> bool {
    let core = token.strip_prefix(['a', 'e']).unwrap_or(token);
    core.strip_suffix(['b', 'm']).is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()) && n.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

pub fn display_name(model: &str) -> String {
    let base = model.rsplit('/').next().unwrap_or(model).to_lowercase();
    let words: Vec<String> = base
        .split(['-', '_'])
        .filter(|t| !t.is_empty() && !(t.starts_with('a') && size(t)))
        .map(|t| {
            if size(t) || (t.len() <= 2 && t.chars().all(|c| c.is_ascii_alphabetic())) {
                t.to_uppercase()
            } else {
                let mut chars = t.chars();
                chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
            }
        })
        .collect();
    format!("{} (NVIDIA)", words.join(" "))
}

pub fn is_chat(id: &str) -> bool {
    let lower = id.to_lowercase();
    !lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|t| !t.is_empty()).any(|t| VENDOR_KIND.is_match(t) || NOT_CHAT.iter().any(|w| t.starts_with(w) || t.ends_with(w)))
}

pub fn chat_model(model: &Value) -> Option<&str> {
    let id = model.get("id")?.as_str()?;
    (model.get("kind").is_none_or(Value::is_null) && is_chat(id)).then_some(id)
}

pub fn nvidia_first(rows: &[Value], served: &HashSet<&str>, favorites: &[String]) -> Option<Value> {
    let text = |r: &Value, field: &str| r.get(field).and_then(Value::as_str).map(str::to_string);
    let lead = |r: &Value| match text(r, "platform").as_deref() {
        Some("nvidia") => text(r, "modelId").is_some_and(|m| served.contains(m.as_str())),
        Some("custom") => text(r, "endpointScope").as_deref() == Some(NVIDIA_URL) && text(r, "modelId").is_some_and(|m| is_chat(&m)),
        _ => false,
    };
    let (mut order, rest): (Vec<&Value>, Vec<&Value>) = rows.iter().partition(|r| lead(r));
    order.sort_by_key(|r| text(r, "canonicalId").and_then(|c| favorites.iter().position(|f| *f == c)).unwrap_or(favorites.len()));
    order.extend(rest);
    let id = |r: &&Value| r.get("modelDbId").cloned();
    if order.iter().map(id).eq(rows.iter().map(|r| r.get("modelDbId").cloned())) {
        return None;
    }
    Some(order.iter().enumerate().map(|(i, r)| json!({ "modelDbId": r["modelDbId"], "priority": i + 1, "enabled": r.get("enabled").and_then(Value::as_bool).unwrap_or(true) })).collect())
}

fn reveal(link: &Link, id: u64) -> Result<String, String> {
    authed(link, "POST", &format!("/api/keys/{id}/reveal"), Some(&json!({})))?.get("key").and_then(Value::as_str).map(String::from).ok_or_else(|| UNREADABLE.into())
}

pub fn sync_nvidia(link: &Link, rediscover: bool, favorites: &[String], dir: &Path) -> Result<bool, String> {
    let keys = authed(link, "GET", "/api/keys", None)?;
    let keys = keys.as_array().ok_or(UNREADABLE)?;
    let id = |k: &Value| k.get("id").and_then(Value::as_u64);
    let nvidia: Vec<u64> = keys.iter().filter(|k| k.get("platform").and_then(Value::as_str) == Some("nvidia")).filter_map(id).collect();
    let endpoint = keys.iter().filter(|k| nvidia_endpoint(k)).find_map(id);
    let remembered = dir.join(STRATEGY_FILE);
    if nvidia.is_empty() {
        let saved = std::fs::read_to_string(&remembered).ok();
        if endpoint.is_none() && saved.is_none() {
            return Ok(false);
        }
        let strategy = saved.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "balanced".into());
        authed(link, "PUT", "/api/fallback/routing", Some(&json!({ "strategy": strategy })))?;
        if let Some(endpoint) = endpoint {
            authed(link, "DELETE", &format!("/api/keys/{endpoint}"), None)?;
        }
        let _ = std::fs::remove_file(&remembered);
        return Ok(endpoint.is_some());
    }
    let secrets = nvidia.iter().map(|k| reveal(link, *k)).collect::<Result<Vec<_>, _>>()?;
    let current = endpoint.map(|e| reveal(link, e)).transpose()?;
    let hide: Vec<&str> = secrets.iter().chain(&current).map(String::as_str).collect();
    let link = &Link { hide: &hide, ..*link };
    let secret = &secrets[0];
    if let (Some(endpoint), Some(current)) = (endpoint, &current) {
        if !secrets.contains(current) {
            authed(link, "PATCH", &format!("/api/keys/{endpoint}"), Some(&json!({ "key": secret })))?;
        }
        if !rediscover {
            return Ok(false);
        }
    }
    register_nvidia(link, endpoint, secret, favorites, &remembered)
}

fn register_nvidia(link: &Link, endpoint: Option<u64>, secret: &str, favorites: &[String], remembered: &Path) -> Result<bool, String> {
    let reference = match endpoint {
        Some(id) => json!({ "keyId": id }),
        None => json!({ "baseUrl": NVIDIA_URL, "apiKey": secret }),
    };
    let found = authed(link, "POST", "/api/keys/custom/discover-models", Some(&reference))?;
    let models = found.get("models").and_then(Value::as_array).ok_or(UNREADABLE)?;
    let served: HashSet<&str> = models.iter().filter_map(|m| m.get("id")?.as_str()).collect();
    let rows = authed(link, "GET", "/api/fallback", None)?;
    let catalog: HashSet<&str> = rows.as_array().ok_or(UNREADABLE)?.iter().filter(|r| r.get("platform").and_then(Value::as_str) == Some("nvidia")).filter_map(|r| r.get("modelId")?.as_str()).collect();
    let fresh: Vec<Value> = models
        .iter()
        .filter(|m| !m.get("registered").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(chat_model)
        .filter(|id| !catalog.contains(id))
        .map(|id| json!({ "model": id, "displayName": display_name(id) }))
        .collect();
    let mut changed = false;
    if !fresh.is_empty() {
        let mut body = reference.clone();
        body["label"] = json!("NVIDIA");
        body["models"] = json!(fresh);
        authed(link, "POST", "/api/keys/custom", Some(&body))?;
        changed = true;
    }
    let rows = authed(link, "GET", "/api/fallback", None)?;
    if let Some(order) = nvidia_first(rows.as_array().ok_or(UNREADABLE)?, &served, favorites) {
        authed(link, "PUT", "/api/fallback", Some(&order))?;
        changed = true;
    }
    if !remembered.exists() {
        let routing = authed(link, "GET", "/api/fallback/routing", None)?;
        let strategy = routing.get("strategy").and_then(Value::as_str).unwrap_or("balanced");
        std::fs::write(remembered, strategy).map_err(|_| "Fluw couldn't save the routing strategy".to_string())?;
    }
    authed(link, "PUT", "/api/fallback/routing", Some(&json!({ "strategy": "priority" })))?;
    Ok(changed)
}

pub fn unified_key(link: &Link) -> Result<String, String> {
    let body = authed(link, "GET", "/api/settings/api-key", None)?;
    body.get("apiKey").and_then(Value::as_str).map(String::from).ok_or_else(|| "The router didn't give its key".into())
}

pub fn summary(link: &Link) -> Result<(u64, u64), String> {
    let total = authed(link, "GET", "/api/analytics/summary?range=24h", None)?.get("totalRequests").and_then(Value::as_u64).unwrap_or(0);
    let recent = authed(link, "GET", "/api/analytics/requests?range=24h&limit=500", None)?;
    let fallbacks = recent.get("rows").and_then(Value::as_array).map(|rows| rows.iter().filter(|r| r.get("attemptCount").and_then(Value::as_u64).unwrap_or(0) > 1).count() as u64).unwrap_or(0);
    Ok((total, fallbacks))
}

pub fn anthropic_map(link: &Link) -> Result<(), String> {
    authed(link, "PUT", "/api/settings/anthropic-map", Some(&json!({ "default": "auto", "opus": "auto", "sonnet": "auto", "haiku": "auto" }))).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_keeps_four_and_three() {
        assert_eq!(mask("gsk_...1234"), "gsk_•••••••234");
        assert_eq!(mask("sk-or-v1-...abcd"), "sk-o•••••••bcd");
        assert_eq!(mask("****ey"), "****ey");
    }

    #[test]
    fn rows_group_by_unified_id_with_availability_and_services() {
        let row = |id: &str, label: &str, platform: &str, enabled: bool, keys: u64| json!({ "canonicalId": id, "groupLabel": label, "platform": platform, "enabled": enabled, "keyCount": keys });
        let rows = [
            row("glm-5.3-flash", "GLM 5.3 Flash", "blaze", true, 0),
            row("glm-5.3-flash", "GLM 5.3 Flash", "nvidia", true, 1),
            row("glm-5.3-flash", "GLM 5.3 Flash", "groq", true, 0),
            row("deepseek-v4.1-flash", "DeepSeek V4.1 Flash", "zro", true, 1),
            row("kimi-k3-nvidia-direct", "Kimi K3 NVIDIA Direct", "waterfall", true, 0),
            row("gemini-3.5-flash", "Gemini 3.5 Flash", "google", true, 0),
            row("minimax-m3.1-flash", "MiniMax M3.1 Flash", "nvidia", false, 1),
            row("minimax-m3.1-flash", "MiniMax M3.1 Flash", "nvidia", true, 1),
            json!({ "platform": "nvidia" }),
        ];
        let names = HashMap::from([("nvidia".to_string(), "NVIDIA NIM".to_string()), ("zro".to_string(), "Zro".to_string()), ("groq".to_string(), "Groq".to_string())]);
        let list = group_models(&rows, &names);
        let ids: Vec<&str> = list.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["deepseek-v4.1-flash", "gemini-3.5-flash", "glm-5.3-flash", "minimax-m3.1-flash"]);
        assert_eq!(list[2], FreeModel { id: "glm-5.3-flash".into(), name: "GLM 5.3 Flash".into(), available: true, platforms: vec!["NVIDIA NIM".into(), "Groq".into()] });
        assert_eq!((list[0].available, list[0].platforms.clone()), (true, vec!["Zro".to_string()]));
        assert_eq!((list[1].available, list[1].platforms.clone()), (false, vec!["google".to_string()]));
        assert_eq!((list[3].available, list[3].platforms.len()), (true, 1));
    }

    const SERVED: &str = "bigcode/starcoder2-15b fastino/gliner2-pii google/gemma-3-12b-it google/gemma-3-4b-it minimaxai/minimax-m3.1-flash moonshotai/kimi-k3.1-pro nvidia/ai-synthetic-video-detector nvidia/cosmos-reason2-8b nvidia/embed-qa-4 nvidia/ising-calibration-1.5-31b nvidia/llama-3.1-nemoguard-8b-topic-control nvidia/llama-3.1-nemotron-safety-guard-8b-v3 nvidia/llama-3.2-nemoretriever-1b-vlm-embed-v1 nvidia/llama-3.2-nv-embedqa-1b-v1 nvidia/nemotron-3-nano-omni-30b-a3b-reasoning nvidia/nemotron-3-ultra-550b-a55b nvidia/nemotron-3.5-bolt-e4b nvidia/nemotron-3.5-decision-8b nvidia/nemotron-3.5-embed-1b nvidia/nemotron-3.5-embed-8b nvidia/nemotron-3.5-lightning-30b-a3b nvidia/nemotron-3.5-super-vl-120b-a12b nvidia/nv-embedqa-mistral-7b-v2 nvidia/nvclip nvidia/riva-translate-4b-instruct-v2 perplexity-ai/pplx-decider-v1.3 poolside/laguna-xs-2.1 qwen/qwen4-35b-a3b snowflake/arctic-embed-l stepfun-ai/step-5-preview thinkingmachines/inkling-2-mini thinkingmachines/inkling-2-small z-ai/glm-5.3-flash";

    #[test]
    fn only_chat_models_pass_and_get_catalog_style_names() {
        let chat: Vec<&str> = SERVED.split(' ').filter(|id| chat_model(&json!({ "id": id })).is_some()).collect();
        assert_eq!(
            chat,
            [
                "google/gemma-3-12b-it", "google/gemma-3-4b-it", "minimaxai/minimax-m3.1-flash", "moonshotai/kimi-k3.1-pro", "nvidia/cosmos-reason2-8b",
                "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning", "nvidia/nemotron-3-ultra-550b-a55b", "nvidia/nemotron-3.5-bolt-e4b", "nvidia/nemotron-3.5-lightning-30b-a3b",
                "nvidia/nemotron-3.5-super-vl-120b-a12b", "poolside/laguna-xs-2.1", "qwen/qwen4-35b-a3b", "stepfun-ai/step-5-preview", "thinkingmachines/inkling-2-mini",
                "thinkingmachines/inkling-2-small", "z-ai/glm-5.3-flash",
            ]
        );
        assert!(chat_model(&json!({ "id": "x/chat-model", "kind": "image" })).is_none());
        for (id, chat) in [("qwen/qwen3-coder-480b", true), ("acme/eclipse-70b", true), ("acme/copilot-8b", true), ("bigcode/starcoder2-15b", false), ("stabilityai/sdxl-turbo", false), ("openai/whisper-large-v3", false), ("baai/bge-m3", false)] {
            assert_eq!(is_chat(id), chat, "{id}");
        }
        let names: Vec<String> = ["moonshotai/kimi-k3.1-pro", "nvidia/nemotron-3-ultra-550b-a55b", "nvidia/nemotron-3.5-bolt-e4b", "google/gemma-3-12b-it", "nvidia/nemotron-3.5-super-vl-120b-a12b", "poolside/laguna-xs-2.1"].map(display_name).to_vec();
        assert_eq!(names, ["Kimi K3.1 Pro (NVIDIA)", "Nemotron 3 Ultra 550B (NVIDIA)", "Nemotron 3.5 Bolt E4B (NVIDIA)", "Gemma 3 12B IT (NVIDIA)", "Nemotron 3.5 Super VL 120B (NVIDIA)", "Laguna XS 2.1 (NVIDIA)"]);
    }

    #[test]
    fn nvidia_favorites_lead_then_other_nvidia_chat_models_then_the_rest_in_order() {
        let row = |id: u64, platform: &str, model: &str, canon: &str, scope: Option<&str>, enabled: bool| json!({ "modelDbId": id, "platform": platform, "modelId": model, "canonicalId": canon, "endpointScope": scope, "enabled": enabled });
        let rows = [
            row(1, "groq", "glm-5.3-flash", "glm-5.3-flash", None, true),
            row(5, "nvidia", "deepseek-ai/deepseek-v4-flash", "deepseek-v4-flash", None, true),
            row(2, "nvidia", "z-ai/glm-5.3-flash", "glm-5.3-flash", None, false),
            row(3, "custom", "local", "local", Some("http://127.0.0.1:1234/v1"), true),
            row(8, "custom", "bigcode/starcoder2-15b", "starcoder2-15b", Some(NVIDIA_URL), true),
            row(7, "custom", "google/gemma-3-4b-it", "gemma-3-4b-it", Some(NVIDIA_URL), true),
            row(9, "custom", "moonshotai/kimi-k3.1-pro", "kimi-k3.1-pro", Some(NVIDIA_URL), true),
        ];
        let served = HashSet::from(["z-ai/glm-5.3-flash", "moonshotai/kimi-k3.1-pro", "bigcode/starcoder2-15b", "google/gemma-3-4b-it"]);
        let favorites = ["kimi-k3.1-pro".to_string(), "glm-5.3-flash".to_string(), "absent".to_string()];
        let pairs = |order: Value| -> Vec<(u64, u64, bool)> { order.as_array().unwrap().iter().map(|e| (e["modelDbId"].as_u64().unwrap(), e["priority"].as_u64().unwrap(), e["enabled"].as_bool().unwrap())).collect() };
        let order = nvidia_first(&rows, &served, &favorites).unwrap();
        assert_eq!(pairs(order), [(9, 1, true), (2, 2, false), (7, 3, true), (1, 4, true), (5, 5, true), (3, 6, true), (8, 7, true)]);
        let sorted: Vec<Value> = [9, 2, 7, 1, 5, 3, 8].iter().map(|id| rows.iter().find(|r| r["modelDbId"] == *id).unwrap().clone()).collect();
        assert_eq!(nvidia_first(&sorted, &served, &favorites), None);
        let ids: Vec<u64> = pairs(nvidia_first(&sorted, &served, &["glm-5.3-flash".to_string()]).unwrap()).into_iter().map(|p| p.0).collect();
        assert_eq!(ids, [2, 9, 7, 1, 5, 3, 8]);
    }

    #[test]
    fn the_nvidia_endpoint_counts_as_the_nvidia_service_and_is_hidden_from_keys() {
        let rows = [
            json!({ "canonicalId": "kimi-k3.1-pro", "groupLabel": "Kimi K3.1 Pro", "platform": "custom", "endpointScope": NVIDIA_URL, "enabled": true, "keyCount": 1 }),
            json!({ "canonicalId": "glm-5.3-flash", "groupLabel": "GLM 5.3 Flash", "platform": "nvidia", "enabled": true, "keyCount": 1 }),
        ];
        let names = HashMap::from([("nvidia".to_string(), "NVIDIA NIM".to_string())]);
        let list = group_models(&rows, &names);
        assert_eq!(list[1], FreeModel { id: "kimi-k3.1-pro".into(), name: "Kimi K3.1 Pro".into(), available: true, platforms: vec!["NVIDIA NIM".into()] });
        assert!(nvidia_endpoint(&json!({ "platform": "custom", "baseUrl": "https://integrate.api.nvidia.com/v1/" })));
        assert!(!nvidia_endpoint(&json!({ "platform": "nvidia", "baseUrl": NVIDIA_URL })));
    }

    #[test]
    fn unchunk_joins_chunks() {
        assert_eq!(unchunk(b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n").unwrap(), b"Wikipedia");
    }

    fn serve(reply: &'static [u8]) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(reply);
                let _ = stream.shutdown(std::net::Shutdown::Write);
                while stream.read(&mut buf).is_ok_and(|n| n > 0) {}
            }
        });
        port
    }

    #[test]
    fn truncated_chunked_reply_is_an_error() {
        let port = serve(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n[1,2\r\n");
        assert!(call(port, None, "GET", "/x", None).is_err());
    }

    #[test]
    fn body_shorter_than_content_length_is_an_error() {
        let port = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n[1,2");
        assert!(call(port, None, "GET", "/x", None).is_err());
    }

    #[test]
    fn empty_success_body_is_an_error() {
        let port = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        let link = Link { port, token: "t", hide: &[] };
        assert!(keys(&link).is_err());
        let port = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nnope");
        assert!(keys(&Link { port, token: "t", hide: &[] }).is_err());
    }

    #[test]
    fn a_key_echoed_across_the_cut_never_reaches_the_error() {
        let key = "nvapi-abcdefghijklmnopqrstuvwxyz0123456789";
        let body = json!({ "error": { "message": format!("{}{key} rejected", "x".repeat(190)) } }).to_string();
        let reply: &'static [u8] = Box::leak(format!("HTTP/1.1 502 Bad Gateway\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes().into_boxed_slice());
        let err = add_key(&Link { port: serve(reply), token: "t", hide: &[] }, "nvidia", key, "").unwrap_err();
        assert!(!err.contains(&key[..5]), "{err}");
        assert!(err.contains("•••"), "{err}");
        let other = "nvapi-second-key-0000000000000000000000";
        let err = authed(&Link { port: serve(reply), token: "t", hide: &[other, key] }, "GET", "/x", None).unwrap_err();
        assert!(!err.contains(&key[..5]), "{err}");
    }

    #[test]
    fn complete_reply_parses() {
        let port = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]");
        assert_eq!(keys(&Link { port, token: "t", hide: &[] }).unwrap(), vec![]);
    }
}
