use crate::accounts::{Accounts, Provider};
use crate::agent::launch;
use crate::chat_commands::blocking;
use crate::process;
use crate::store::DataDir;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use tauri::State;
use toml_edit::{Array, DocumentMut, Item, Table, value};

const COMMAND: &str = "cmd.exe";
const ARGS: [&str; 6] = ["/c", "cd", "/d", "%LOCALAPPDATA%\\Roblox", "&&", ".\\mcp.bat"];
const KEY: &str = "roblox";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Presence {
    Installed,
    Missing,
    NoCli,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RobloxMcp {
    pub launcher: bool,
    pub claude: Presence,
    pub codex: Presence,
}

pub struct Paths {
    pub launcher: PathBuf,
    pub claude_dir: PathBuf,
    pub claude_json: PathBuf,
    pub codex_config: PathBuf,
    pub claude_cli: bool,
    pub codex_cli: bool,
}

fn looks_roblox(command: &str, args: &[String]) -> bool {
    let line = format!("{command} {}", args.join(" ")).to_lowercase();
    line.contains("roblox") && line.contains("mcp.bat")
}

fn json_roblox(name: &str, entry: &Value) -> bool {
    let args: Vec<String> = entry.get("args").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    name.eq_ignore_ascii_case(KEY) || looks_roblox(entry.get("command").and_then(Value::as_str).unwrap_or(""), &args)
}

fn toml_roblox(name: &str, item: &Item) -> bool {
    let command = item.get("command").and_then(Item::as_str).unwrap_or("");
    let args: Vec<String> = item.get("args").and_then(Item::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    name.eq_ignore_ascii_case(KEY) || looks_roblox(command, &args)
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text.trim_start_matches('\u{feff}').to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Couldn't read {}: {e}", path.display())),
    }
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Couldn't create {}: {e}", parent.display()))?;
    }
    let temp = path.with_extension("fluw-tmp");
    fs::write(&temp, text).map_err(|e| format!("Couldn't write {}: {e}", temp.display()))?;
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("Couldn't write {}: {e}", path.display())
    })
}

fn claude_has(path: &Path) -> Result<bool, String> {
    let Some(text) = read_text(path)? else { return Ok(false) };
    let doc: Value = serde_json::from_str(&text).map_err(|_| format!("{} isn't valid JSON", path.display()))?;
    Ok(doc.get("mcpServers").and_then(Value::as_object).is_some_and(|m| m.iter().any(|(k, v)| json_roblox(k, v))))
}

fn parse_toml(path: &Path) -> Result<Option<DocumentMut>, String> {
    let Some(text) = read_text(path)? else { return Ok(None) };
    text.parse::<DocumentMut>().map(Some).map_err(|_| format!("{} isn't valid TOML", path.display()))
}

fn roblox_tables(doc: &DocumentMut) -> Vec<String> {
    doc.get("mcp_servers")
        .and_then(Item::as_table_like)
        .map(|t| t.iter().filter(|(k, v)| toml_roblox(k, v)).map(|(k, _)| k.to_string()).collect())
        .unwrap_or_default()
}

fn codex_clean(path: &Path) -> Result<bool, String> {
    Ok(parse_toml(path)?.is_some_and(|d| roblox_tables(&d) == [KEY]))
}

pub fn status(paths: &Paths) -> Result<RobloxMcp, String> {
    let claude = if !paths.claude_cli {
        Presence::NoCli
    } else if claude_has(&paths.claude_json)? {
        Presence::Installed
    } else {
        Presence::Missing
    };
    let codex = if !paths.codex_cli {
        Presence::NoCli
    } else if codex_clean(&paths.codex_config)? {
        Presence::Installed
    } else {
        Presence::Missing
    };
    Ok(RobloxMcp { launcher: paths.launcher.is_file(), claude, codex })
}

fn install_claude(path: &Path) -> Result<(), String> {
    if claude_has(path)? {
        return Ok(());
    }
    let mut doc: Value = match read_text(path)? {
        Some(text) => serde_json::from_str(&text).map_err(|_| format!("{} isn't valid JSON", path.display()))?,
        None => json!({}),
    };
    let root = doc.as_object_mut().ok_or_else(|| format!("{} isn't a JSON object", path.display()))?;
    let servers = root.entry("mcpServers").or_insert_with(|| json!({}));
    let servers = servers.as_object_mut().ok_or_else(|| format!("mcpServers in {} isn't an object", path.display()))?;
    servers.insert(KEY.into(), json!({ "type": "stdio", "command": COMMAND, "args": ARGS, "env": {} }));
    write_atomic(path, &serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?)
}

fn install_codex(path: &Path) -> Result<(), String> {
    let mut doc = parse_toml(path)?.unwrap_or_default();
    let found = roblox_tables(&doc);
    if found == [KEY] {
        return Ok(());
    }
    if doc.get("mcp_servers").is_none() {
        let mut servers = Table::new();
        servers.set_implicit(true);
        doc["mcp_servers"] = Item::Table(servers);
    }
    let servers = doc["mcp_servers"].as_table_like_mut().ok_or_else(|| format!("mcp_servers in {} isn't a table", path.display()))?;
    let prefix = found.first().and_then(|n| servers.get(n)).and_then(Item::as_table).and_then(|t| t.decor().prefix().cloned());
    for name in &found {
        servers.remove(name);
    }
    let mut entry = Table::new();
    if let Some(prefix) = prefix {
        entry.decor_mut().set_prefix(prefix);
    }
    entry["command"] = value(COMMAND);
    entry["args"] = value(ARGS.iter().copied().collect::<Array>());
    servers.insert(KEY, Item::Table(entry));
    write_atomic(path, &doc.to_string())
}

pub fn install(paths: &Paths) -> Result<RobloxMcp, String> {
    if !paths.launcher.is_file() {
        return Err(crate::studio::MCP_OFF.into());
    }
    if paths.claude_cli {
        install_claude(&paths.claude_json)?;
    }
    if paths.codex_cli {
        install_codex(&paths.codex_config)?;
    }
    status(paths)
}

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"fluw","version":"1"}}}"#;
const WAIT: Duration = Duration::from_secs(15);
const HIDDEN: &str = "•••";
const SECRET_TABLES: [&str; 4] = ["env", "headers", "http_headers", "env_http_headers"];
const LOCKED: &str = "Edit .mcp.json in the project";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cli {
    Claude,
    Codex,
}

impl Cli {
    fn label(self) -> &'static str {
        match self {
            Cli::Claude => "Claude Code",
            Cli::Codex => "Codex",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub name: String,
    pub title: String,
    pub plugin: Option<String>,
    pub kind: String,
    pub command: String,
    pub env_names: Vec<String>,
    pub clis: Vec<Cli>,
    pub scope: String,
    pub on: bool,
    pub roblox: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct McpTest {
    pub ok: bool,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub clis: Vec<Cli>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub file: String,
    pub before: String,
    pub after: String,
}

struct Found {
    cli: Cli,
    scope: &'static str,
    locked: bool,
    plugin: Option<String>,
    entry: Entry,
}

impl Entry {
    fn http(&self) -> bool {
        self.kind == "http"
    }

    fn roblox(&self) -> bool {
        self.name.eq_ignore_ascii_case(KEY) || looks_roblox(&self.command, &self.args)
    }

    fn line(&self) -> String {
        if self.http() {
            return self.url.clone();
        }
        std::iter::once(&self.command).chain(&self.args).map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect::<Vec<_>>().join(" ")
    }

    fn to_json(&self) -> Value {
        if self.http() {
            json!({ "type": "http", "url": self.url })
        } else {
            json!({ "type": "stdio", "command": self.command, "args": self.args, "env": self.env })
        }
    }

    fn to_toml(&self) -> Table {
        let mut table = Table::new();
        if self.http() {
            table["url"] = value(&self.url);
            return table;
        }
        table["command"] = value(&self.command);
        table["args"] = value(self.args.iter().map(String::as_str).collect::<Array>());
        if !self.env.is_empty() {
            let mut env = toml_edit::InlineTable::new();
            for (k, v) in &self.env {
                env.insert(k, v.as_str().into());
            }
            table["env"] = value(env);
        }
        table
    }
}

fn json_strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn from_json(name: &str, v: &Value) -> Entry {
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let url = text("url");
    let http = !url.is_empty() || matches!(v.get("type").and_then(Value::as_str), Some("http" | "sse"));
    let env = v.get("env").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
    Entry { name: name.into(), kind: if http { "http" } else { "stdio" }.into(), command: text("command"), args: json_strings(v.get("args")), url, env, clis: vec![] }
}

fn from_toml(name: &str, item: &Item) -> Entry {
    let text = |k: &str| item.get(k).and_then(Item::as_str).unwrap_or("").to_string();
    let url = text("url");
    let args = item.get("args").and_then(Item::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let env = item.get("env").and_then(Item::as_table_like).map(|t| t.iter().map(|(k, v)| (k.to_string(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
    Entry { name: name.into(), kind: if url.is_empty() { "stdio" } else { "http" }.into(), command: text("command"), args, url, env, clis: vec![] }
}

fn read_json(path: &Path) -> Result<Option<Value>, String> {
    let Some(text) = read_text(path)? else { return Ok(None) };
    serde_json::from_str(&text).map(Some).map_err(|_| format!("{} isn't valid JSON", path.display()))
}

fn same_dir(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    norm(a) == norm(b)
}

fn project_key(doc: &Value, project: &str) -> Option<String> {
    doc.get("projects")?.as_object()?.keys().find(|k| same_dir(k, project)).cloned()
}

fn push_json(out: &mut Vec<Found>, servers: Option<&Value>, scope: &'static str, locked: bool) {
    for (name, v) in servers.and_then(Value::as_object).into_iter().flatten() {
        out.push(Found { cli: Cli::Claude, scope, locked, plugin: None, entry: from_json(name, v) });
    }
}

fn plugin_found(out: &mut Vec<Found>, claude_dir: &Path) {
    let read = |path: PathBuf| read_json(&path).ok().flatten();
    let (Some(settings), Some(installed)) = (read(claude_dir.join("settings.json")), read(claude_dir.join("plugins").join("installed_plugins.json"))) else { return };
    for (key, enabled) in settings.get("enabledPlugins").and_then(Value::as_object).into_iter().flatten() {
        if enabled != &json!(true) {
            continue;
        }
        let Some(dir) = installed.pointer(&format!("/plugins/{}/0/installPath", key.replace('~', "~0").replace('/', "~1"))).and_then(Value::as_str) else { continue };
        let plugin = key.split('@').next().unwrap_or(key);
        for file in [Path::new(dir).join(".mcp.json"), Path::new(dir).join(".claude-plugin").join("plugin.json")] {
            let Some(doc) = read(file) else { continue };
            for (server, v) in doc.get("mcpServers").and_then(Value::as_object).into_iter().flatten() {
                let name = format!("plugin:{plugin}:{server}");
                if !out.iter().any(|f| f.entry.name == name) {
                    out.push(Found { cli: Cli::Claude, scope: "plugin", locked: true, plugin: Some(plugin.into()), entry: from_json(&name, v) });
                }
            }
        }
    }
}

fn managed(items: &[&Found]) -> Result<(), String> {
    match items.iter().find_map(|f| f.plugin.as_deref()) {
        Some(plugin) => Err(format!("Managed by the {plugin} plugin in Claude Code")),
        None => Ok(()),
    }
}

fn found(paths: &Paths, project: &str) -> Result<Vec<Found>, String> {
    let mut out = Vec::new();
    if let Some(doc) = read_json(&paths.claude_json)? {
        push_json(&mut out, doc.get("mcpServers"), "user", false);
        if let Some(key) = project_key(&doc, project) {
            push_json(&mut out, doc["projects"][&key].get("mcpServers"), "project", false);
        }
    }
    if let Some(doc) = read_json(&Path::new(project).join(".mcp.json"))? {
        push_json(&mut out, doc.get("mcpServers"), "project", true);
    }
    plugin_found(&mut out, &paths.claude_dir);
    if let Some(doc) = parse_toml(&paths.codex_config)? {
        for (name, item) in doc.get("mcp_servers").and_then(Item::as_table_like).into_iter().flat_map(|t| t.iter()) {
            out.push(Found { cli: Cli::Codex, scope: "user", locked: false, plugin: None, entry: from_toml(name, item) });
        }
    }
    Ok(out)
}

fn group_of(f: &Found) -> String {
    if f.entry.roblox() { KEY.into() } else { f.entry.name.clone() }
}

fn groups(found: &[Found]) -> Vec<Vec<&Found>> {
    let mut out: Vec<(String, Vec<&Found>)> = Vec::new();
    for f in found {
        let key = group_of(f);
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, items)) => items.push(f),
            None => out.push((key, vec![f])),
        }
    }
    out.into_iter().map(|(_, items)| items).collect()
}

fn group<'a>(found: &'a [Found], name: &str) -> Result<Vec<&'a Found>, String> {
    groups(found).into_iter().find(|items| items[0].entry.name == name).ok_or_else(|| format!("{name} wasn't found"))
}

fn row(items: &[&Found], off: &[String]) -> McpServer {
    let first = &items[0].entry;
    let mut clis = Vec::new();
    for f in items {
        if !clis.contains(&f.cli) {
            clis.push(f.cli);
        }
    }
    let claude: Vec<_> = items.iter().filter(|f| f.cli == Cli::Claude).collect();
    let plugin = items[0].plugin.clone();
    let title = match &plugin {
        Some(p) => first.name.strip_prefix(&format!("plugin:{p}:")).unwrap_or(&first.name).to_string(),
        None => first.name.clone(),
    };
    McpServer {
        name: first.name.clone(),
        title,
        plugin,
        kind: first.kind.clone(),
        command: first.line(),
        env_names: first.env.keys().cloned().collect(),
        clis,
        scope: items[0].scope.into(),
        on: !items.iter().any(|f| off.contains(&f.entry.name)),
        roblox: first.roblox(),
        locked: !claude.is_empty() && claude.iter().all(|f| f.locked),
    }
}

pub fn list(paths: &Paths, project: &str, off: &[String]) -> Result<Vec<McpServer>, String> {
    let found = found(paths, project)?;
    Ok(groups(&found).iter().map(|items| row(items, off)).collect())
}

fn read_off(path: &Path) -> Vec<String> {
    read_text(path).ok().flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub const BUILT_IN: &str = "fluw is built into Fluw and can't be changed";

pub fn with_built_in(mut rows: Vec<McpServer>) -> Vec<McpServer> {
    rows.retain(|r| !r.name.eq_ignore_ascii_case(crate::tools::NAME));
    let fluw = McpServer {
        name: crate::tools::NAME.into(),
        title: crate::tools::NAME.into(),
        plugin: None,
        kind: "stdio".into(),
        command: "Workspace tools for the agents".into(),
        env_names: Vec::new(),
        clis: vec![Cli::Claude, Cli::Codex],
        scope: "builtin".into(),
        on: true,
        roblox: false,
        locked: true,
    };
    rows.insert(0, fluw);
    rows
}

pub fn set_on(paths: &Paths, project: &str, off_file: &Path, name: &str, on: bool) -> Result<Vec<McpServer>, String> {
    if name.eq_ignore_ascii_case(crate::tools::NAME) {
        return Err(BUILT_IN.into());
    }
    let found = found(paths, project)?;
    let keys: Vec<String> = group(&found, name)?.iter().map(|f| f.entry.name.clone()).collect();
    let mut off: Vec<String> = read_off(off_file).into_iter().filter(|n| !keys.contains(n)).collect();
    if !on {
        for key in keys {
            if !off.contains(&key) {
                off.push(key);
            }
        }
    }
    write_atomic(off_file, &serde_json::to_string(&off).map_err(|e| e.to_string())?)?;
    Ok(groups(&found).iter().map(|items| row(items, &off)).collect())
}

pub fn codex_keys(config: &Path) -> Vec<String> {
    let Ok(Some(doc)) = parse_toml(config) else { return Vec::new() };
    doc.get("mcp_servers").and_then(Item::as_table_like).map(|t| t.iter().map(|(k, _)| k.to_string()).collect()).unwrap_or_default()
}

fn claude_doc(path: &Path) -> Result<Value, String> {
    let doc = read_json(path)?.unwrap_or_else(|| json!({}));
    if doc.is_object() { Ok(doc) } else { Err(format!("{} isn't a JSON object", path.display())) }
}

fn claude_insert(doc: &mut Value, entry: &Entry) -> Result<(), String> {
    let servers = doc.as_object_mut().ok_or("Not a JSON object")?.entry("mcpServers").or_insert_with(|| json!({}));
    servers.as_object_mut().ok_or("mcpServers isn't an object")?.insert(entry.name.clone(), entry.to_json());
    Ok(())
}

fn codex_insert(doc: &mut DocumentMut, entry: &Entry) -> Result<(), String> {
    if doc.get("mcp_servers").is_none() {
        let mut servers = Table::new();
        servers.set_implicit(true);
        doc["mcp_servers"] = Item::Table(servers);
    }
    doc["mcp_servers"].as_table_like_mut().ok_or("mcp_servers isn't a table")?.insert(&entry.name, Item::Table(entry.to_toml()));
    Ok(())
}

fn write_json(path: &Path, doc: &Value) -> Result<(), String> {
    write_atomic(path, &serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?)
}

fn hide_json(servers: &mut Value) {
    for server in servers.as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
        for table in SECRET_TABLES {
            for v in server.get_mut(table).and_then(Value::as_object_mut).into_iter().flat_map(|m| m.values_mut()) {
                *v = json!(HIDDEN);
            }
        }
    }
}

fn claude_view(doc: &Value) -> String {
    let Some(mut servers) = doc.get("mcpServers").cloned() else { return String::new() };
    hide_json(&mut servers);
    serde_json::to_string_pretty(&json!({ "mcpServers": servers })).unwrap_or_default()
}

fn codex_view(doc: &DocumentMut) -> String {
    let Some(mut servers) = doc.get("mcp_servers").cloned() else { return String::new() };
    for (_, server) in servers.as_table_like_mut().into_iter().flat_map(|t| t.iter_mut()) {
        for table in SECRET_TABLES {
            for (_, v) in server.get_mut(table).and_then(Item::as_table_like_mut).into_iter().flat_map(|t| t.iter_mut()) {
                *v = value(HIDDEN);
            }
        }
    }
    let mut view = DocumentMut::new();
    view["mcp_servers"] = servers;
    view.to_string().trim_start().to_string()
}

fn check(entry: &Entry) -> Result<(), String> {
    if entry.name.is_empty() || !entry.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("Use letters, digits, - or _ in the name".into());
    }
    if entry.name.eq_ignore_ascii_case(crate::tools::NAME) {
        return Err("fluw is reserved for the tools built into Fluw".into());
    }
    if entry.http() && !entry.url.starts_with("http") || !entry.http() && entry.command.trim().is_empty() {
        return Err("Enter a command or URL".into());
    }
    if entry.clis.is_empty() {
        return Err("Pick Claude Code, Codex or both".into());
    }
    Ok(())
}

pub fn preview(paths: &Paths, entry: &Entry) -> Result<Vec<Change>, String> {
    check(entry)?;
    let mut out = Vec::new();
    for cli in &entry.clis {
        out.push(match cli {
            Cli::Claude => {
                let mut doc = claude_doc(&paths.claude_json)?;
                let before = claude_view(&doc);
                claude_insert(&mut doc, entry)?;
                Change { file: paths.claude_json.display().to_string(), before, after: claude_view(&doc) }
            }
            Cli::Codex => {
                let mut doc = parse_toml(&paths.codex_config)?.unwrap_or_default();
                let before = codex_view(&doc);
                codex_insert(&mut doc, entry)?;
                Change { file: paths.codex_config.display().to_string(), before, after: codex_view(&doc) }
            }
        });
    }
    Ok(out)
}

fn put(paths: &Paths, cli: Cli, entry: &Entry) -> Result<(), String> {
    match cli {
        Cli::Claude => {
            let mut doc = claude_doc(&paths.claude_json)?;
            claude_insert(&mut doc, entry)?;
            write_json(&paths.claude_json, &doc)
        }
        Cli::Codex => {
            let mut doc = parse_toml(&paths.codex_config)?.unwrap_or_default();
            codex_insert(&mut doc, entry)?;
            write_atomic(&paths.codex_config, &doc.to_string())
        }
    }
}

pub fn add(paths: &Paths, project: &str, entry: &Entry) -> Result<(), String> {
    check(entry)?;
    let found = found(paths, project)?;
    for cli in &entry.clis {
        if found.iter().any(|f| f.cli == *cli && f.entry.name == entry.name) {
            return Err(format!("{} already exists in {}", entry.name, cli.label()));
        }
    }
    for cli in &entry.clis {
        put(paths, *cli, entry)?;
    }
    Ok(())
}

pub fn remove(paths: &Paths, project: &str, name: &str, cli: Cli) -> Result<(), String> {
    let found = found(paths, project)?;
    let items: Vec<&Found> = group(&found, name)?.into_iter().filter(|f| f.cli == cli).collect();
    managed(&items)?;
    if items.is_empty() {
        return Err(format!("{name} isn't in {}", cli.label()));
    }
    let names: Vec<&str> = items.iter().filter(|f| !f.locked).map(|f| f.entry.name.as_str()).collect();
    if names.is_empty() {
        return Err(LOCKED.into());
    }
    match cli {
        Cli::Claude => {
            let mut doc = claude_doc(&paths.claude_json)?;
            let key = project_key(&doc, project);
            let mut places = vec!["/mcpServers".to_string()];
            places.extend(key.map(|k| format!("/projects/{}/mcpServers", k.replace('~', "~0").replace('/', "~1"))));
            for place in places {
                if let Some(m) = doc.pointer_mut(&place).and_then(Value::as_object_mut) {
                    for n in &names {
                        m.shift_remove(*n);
                    }
                }
            }
            write_json(&paths.claude_json, &doc)
        }
        Cli::Codex => {
            let mut doc = parse_toml(&paths.codex_config)?.unwrap_or_default();
            if let Some(servers) = doc.get_mut("mcp_servers").and_then(Item::as_table_like_mut) {
                for n in &names {
                    servers.remove(n);
                }
            }
            write_atomic(&paths.codex_config, &doc.to_string())
        }
    }
}

pub fn copy(paths: &Paths, project: &str, name: &str, to: Cli) -> Result<(), String> {
    let found = found(paths, project)?;
    let items = group(&found, name)?;
    managed(&items)?;
    if items.iter().any(|f| f.cli == to) {
        return Err(format!("{name} already exists in {}", to.label()));
    }
    let mut entry = items[0].entry.clone();
    entry.name = name.into();
    put(paths, to, &entry)
}

fn short(text: &str, env: &BTreeMap<String, String>) -> String {
    let mut line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("No reply").to_string();
    for v in env.values().filter(|v| !v.is_empty()) {
        line = line.replace(v.as_str(), HIDDEN);
    }
    line.chars().take(80).collect()
}

fn spawn(entry: &Entry, cwd: &Path) -> std::io::Result<Child> {
    let start = |program: &str| process::command(program, cwd).args(&entry.args).envs(&entry.env).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    match start(&entry.command) {
        Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::NotFound && Path::new(&entry.command).extension().is_none() => start(&format!("{}.cmd", entry.command)).map_err(|_| e),
        other => other,
    }
}

fn lines_of(stream: impl std::io::Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

fn test_stdio(entry: &Entry, cwd: &Path, wait: Duration) -> McpTest {
    let fail = |text: &str| McpTest { ok: false, text: short(text, &entry.env) };
    let mut child = match spawn(entry, cwd) {
        Ok(child) => child,
        Err(e) => return fail(&format!("Couldn't start {}: {e}", entry.command)),
    };
    let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        process::kill_tree(child.id());
        let _ = child.wait();
        return fail("No reply");
    };
    let (out, err) = (lines_of(stdout), lines_of(stderr));
    let _ = writeln!(stdin, "{INIT}").and_then(|_| stdin.flush());
    let end = Instant::now() + wait;
    let result = loop {
        match out.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
                if msg.get("id") != Some(&json!(1)) {
                    continue;
                }
                break match msg.get("error") {
                    Some(error) => fail(error.get("message").and_then(Value::as_str).unwrap_or("Error")),
                    None => McpTest { ok: true, text: "Responds".into() },
                };
            }
            Err(RecvTimeoutError::Timeout) => break fail("No reply"),
            Err(RecvTimeoutError::Disconnected) => {
                let said: Vec<String> = std::iter::from_fn(|| err.recv_timeout(Duration::from_millis(500)).ok()).take(20).collect();
                break fail(&said.join("\n"));
            }
        }
    };
    process::kill_tree(child.id());
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn test_http(url: &str, wait: Duration) -> McpTest {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let secs = format!("{:.1}", wait.as_secs_f64());
    let out = process::command(if cfg!(windows) { "curl.exe" } else { "curl" }, Path::new("."))
        .args(["-s", "-o", null, "-w", "%{http_code}", "-m", &secs, "-X", "POST", "-H", "Content-Type: application/json", "-H", "Accept: application/json, text/event-stream", "--data-binary", INIT, url])
        .output();
    let code: u16 = out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0);
    match code {
        200..=299 => McpTest { ok: true, text: "Responds".into() },
        401 => McpTest { ok: true, text: "Needs sign-in".into() },
        0 => McpTest { ok: false, text: "No reply".into() },
        _ => McpTest { ok: false, text: format!("HTTP {code}") },
    }
}

pub fn test_entry(entry: &Entry, cwd: &Path, wait: Duration) -> McpTest {
    if entry.http() { test_http(&entry.url, wait) } else { test_stdio(entry, cwd, wait) }
}

pub fn test(paths: &Paths, project: &str, name: &str, wait: Duration) -> Result<McpTest, String> {
    let found = found(paths, project)?;
    let entry = group(&found, name)?[0].entry.clone();
    Ok(test_entry(&entry, Path::new(project), wait))
}

fn paths_of(accounts: &Accounts) -> Paths {
    let homes = accounts.homes();
    let launcher = dirs::data_local_dir().unwrap_or_default().join("Roblox").join("mcp.bat");
    Paths {
        launcher,
        claude_dir: homes.claude_dir(),
        claude_json: homes.claude_json(),
        codex_config: homes.codex.join("config.toml"),
        claude_cli: accounts.exe(Provider::Claude).is_some(),
        codex_cli: accounts.exe(Provider::Codex).is_some(),
    }
}

#[tauri::command]
pub async fn roblox_mcp_status(accounts: State<'_, Arc<Accounts>>) -> Result<RobloxMcp, String> {
    let accounts = accounts.inner().clone();
    blocking(move || status(&paths_of(&accounts))).await
}

#[tauri::command]
pub async fn roblox_mcp_install(accounts: State<'_, Arc<Accounts>>) -> Result<RobloxMcp, String> {
    let accounts = accounts.inner().clone();
    blocking(move || {
        let result = install(&paths_of(&accounts))?;
        prepare_all(&accounts)?;
        Ok(result)
    })
    .await
}

fn prepare_all(accounts: &Accounts) -> Result<(), String> {
    for account in accounts.list() {
        accounts.prepare(&account.id)?;
    }
    accounts.prepare_free()?;
    Ok(())
}

async fn changed(accounts: &Arc<Accounts>, data: &DataDir, project: String, change: impl FnOnce(&Paths, &str) -> Result<(), String> + Send + 'static) -> Result<Vec<McpServer>, String> {
    let (accounts, off) = (accounts.clone(), launch::mcp_off_file(&data.path(""), &project));
    blocking(move || {
        let paths = paths_of(&accounts);
        change(&paths, &project)?;
        prepare_all(&accounts)?;
        list(&paths, &project, &read_off(&off)).map(with_built_in)
    })
    .await
}

#[tauri::command]
pub async fn mcp_list(project: String, accounts: State<'_, Arc<Accounts>>, data: State<'_, DataDir>) -> Result<Vec<McpServer>, String> {
    let (accounts, off) = (accounts.inner().clone(), launch::mcp_off_file(&data.path(""), &project));
    blocking(move || list(&paths_of(&accounts), &project, &read_off(&off)).map(with_built_in)).await
}

#[tauri::command]
pub async fn mcp_test(project: String, name: String, accounts: State<'_, Arc<Accounts>>) -> Result<McpTest, String> {
    let accounts = accounts.inner().clone();
    blocking(move || test(&paths_of(&accounts), &project, &name, WAIT)).await
}

#[tauri::command]
pub async fn mcp_set_on(project: String, name: String, on: bool, accounts: State<'_, Arc<Accounts>>, data: State<'_, DataDir>) -> Result<Vec<McpServer>, String> {
    let (accounts, off) = (accounts.inner().clone(), launch::mcp_off_file(&data.path(""), &project));
    blocking(move || set_on(&paths_of(&accounts), &project, &off, &name, on).map(with_built_in)).await
}

#[tauri::command]
pub async fn mcp_preview(entry: Entry, accounts: State<'_, Arc<Accounts>>) -> Result<Vec<Change>, String> {
    let accounts = accounts.inner().clone();
    blocking(move || preview(&paths_of(&accounts), &entry)).await
}

#[tauri::command]
pub async fn mcp_add(project: String, entry: Entry, accounts: State<'_, Arc<Accounts>>, data: State<'_, DataDir>) -> Result<Vec<McpServer>, String> {
    changed(accounts.inner(), &data, project, move |paths, project| add(paths, project, &entry)).await
}

#[tauri::command]
pub async fn mcp_remove(project: String, name: String, cli: Cli, accounts: State<'_, Arc<Accounts>>, data: State<'_, DataDir>) -> Result<Vec<McpServer>, String> {
    changed(accounts.inner(), &data, project, move |paths, project| remove(paths, project, &name, cli)).await
}

#[tauri::command]
pub async fn mcp_copy(project: String, name: String, to: Cli, accounts: State<'_, Arc<Accounts>>, data: State<'_, DataDir>) -> Result<Vec<McpServer>, String> {
    changed(accounts.inner(), &data, project, move |paths, project| copy(paths, project, &name, to)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODEX: &str = "# my codex setup\nmodel = \"gpt-5\"\n\n[mcp_servers.other]\ncommand = \"npx\"\nargs = [\"-y\", \"thing\"]\n\n[mcp_servers.roblox]\ncommand = \"cmd.exe\"\nargs = [\"/c\", \"cd\", \"/d\", '%LOCALAPPDATA%\\Roblox', \"&&\", '.\\mcp.bat']\n\n[mcp_servers.Roblox_Studio]\ncommand = \"cmd.exe\"\nargs = [\"/c\", 'cd /d %LOCALAPPDATA%\\Roblox && .\\mcp.bat']\n";

    fn setup(dir: &Path, launcher: bool) -> Paths {
        let bat = dir.join("Roblox").join("mcp.bat");
        if launcher {
            fs::create_dir_all(bat.parent().unwrap()).unwrap();
            fs::write(&bat, "@echo off").unwrap();
        }
        Paths { launcher: bat, claude_dir: dir.join(".claude"), claude_json: dir.join(".claude.json"), codex_config: dir.join("codex").join("config.toml"), claude_cli: true, codex_cli: true }
    }

    #[test]
    fn needs_launcher_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup(dir.path(), false);
        assert_eq!(install(&paths).unwrap_err(), crate::studio::MCP_OFF);
        assert!(!paths.claude_json.exists() && !paths.codex_config.exists());
    }

    #[test]
    fn claude_adds_keeps_fields_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup(dir.path(), true);
        fs::write(&paths.claude_json, r#"{"zeta":1,"mcpServers":{"a":{"command":"x"}},"alpha":2}"#).unwrap();
        let first = install(&paths).unwrap();
        assert_eq!((first.claude, first.codex), (Presence::Installed, Presence::Installed));
        let text = fs::read_to_string(&paths.claude_json).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["mcpServers"]["roblox"]["type"], "stdio");
        assert_eq!(doc["mcpServers"]["roblox"]["args"][3], "%LOCALAPPDATA%\\Roblox");
        assert_eq!(doc["mcpServers"]["a"]["command"], "x");
        let keys: Vec<_> = doc.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["zeta", "mcpServers", "alpha"]);
        install(&paths).unwrap();
        assert_eq!(fs::read_to_string(&paths.claude_json).unwrap(), text);
    }

    #[test]
    fn claude_recognises_renamed_entry_and_adds_field_to_bare_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup(dir.path(), true);
        let own = r#"{"mcpServers":{"studio":{"command":"cmd.exe","args":["/c","cd /d %LOCALAPPDATA%\\Roblox && .\\MCP.bat"]}}}"#;
        fs::write(&paths.claude_json, own).unwrap();
        install_claude(&paths.claude_json).unwrap();
        assert_eq!(fs::read_to_string(&paths.claude_json).unwrap(), own);
        fs::write(&paths.claude_json, r#"{"theme":"dark"}"#).unwrap();
        install_claude(&paths.claude_json).unwrap();
        let doc: Value = serde_json::from_str(&fs::read_to_string(&paths.claude_json).unwrap()).unwrap();
        assert_eq!(doc["theme"], "dark");
        assert!(doc["mcpServers"]["roblox"].is_object());
    }

    #[test]
    fn broken_json_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup(dir.path(), true);
        fs::write(&paths.claude_json, "{nope").unwrap();
        assert!(install_claude(&paths.claude_json).is_err());
        assert_eq!(fs::read_to_string(&paths.claude_json).unwrap(), "{nope");
    }

    #[test]
    fn codex_merges_duplicates_and_keeps_the_rest_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup(dir.path(), true);
        fs::create_dir_all(paths.codex_config.parent().unwrap()).unwrap();
        fs::write(&paths.codex_config, CODEX).unwrap();
        assert_eq!(status(&paths).unwrap().codex, Presence::Missing);
        install(&paths).unwrap();
        let text = fs::read_to_string(&paths.codex_config).unwrap();
        let head = CODEX.split("[mcp_servers.roblox]").next().unwrap();
        assert!(text.starts_with(head));
        assert!(!text.contains("Roblox_Studio"));
        assert_eq!(text.matches("mcp.bat").count(), 1);
        assert_eq!(status(&paths).unwrap().codex, Presence::Installed);
        install(&paths).unwrap();
        assert_eq!(fs::read_to_string(&paths.codex_config).unwrap(), text);
    }

    #[test]
    fn codex_lone_duplicate_becomes_roblox_and_new_file_is_created() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup(dir.path(), true);
        fs::create_dir_all(paths.codex_config.parent().unwrap()).unwrap();
        fs::write(&paths.codex_config, "# keep me\n[mcp_servers.Roblox_Studio]\ncommand = \"cmd.exe\"\nargs = [\"/c\", 'cd /d %LOCALAPPDATA%\\Roblox && .\\mcp.bat']\n").unwrap();
        install(&paths).unwrap();
        let text = fs::read_to_string(&paths.codex_config).unwrap();
        assert!(text.starts_with("# keep me"));
        assert_eq!(roblox_tables(&text.parse::<DocumentMut>().unwrap()), [KEY]);
        fs::remove_file(&paths.codex_config).unwrap();
        install(&paths).unwrap();
        assert_eq!(status(&paths).unwrap().codex, Presence::Installed);
    }

    #[test]
    fn missing_cli_is_reported_and_creates_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = setup(dir.path(), true);
        paths.claude_cli = false;
        paths.codex_cli = false;
        let result = install(&paths).unwrap();
        assert_eq!((result.claude, result.codex), (Presence::NoCli, Presence::NoCli));
        assert!(!paths.claude_json.exists() && !paths.codex_config.exists());
    }

    fn mcp_setup(dir: &Path) -> (Paths, String) {
        let paths = setup(dir, true);
        let project = dir.join("proj");
        fs::create_dir_all(&project).unwrap();
        let project = project.to_string_lossy().into_owned();
        let key = project.replace('\\', "/").to_lowercase();
        let claude = json!({
            "theme": "dark",
            "mcpServers": {
                "roblox": {"type": "stdio", "command": "cmd.exe", "args": ARGS, "env": {}},
                "painter": {"type": "stdio", "command": "painter", "args": ["--mcp"], "env": {"PAINTER_KEY": "zz-secret"}},
                "meshy": {"type": "http", "url": "https://mcp.meshy.ai/mcp"}
            },
            "projects": {key: {"mcpServers": {"local": {"command": "node", "args": ["my server.mjs"]}}}, "d:/elsewhere": {"mcpServers": {"far": {"command": "x"}}}}
        });
        fs::write(&paths.claude_json, serde_json::to_string_pretty(&claude).unwrap()).unwrap();
        fs::write(Path::new(&project).join(".mcp.json"), r#"{"mcpServers":{"shared":{"command":"uvx","args":["shared-mcp"]}}}"#).unwrap();
        fs::create_dir_all(paths.codex_config.parent().unwrap()).unwrap();
        fs::write(&paths.codex_config, MCP_CODEX).unwrap();
        (paths, project)
    }

    const MCP_CODEX: &str = "# mine\nmodel = \"gpt-5\"\n\n[mcp_servers.other]\ncommand = \"npx\"\nargs = [\"-y\", \"thing\"]\n\n[mcp_servers.painter]\ncommand = \"painter\"\nargs = [\"--mcp\"]\n\n[mcp_servers.Roblox_Studio]\ncommand = \"cmd.exe\"\nargs = [\"/c\", 'cd /d %LOCALAPPDATA%\\Roblox && .\\mcp.bat']\n";

    fn entry(name: &str, command: &str, args: &[&str], clis: &[Cli]) -> Entry {
        Entry {
            name: name.into(),
            kind: "stdio".into(),
            command: command.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            url: String::new(),
            env: [("BL_KEY".to_string(), "zz-secret".to_string())].into_iter().collect(),
            clis: clis.to_vec(),
        }
    }

    #[test]
    fn fluw_is_built_in_locked_and_reserved() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, project) = mcp_setup(dir.path());
        let mut rows = list(&paths, &project, &[]).unwrap();
        rows.push(McpServer { name: "Fluw".into(), ..rows[0].clone() });
        let rows = with_built_in(rows);
        assert_eq!(rows[0].name, "fluw");
        assert_eq!((rows[0].scope.as_str(), rows[0].on, rows[0].locked), ("builtin", true, true));
        assert_eq!(rows.iter().filter(|r| r.name.eq_ignore_ascii_case("fluw")).count(), 1);
        let off = dir.path().join("off.json");
        assert_eq!(set_on(&paths, &project, &off, "fluw", false).unwrap_err(), BUILT_IN);
        assert!(!off.exists());
        let taken = entry("fluw", "x", &[], &[Cli::Claude]);
        assert!(add(&paths, &project, &taken).unwrap_err().contains("reserved"));
        assert!(preview(&paths, &taken).is_err());
    }

    #[test]
    fn list_joins_the_three_files_and_hides_env_values() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, project) = mcp_setup(dir.path());
        let rows = list(&paths, &project, &["painter".to_string()]).unwrap();
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["roblox", "painter", "meshy", "local", "shared", "other"]);
        let row = |n: &str| rows.iter().find(|r| r.name == n).unwrap().clone();
        assert_eq!(row("roblox").clis, [Cli::Claude, Cli::Codex]);
        assert!(row("roblox").roblox && row("roblox").on);
        assert_eq!((row("painter").clis, row("painter").on), (vec![Cli::Claude, Cli::Codex], false));
        assert_eq!(row("painter").env_names, ["PAINTER_KEY"]);
        assert_eq!((row("meshy").kind.as_str(), row("meshy").command.as_str()), ("http", "https://mcp.meshy.ai/mcp"));
        assert_eq!((row("local").scope.as_str(), row("local").command.as_str()), ("project", "node \"my server.mjs\""));
        assert!(row("shared").locked && !row("local").locked);
        assert_eq!((row("other").clis, row("other").scope.as_str()), (vec![Cli::Codex], "user"));
        assert!(!serde_json::to_string(&rows).unwrap().contains("zz-secret"));
    }

    #[test]
    fn turning_off_stores_every_alias_of_the_row() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, project) = mcp_setup(dir.path());
        let off = dir.path().join("data").join("mcp-off.json");
        let rows = set_on(&paths, &project, &off, "roblox", false).unwrap();
        assert!(!rows.iter().find(|r| r.roblox).unwrap().on);
        let stored: Vec<String> = serde_json::from_str(&fs::read_to_string(&off).unwrap()).unwrap();
        assert_eq!(stored, ["roblox", "Roblox_Studio"]);
        set_on(&paths, &project, &off, "roblox", true).unwrap();
        assert_eq!(fs::read_to_string(&off).unwrap(), "[]");
    }

    #[test]
    fn add_remove_and_copy_keep_the_rest_of_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, project) = mcp_setup(dir.path());
        let claude_before: Value = serde_json::from_str(&fs::read_to_string(&paths.claude_json).unwrap()).unwrap();
        let both = entry("blender", "uvx", &["blender-mcp"], &[Cli::Claude, Cli::Codex]);

        let changes = preview(&paths, &both).unwrap();
        assert_eq!(changes.len(), 2);
        assert!(changes.iter().all(|c| !c.before.contains("zz-secret") && !c.after.contains("zz-secret")));
        assert!(changes[0].after.contains("\"blender\"") && !changes[0].before.contains("\"blender\""));
        assert!(changes[1].after.contains("[mcp_servers.blender]") && changes[1].after.contains("BL_KEY"));

        add(&paths, &project, &both).unwrap();
        let doc: Value = serde_json::from_str(&fs::read_to_string(&paths.claude_json).unwrap()).unwrap();
        assert_eq!(doc["mcpServers"]["blender"], json!({"type": "stdio", "command": "uvx", "args": ["blender-mcp"], "env": {"BL_KEY": "zz-secret"}}));
        assert_eq!((&doc["theme"], &doc["projects"]), (&claude_before["theme"], &claude_before["projects"]));
        let codex = fs::read_to_string(&paths.codex_config).unwrap();
        assert!(codex.starts_with(MCP_CODEX));
        assert!(codex.contains("[mcp_servers.blender]") && codex.contains("BL_KEY = \"zz-secret\""));

        assert_eq!(add(&paths, &project, &entry("painter", "x", &[], &[Cli::Claude])).unwrap_err(), "painter already exists in Claude Code");
        assert_eq!(add(&paths, &project, &entry("local", "x", &[], &[Cli::Claude])).unwrap_err(), "local already exists in Claude Code");

        remove(&paths, &project, "blender", Cli::Codex).unwrap();
        assert_eq!(fs::read_to_string(&paths.codex_config).unwrap(), MCP_CODEX);
        remove(&paths, &project, "blender", Cli::Claude).unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&paths.claude_json).unwrap()).unwrap();
        assert_eq!(after, claude_before);

        assert_eq!(remove(&paths, &project, "shared", Cli::Claude).unwrap_err(), "Edit .mcp.json in the project");
        remove(&paths, &project, "local", Cli::Claude).unwrap();
        let doc: Value = serde_json::from_str(&fs::read_to_string(&paths.claude_json).unwrap()).unwrap();
        let key = project.replace('\\', "/").to_lowercase();
        assert_eq!(doc["projects"][&key]["mcpServers"], json!({}));
        assert_eq!(doc["projects"]["d:/elsewhere"], claude_before["projects"]["d:/elsewhere"]);
        assert_eq!(doc["mcpServers"], claude_before["mcpServers"]);

        copy(&paths, &project, "other", Cli::Claude).unwrap();
        let doc: Value = serde_json::from_str(&fs::read_to_string(&paths.claude_json).unwrap()).unwrap();
        assert_eq!(doc["mcpServers"]["other"], json!({"type": "stdio", "command": "npx", "args": ["-y", "thing"], "env": {}}));
        copy(&paths, &project, "meshy", Cli::Codex).unwrap();
        let codex = fs::read_to_string(&paths.codex_config).unwrap();
        assert!(codex.starts_with(MCP_CODEX) && codex.contains("[mcp_servers.meshy]\nurl = \"https://mcp.meshy.ai/mcp\""));
        assert_eq!(doc["theme"], "dark");
    }

    fn fake_mcp() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-mcp.mjs").to_string_lossy().into_owned()
    }

    #[test]
    fn test_reports_responds_no_reply_and_short_errors() {
        let dir = tempfile::tempdir().unwrap();
        let wait = Duration::from_secs(1);
        let fake = fake_mcp();
        let ok = test_entry(&entry("f", "node", &[&fake], &[]), dir.path(), Duration::from_secs(15));
        assert_eq!(ok, McpTest { ok: true, text: "Responds".into() });
        let silent = test_entry(&entry("s", "node", &["-e", "setInterval(() => {}, 1000)"], &[]), dir.path(), wait);
        assert_eq!(silent, McpTest { ok: false, text: "No reply".into() });
        let leaky = test_entry(&entry("l", "node", &["-e", "console.error('bad key ' + process.env.BL_KEY + ' ' + 'x'.repeat(200)); process.exit(1)"], &[]), dir.path(), wait);
        assert!(!leaky.ok && leaky.text.starts_with("bad key ") && !leaky.text.contains("zz-secret"), "{leaky:?}");
        assert!(leaky.text.chars().count() <= 80);
        let missing = test_entry(&entry("m", "no-such-mcp-command-xyz", &[], &[]), dir.path(), wait);
        assert!(!missing.ok && missing.text != "No reply" && missing.text.chars().count() <= 80);
    }

    #[test]
    fn test_by_name_runs_the_project_server() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, project) = mcp_setup(dir.path());
        fs::write(Path::new(&project).join(".mcp.json"), json!({"mcpServers": {"fake": {"command": "node", "args": [fake_mcp()]}}}).to_string()).unwrap();
        assert_eq!(test(&paths, &project, "fake", Duration::from_secs(15)).unwrap(), McpTest { ok: true, text: "Responds".into() });
        assert!(test(&paths, &project, "nope", Duration::from_secs(1)).is_err());
    }

    #[test]
    fn http_401_means_needs_sign_in() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        });
        let mut e = entry("h", "", &[], &[]);
        e.kind = "http".into();
        e.url = format!("http://127.0.0.1:{port}/mcp");
        assert_eq!(test_entry(&e, Path::new("."), Duration::from_secs(5)), McpTest { ok: true, text: "Needs sign-in".into() });
        e.url = "http://127.0.0.1:1/mcp".into();
        assert_eq!(test_entry(&e, Path::new("."), Duration::from_secs(2)), McpTest { ok: false, text: "No reply".into() });
    }

    fn plugin_setup(dir: &Path, enabled: Value) -> (Paths, String) {
        let (paths, project) = mcp_setup(dir);
        let install = |name: &str| dir.join("cache").join(name).to_string_lossy().into_owned();
        let figma = install("figma");
        fs::create_dir_all(&figma).unwrap();
        fs::write(Path::new(&figma).join(".mcp.json"), r#"{"mcpServers":{"figma":{"type":"http","url":"https://mcp.figma.com/mcp","headers":{"X-Key":"zz-secret"}}}}"#).unwrap();
        let tools = install("tools");
        fs::create_dir_all(Path::new(&tools).join(".claude-plugin")).unwrap();
        fs::write(Path::new(&tools).join(".claude-plugin").join("plugin.json"), r#"{"name":"tools","mcpServers":{"runner":{"command":"node","args":["run.mjs"],"env":{"T_KEY":"zz-secret"}}}}"#).unwrap();
        let odd = install("odd");
        fs::create_dir_all(Path::new(&odd).join(".claude-plugin")).unwrap();
        fs::write(Path::new(&odd).join(".claude-plugin").join("plugin.json"), r#"{"mcpServers":"./servers.json"}"#).unwrap();
        fs::create_dir_all(paths.claude_dir.join("plugins")).unwrap();
        fs::write(paths.claude_dir.join("settings.json"), json!({ "enabledPlugins": enabled }).to_string()).unwrap();
        let installed = json!({"version": 2, "plugins": {
            "figma@official": [{"scope": "user", "installPath": figma}],
            "tools@market": [{"scope": "user", "installPath": tools}],
            "odd@market": [{"scope": "user", "installPath": odd}],
            "gone@market": [{"scope": "user", "installPath": install("gone")}]
        }});
        fs::write(paths.claude_dir.join("plugins").join("installed_plugins.json"), installed.to_string()).unwrap();
        (paths, project)
    }

    #[test]
    fn enabled_plugins_list_their_servers_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, project) = plugin_setup(dir.path(), json!({"figma@official": true, "tools@market": true, "odd@market": true, "gone@market": true, "off@market": false}));
        let rows = list(&paths, &project, &[]).unwrap();
        let plugins: Vec<(&str, &str, Option<&str>)> = rows.iter().filter(|r| r.scope == "plugin").map(|r| (r.name.as_str(), r.title.as_str(), r.plugin.as_deref())).collect();
        assert_eq!(plugins, [("plugin:figma:figma", "figma", Some("figma")), ("plugin:tools:runner", "runner", Some("tools"))]);
        let figma = rows.iter().find(|r| r.name == "plugin:figma:figma").unwrap();
        assert_eq!((figma.clis.clone(), figma.locked, figma.kind.as_str()), (vec![Cli::Claude], true, "http"));
        assert_eq!(rows.iter().find(|r| r.name == "painter").unwrap().title, "painter");
        assert!(!serde_json::to_string(&rows).unwrap().contains("zz-secret"));

        let hint = "Managed by the figma plugin in Claude Code";
        assert_eq!(remove(&paths, &project, "plugin:figma:figma", Cli::Claude).unwrap_err(), hint);
        assert_eq!(copy(&paths, &project, "plugin:figma:figma", Cli::Codex).unwrap_err(), hint);
        assert!(!fs::read_to_string(&paths.claude_json).unwrap().contains("figma"));
        assert!(!fs::read_to_string(&paths.codex_config).unwrap().contains("figma"));

        let off = dir.path().join("data").join("mcp-off.json");
        let rows = set_on(&paths, &project, &off, "plugin:figma:figma", false).unwrap();
        assert!(!rows.iter().find(|r| r.name == "plugin:figma:figma").unwrap().on);
        assert_eq!(fs::read_to_string(&off).unwrap(), r#"["plugin:figma:figma"]"#);
        set_on(&paths, &project, &off, "plugin:figma:figma", true).unwrap();
        assert_eq!(fs::read_to_string(&off).unwrap(), "[]");
    }

    #[test]
    fn disabled_or_broken_plugins_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, project) = plugin_setup(dir.path(), json!({"figma@official": false, "tools@market": "yes"}));
        assert!(list(&paths, &project, &[]).unwrap().iter().all(|r| r.scope != "plugin"));
        fs::write(paths.claude_dir.join("settings.json"), r#"{"enabledPlugins":{"figma@official":true}}"#).unwrap();
        fs::write(paths.claude_dir.join("plugins").join("installed_plugins.json"), "{broken").unwrap();
        let rows = list(&paths, &project, &[]).unwrap();
        assert!(rows.iter().all(|r| r.scope != "plugin"));
        assert_eq!(rows.len(), 6);
    }

    #[test]
    fn codex_keys_and_off_args() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, MCP_CODEX).unwrap();
        assert_eq!(codex_keys(&path), ["other", "painter", "Roblox_Studio"]);
        assert!(codex_keys(&dir.path().join("none.toml")).is_empty());
    }
}
