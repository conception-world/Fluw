pub mod cli;
pub mod shared;
pub mod store;
pub mod usage;

use crate::chat_commands::blocking;
use crate::settings::Settings;
use cli::Cli;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use store::Stored;
use tauri::{AppHandle, Emitter, State};

pub const CHANGED: &str = "accounts:changed";
pub const UPDATED: &str = "cli:updated";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Codex,
}

impl Provider {
    pub const ALL: [Provider; 2] = [Provider::Claude, Provider::Codex];

    pub fn as_str(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
        }
    }

    pub fn display(self) -> &'static str {
        match self {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
        }
    }

    fn env_var(self) -> &'static str {
        match self {
            Provider::Claude => "CLAUDE_CONFIG_DIR",
            Provider::Codex => "CODEX_HOME",
        }
    }

    fn credential(self) -> &'static str {
        match self {
            Provider::Claude => ".credentials.json",
            Provider::Codex => "auth.json",
        }
    }

    fn exe_override(self) -> Option<PathBuf> {
        let name = match self {
            Provider::Claude => "FLUW_CLAUDE",
            Provider::Codex => "FLUW_CODEX",
        };
        std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub key: String,
    pub label: String,
    pub percent: f64,
    pub resets_at: Option<i64>,
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub provider: Provider,
    pub label: String,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub primary: bool,
    pub logged_in: bool,
    pub windows: Vec<Window>,
    pub read_at: i64,
    pub limited_until: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CliUpdated {
    pub provider: Provider,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Login {
    pub title: String,
    pub line: String,
}

#[derive(Debug, Clone)]
pub struct Homes {
    pub home: PathBuf,
    pub codex: PathBuf,
    pub claude: Option<PathBuf>,
}

impl Homes {
    pub fn new(home: PathBuf, codex: PathBuf) -> Self {
        Self { home, codex, claude: None }
    }

    pub fn detect() -> Result<Self, String> {
        let home = std::env::var_os("FLUW_HOME")
            .filter(|h| !h.is_empty())
            .map(PathBuf::from)
            .or_else(dirs::home_dir)
            .ok_or("Couldn't find the home folder")?;
        let var = |key: &str| std::env::var_os(key).filter(|h| !h.is_empty()).map(PathBuf::from);
        let codex = var("CODEX_HOME").unwrap_or_else(|| home.join(".codex"));
        Ok(Self { home, codex, claude: var("CLAUDE_CONFIG_DIR") })
    }

    pub fn claude_dir(&self) -> PathBuf {
        self.claude.clone().unwrap_or_else(|| self.home.join(".claude"))
    }

    pub fn claude_json(&self) -> PathBuf {
        self.claude.as_ref().map_or_else(|| self.home.join(".claude.json"), |dir| dir.join(".claude.json"))
    }

    pub fn primary_dir(&self, provider: Provider) -> PathBuf {
        match provider {
            Provider::Claude => self.claude_dir(),
            Provider::Codex => self.codex.clone(),
        }
    }
}

pub(crate) struct Entry {
    pub(crate) stored: Stored,
    pub(crate) email: Option<String>,
    pub(crate) plan: Option<String>,
    pub(crate) windows: Vec<Window>,
    pub(crate) raw: Value,
    pub(crate) read_at: i64,
    pub(crate) limited_until: Option<i64>,
    pub(crate) asked: Option<Instant>,
    pub(crate) busy: bool,
}

impl Entry {
    fn new(stored: Stored) -> Self {
        Self { stored, email: None, plan: None, windows: Vec::new(), raw: Value::Null, read_at: 0, limited_until: None, asked: None, busy: false }
    }
}

pub struct Accounts {
    root: PathBuf,
    homes: Homes,
    inner: Mutex<Vec<Entry>>,
    app: Mutex<Option<AppHandle>>,
    versions: Mutex<HashMap<Provider, String>>,
}

pub(crate) fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub(crate) const FIVE_HOUR: [&str; 2] = ["five_hour", "primary"];
pub(crate) const WEEKLY: [&str; 2] = ["seven_day", "secondary"];

fn limited(entry: &Entry, now: i64) -> bool {
    entry.limited_until.is_some_and(|t| t > now)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Exhaustion {
    pub weekly: bool,
    pub percent: f64,
    pub hit: bool,
    pub resets_at: Option<i64>,
}

fn exhaustion_of(entry: &Entry, settings: &Settings, now: i64) -> Option<Exhaustion> {
    let find = |keys: &[&str], trigger: u32| {
        entry.windows.iter().filter(|w| keys.contains(&w.key.as_str())).find(|w| w.resets_at.is_none_or(|t| t > now) && (w.blocked || w.percent >= f64::from(trigger)))
    };
    let window = find(&FIVE_HOUR, settings.switch_at.five_hour).map(|w| (false, w)).or_else(|| find(&WEEKLY, settings.switch_at.weekly).map(|w| (true, w)));
    if let Some((weekly, w)) = window {
        return Some(Exhaustion { weekly, percent: w.percent, hit: w.blocked || w.percent >= 100.0, resets_at: w.resets_at.or(entry.limited_until) });
    }
    limited(entry, now).then(|| Exhaustion { weekly: false, percent: 100.0, hit: true, resets_at: entry.limited_until })
}

fn usable(entry: &Entry, settings: &Settings, now: i64) -> bool {
    exhaustion_of(entry, settings, now).is_none()
}

impl Accounts {
    pub fn new(root: PathBuf, homes: Homes) -> Self {
        let list = store::load(&root.join(store::FILE));
        Self { root, homes, inner: Mutex::new(list.into_iter().map(Entry::new).collect()), app: Mutex::new(None), versions: Mutex::new(HashMap::new()) }
    }

    pub fn attach(&self, app: AppHandle) {
        *self.app.lock().unwrap_or_else(|e| e.into_inner()) = Some(app);
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn with_entry<R>(&self, id: &str, f: impl FnOnce(&mut Entry) -> R) -> Option<R> {
        self.lock().iter_mut().find(|e| e.stored.id == id).map(f)
    }

    fn dir_of(&self, stored: &Stored) -> PathBuf {
        store::dir_of(stored).unwrap_or_else(|| self.homes.primary_dir(stored.provider))
    }

    fn has_credential(&self, stored: &Stored) -> bool {
        self.dir_of(stored).join(stored.provider.credential()).is_file()
    }

    fn view(&self, entry: &Entry) -> Account {
        Account {
            id: entry.stored.id.clone(),
            provider: entry.stored.provider,
            label: entry.stored.label.clone(),
            email: entry.email.clone(),
            plan: entry.plan.clone(),
            primary: entry.stored.primary(),
            logged_in: self.has_credential(&entry.stored),
            windows: entry.windows.clone(),
            read_at: entry.read_at,
            limited_until: entry.limited_until,
        }
    }

    pub fn list(&self) -> Vec<Account> {
        self.lock().iter().map(|e| self.view(e)).collect()
    }

    pub fn emit(&self) {
        let app = self.app.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(app) = app {
            let _ = app.emit(CHANGED, self.list());
        }
    }

    pub fn logged_in(&self, id: &str) -> bool {
        self.lock().iter().find(|e| e.stored.id == id).is_some_and(|e| self.has_credential(&e.stored))
    }

    pub fn config_dir(&self, id: &str) -> Option<PathBuf> {
        self.lock().iter().find(|e| e.stored.id == id).map(|e| self.dir_of(&e.stored))
    }

    pub fn env_for(&self, id: &str) -> Vec<(String, String)> {
        let inner = self.lock();
        let Some(entry) = inner.iter().find(|e| e.stored.id == id) else { return Vec::new() };
        match store::dir_of(&entry.stored) {
            Some(dir) => vec![(entry.stored.provider.env_var().to_string(), dir.to_string_lossy().into_owned())],
            None => Vec::new(),
        }
    }

    pub(crate) fn claude_json(&self, id: &str) -> Option<PathBuf> {
        let inner = self.lock();
        let entry = inner.iter().find(|e| e.stored.id == id)?;
        if entry.stored.provider != Provider::Claude {
            return None;
        }
        Some(store::dir_of(&entry.stored).map_or_else(|| self.homes.claude_json(), |d| d.join(".claude.json")))
    }

    pub fn prepare(&self, id: &str) -> Result<(), String> {
        let (provider, dir) = {
            let inner = self.lock();
            let entry = inner.iter().find(|e| e.stored.id == id).ok_or("That account no longer exists")?;
            (entry.stored.provider, store::dir_of(&entry.stored))
        };
        let Some(dir) = dir else { return Ok(()) };
        match provider {
            Provider::Claude => shared::prepare_claude(&self.homes.claude_dir(), &self.homes.claude_json(), &dir),
            Provider::Codex => shared::prepare_codex(&self.homes.codex, &dir),
        }
    }

    pub fn prepare_free(&self) -> Result<PathBuf, String> {
        let dir = self.root.join("accounts").join("claude").join("free");
        shared::prepare_claude(&self.homes.claude_dir(), &self.homes.claude_json(), &dir)?;
        Ok(dir)
    }

    pub fn add(&self, provider: Provider, label: &str) -> Result<String, String> {
        let mut inner = self.lock();
        let mut list: Vec<Stored> = inner.iter().map(|e| e.stored.clone()).collect();
        let stored = store::add(&mut list, &self.root, provider, label)?;
        let dir = store::dir_of(&stored).ok_or("Couldn't create the account folder")?;
        let prepared = match provider {
            Provider::Claude => shared::prepare_claude(&self.homes.claude_dir(), &self.homes.claude_json(), &dir),
            Provider::Codex => shared::prepare_codex(&self.homes.codex, &dir),
        };
        let saved = prepared.and_then(|()| store::save(&self.root.join(store::FILE), &list));
        if let Err(e) = saved {
            shared::release_links(&dir);
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        let at = list.iter().position(|a| a.id == stored.id).unwrap_or(list.len() - 1);
        inner.insert(at, Entry::new(stored.clone()));
        drop(inner);
        self.emit();
        Ok(stored.id)
    }

    pub fn rename(&self, id: &str, label: &str) -> Result<Vec<Account>, String> {
        {
            let mut inner = self.lock();
            let mut list: Vec<Stored> = inner.iter().map(|e| e.stored.clone()).collect();
            store::rename(&mut list, id, label)?;
            store::save(&self.root.join(store::FILE), &list)?;
            for (entry, stored) in inner.iter_mut().zip(list) {
                entry.stored = stored;
            }
        }
        self.emit();
        Ok(self.list())
    }

    pub fn remove(&self, id: &str) -> Result<Vec<Account>, String> {
        {
            let mut inner = self.lock();
            let mut list: Vec<Stored> = inner.iter().map(|e| e.stored.clone()).collect();
            let gone = store::remove(&mut list, id)?;
            store::save(&self.root.join(store::FILE), &list)?;
            inner.retain(|e| e.stored.id != id);
            if let Some(dir) = store::dir_of(&gone) {
                shared::release_links(&dir);
                let _ = std::fs::remove_dir_all(dir);
            }
        }
        self.emit();
        Ok(self.list())
    }

    pub fn reorder(&self, provider: Provider, ids: &[String]) -> Result<Vec<Account>, String> {
        {
            let mut inner = self.lock();
            let mut list: Vec<Stored> = inner.iter().map(|e| e.stored.clone()).collect();
            store::reorder(&mut list, provider, ids)?;
            store::save(&self.root.join(store::FILE), &list)?;
            let mut old: Vec<Entry> = std::mem::take(&mut *inner);
            for stored in list {
                if let Some(at) = old.iter().position(|e| e.stored.id == stored.id) {
                    inner.push(old.remove(at));
                }
            }
        }
        self.emit();
        Ok(self.list())
    }

    pub fn mark_limited(&self, id: &str, until: i64) {
        if self.with_entry(id, |e| e.limited_until = Some(until)).is_some() {
            self.emit();
        }
    }

    pub fn next_for(&self, provider: Provider, current: Option<&str>, settings: &Settings) -> Option<Account> {
        self.next_at(provider, current, settings, now_secs())
    }

    fn next_at(&self, provider: Provider, current: Option<&str>, settings: &Settings, now: i64) -> Option<Account> {
        let inner = self.lock();
        inner
            .iter()
            .filter(|e| e.stored.provider == provider && Some(e.stored.id.as_str()) != current)
            .find(|e| self.has_credential(&e.stored) && usable(e, settings, now))
            .map(|e| self.view(e))
    }

    pub fn account(&self, id: &str) -> Option<Account> {
        self.lock().iter().find(|e| e.stored.id == id).map(|e| self.view(e))
    }

    pub fn exhaustion(&self, id: &str, settings: &Settings) -> Option<Exhaustion> {
        let now = now_secs();
        self.lock().iter().find(|e| e.stored.id == id).and_then(|e| exhaustion_of(e, settings, now))
    }

    pub fn first_reset(&self, provider: Provider, settings: &Settings) -> Option<i64> {
        let now = now_secs();
        self.lock()
            .iter()
            .filter(|e| e.stored.provider == provider && self.has_credential(&e.stored))
            .filter_map(|e| exhaustion_of(e, settings, now).and_then(|x| x.resets_at))
            .min()
    }

    pub(crate) fn probe_command(&self, id: &str) -> Result<Command, String> {
        let provider = self.lock().iter().find(|e| e.stored.id == id).map(|e| e.stored.provider).ok_or("That account no longer exists")?;
        let exe = self.exe(provider).ok_or_else(|| format!("{} isn't installed", provider.display()))?;
        let cwd = self.root.join("accounts").join("usage");
        std::fs::create_dir_all(&cwd).map_err(|e| format!("Couldn't create the usage folder: {e}"))?;
        let mut cmd = crate::process::command(exe, &cwd);
        cmd.env("TMP", &cwd).env("TEMP", &cwd).env("TMPDIR", &cwd).envs(self.env_for(id));
        Ok(cmd)
    }

    pub fn homes(&self) -> &Homes {
        &self.homes
    }

    pub fn exe(&self, provider: Provider) -> Option<PathBuf> {
        cli::find_exe(provider, provider.exe_override(), std::env::var_os("PATH").as_deref(), Some(&self.homes.home))
    }

    fn terminal_line(&self, id: &str, verb: impl FnOnce(Provider) -> String) -> Result<(String, String), String> {
        self.prepare(id)?;
        let (provider, label, dir) = {
            let inner = self.lock();
            let entry = inner.iter().find(|e| e.stored.id == id).ok_or("That account no longer exists")?;
            (entry.stored.provider, entry.stored.label.clone(), store::dir_of(&entry.stored))
        };
        let exe = self.exe(provider).ok_or_else(|| format!("{} isn't installed", provider.display()))?;
        let call = cli::invocation(provider.as_str(), Some(&exe), std::env::var_os("PATH").as_deref());
        Ok((label, login_line(provider.env_var(), dir.as_deref(), &call, &verb(provider))?))
    }

    pub fn login(&self, id: &str) -> Result<Login, String> {
        let (label, line) = self.terminal_line(id, |p| if p == Provider::Claude { "auth login" } else { "login" }.into())?;
        Ok(Login { title: format!("Sign in · {label}"), line })
    }

    pub fn mcp_login(&self, id: &str, server: &str, title: &str) -> Result<Login, String> {
        let verb = format!("mcp login {}", shell_arg(server)?);
        let (label, line) = self.terminal_line(id, |_| verb)?;
        Ok(Login { title: format!("Sign in to {title} · {label}"), line })
    }

    pub fn mcp_status_command(&self, id: &str, cwd: &Path) -> Result<(Provider, Command), String> {
        self.prepare(id)?;
        let provider = self.lock().iter().find(|e| e.stored.id == id).map(|e| e.stored.provider).ok_or("That account no longer exists")?;
        let exe = self.exe(provider).ok_or_else(|| format!("{} isn't installed", provider.display()))?;
        let mut cmd = crate::process::command(exe, cwd);
        cmd.envs(self.env_for(id));
        Ok((provider, cmd))
    }

    pub fn clis(&self) -> (Vec<Cli>, Vec<CliUpdated>) {
        let path = std::env::var_os("PATH");
        let latest_file = self.root.join("accounts").join("latest.json");
        let found: Vec<Cli> = std::thread::scope(|s| {
            let handles: Vec<_> = Provider::ALL
                .iter()
                .map(|&provider| {
                    let (path, latest_file) = (&path, &latest_file);
                    s.spawn(move || {
                        let exe = cli::find_exe(provider, provider.exe_override(), path.as_deref(), Some(&self.homes.home));
                        cli::status(provider, exe.as_deref(), path.as_deref(), || cli::latest_for(provider, latest_file, now_secs() as u64))
                    })
                })
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let updates = self.note_versions(&found);
        (found, updates)
    }

    pub fn note_versions(&self, clis: &[Cli]) -> Vec<CliUpdated> {
        let mut seen = self.versions.lock().unwrap_or_else(|e| e.into_inner());
        let mut updates = Vec::new();
        for cli in clis {
            let Some(now) = cli.version.clone() else { continue };
            if let Some(before) = seen.insert(cli.provider, now.clone())
                && before != now
            {
                updates.push(CliUpdated { provider: cli.provider, from: before, to: now });
            }
        }
        updates
    }
}

pub fn shell_arg(text: &str) -> Result<String, String> {
    if text.is_empty() || text.starts_with('-') || text.chars().any(char::is_control) {
        return Err("That server name has characters the terminal can't take safely".into());
    }
    if text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')) {
        return Ok(text.into());
    }
    Ok(if cfg!(windows) { format!("'{}'", cli::ps_quote(text)) } else { format!("'{}'", text.replace('\'', r"'\''")) })
}

const MCP_STATUS_TIMEOUT: Duration = Duration::from_secs(20);

pub fn mcp_signed_in(provider: Provider, mut cmd: Command, server: &str, timeout: Duration) -> Option<bool> {
    if server.is_empty() || server.starts_with('-') {
        return None;
    }
    match provider {
        Provider::Claude => cmd.args(["mcp", "get", server]),
        Provider::Codex => cmd.args(["mcp", "list", "--json"]),
    };
    let out = cli::output(cmd, timeout)?;
    let text = String::from_utf8_lossy(&out.stdout);
    match provider {
        Provider::Claude => claude_mcp_signed_in(&text),
        Provider::Codex => codex_mcp_signed_in(&text, server),
    }
}

pub fn claude_mcp_signed_in(text: &str) -> Option<bool> {
    let status = text.lines().find_map(|l| l.trim().strip_prefix("Status:"))?;
    if status.contains("Needs authentication") {
        Some(false)
    } else if status.contains("Connected") {
        Some(true)
    } else {
        None
    }
}

pub fn codex_mcp_signed_in(text: &str, server: &str) -> Option<bool> {
    let list: Vec<Value> = serde_json::from_str(text).ok()?;
    match list.iter().find(|s| s["name"] == server)?["auth_status"].as_str()? {
        "o_auth" | "bearer_token" => Some(true),
        "not_logged_in" | "unsupported" => Some(false),
        _ => None,
    }
}

pub fn login_line(var: &str, dir: Option<&Path>, call: &str, verb: &str) -> Result<String, String> {
    let Some(dir) = dir else { return Ok(format!("{call} {verb}")) };
    let text = dir.to_string_lossy();
    if text.chars().any(char::is_control) {
        return Err("The account folder path has characters the terminal can't take safely".into());
    }
    Ok(if cfg!(windows) {
        format!("$env:{var}='{}'; {call} {verb}", cli::ps_quote(&text))
    } else {
        format!("{var}='{}' {call} {verb}", text.replace('\'', r"'\''"))
    })
}

#[tauri::command]
pub async fn clis_status(app: AppHandle, accounts: State<'_, Arc<Accounts>>) -> Result<Vec<Cli>, String> {
    let accounts = accounts.inner().clone();
    let (found, updates) = blocking(move || Ok(accounts.clis())).await?;
    for update in updates {
        let _ = app.emit(UPDATED, json!(update));
    }
    Ok(found)
}

#[tauri::command]
pub async fn accounts_list(accounts: State<'_, Arc<Accounts>>) -> Result<Vec<Account>, String> {
    let accounts = accounts.inner().clone();
    blocking(move || Ok(accounts.list())).await
}

#[tauri::command]
pub async fn account_add(accounts: State<'_, Arc<Accounts>>, provider: Provider, label: String) -> Result<String, String> {
    let accounts = accounts.inner().clone();
    blocking(move || accounts.add(provider, &label)).await
}

#[tauri::command]
pub async fn account_login(accounts: State<'_, Arc<Accounts>>, id: String) -> Result<Login, String> {
    let accounts = accounts.inner().clone();
    blocking(move || accounts.login(&id)).await
}

#[tauri::command]
pub async fn account_mcp_login(accounts: State<'_, Arc<Accounts>>, id: String, server: String, title: String) -> Result<Login, String> {
    let accounts = accounts.inner().clone();
    blocking(move || accounts.mcp_login(&id, &server, &title)).await
}

#[tauri::command]
pub async fn account_mcp_signed_in(accounts: State<'_, Arc<Accounts>>, id: String, server: String, project: String) -> Result<Option<bool>, String> {
    let accounts = accounts.inner().clone();
    blocking(move || {
        let (provider, cmd) = accounts.mcp_status_command(&id, Path::new(&project))?;
        Ok(mcp_signed_in(provider, cmd, &server, MCP_STATUS_TIMEOUT))
    })
    .await
}

#[tauri::command]
pub async fn account_rename(accounts: State<'_, Arc<Accounts>>, id: String, label: String) -> Result<Vec<Account>, String> {
    let accounts = accounts.inner().clone();
    blocking(move || accounts.rename(&id, &label)).await
}

#[tauri::command]
pub async fn account_remove(accounts: State<'_, Arc<Accounts>>, id: String) -> Result<Vec<Account>, String> {
    let accounts = accounts.inner().clone();
    blocking(move || accounts.remove(&id)).await
}

#[tauri::command]
pub async fn accounts_reorder(accounts: State<'_, Arc<Accounts>>, provider: Provider, ids: Vec<String>) -> Result<Vec<Account>, String> {
    let accounts = accounts.inner().clone();
    blocking(move || accounts.reorder(provider, &ids)).await
}

#[tauri::command]
pub async fn usage_read(accounts: State<'_, Arc<Accounts>>, force: bool) -> Result<Vec<Account>, String> {
    let accounts = accounts.inner().clone();
    blocking(move || {
        accounts.refresh_all(force);
        Ok(accounts.list())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SwitchAt;
    use std::fs;
    use std::time::Duration;

    struct Rig {
        _root: tempfile::TempDir,
        accounts: Arc<Accounts>,
        home: PathBuf,
        data: PathBuf,
    }

    fn rig() -> Rig {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let data = root.path().join("data");
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::create_dir_all(home.join(".codex")).unwrap();
        fs::create_dir_all(&data).unwrap();
        let homes = Homes::new(home.clone(), home.join(".codex"));
        let accounts = Arc::new(Accounts::new(data.clone(), homes));
        Rig { _root: root, accounts, home, data }
    }

    fn sign_in(rig: &Rig, id: &str) {
        let dir = rig.accounts.config_dir(id).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let file = if id.starts_with("codex") || rig.accounts.list().iter().any(|a| a.id == id && a.provider == Provider::Codex) { "auth.json" } else { ".credentials.json" };
        fs::write(dir.join(file), "SECRET").unwrap();
    }

    fn set(rig: &Rig, id: &str, five: f64, week: f64) {
        rig.accounts
            .with_entry(id, |e| {
                let key = |a: &str, b: &str| if e.stored.provider == Provider::Claude { a.to_string() } else { b.to_string() };
                e.windows = vec![
                    Window { key: key("five_hour", "primary"), label: "5 hours".into(), percent: five, resets_at: None, blocked: five >= 100.0 },
                    Window { key: key("seven_day", "secondary"), label: "Weekly".into(), percent: week, resets_at: None, blocked: week >= 100.0 },
                ];
            })
            .unwrap();
    }

    fn settings(five: u32, weekly: u32) -> Settings {
        Settings { switch_at: SwitchAt { five_hour: five, weekly }, ..Settings::default() }
    }

    #[test]
    fn a_custom_claude_config_dir_moves_the_global_config_with_it() {
        let mut homes = Homes::new(PathBuf::from("C:/u"), PathBuf::from("C:/u/.codex"));
        assert_eq!((homes.claude_dir(), homes.claude_json()), (PathBuf::from("C:/u/.claude"), PathBuf::from("C:/u/.claude.json")));
        homes.claude = Some(PathBuf::from("D:/cc"));
        assert_eq!((homes.claude_dir(), homes.claude_json()), (PathBuf::from("D:/cc"), PathBuf::from("D:/cc/.claude.json")));
    }

    #[test]
    fn starts_with_the_two_primaries_and_reports_login_by_file_only() {
        let rig = rig();
        let list = rig.accounts.list();
        assert_eq!(list.iter().map(|a| (a.id.as_str(), a.primary, a.logged_in)).collect::<Vec<_>>(), [("claude", true, false), ("codex", true, false)]);
        fs::write(rig.home.join(".claude").join(".credentials.json"), "SECRET").unwrap();
        assert!(rig.accounts.logged_in("claude"));
        assert!(!rig.accounts.logged_in("codex"));
        assert!(!format!("{:?}", rig.accounts.list()).contains("SECRET"));
    }

    #[test]
    fn primary_uses_the_home_folder_with_no_env_and_extras_get_their_own() {
        let rig = rig();
        assert_eq!(rig.accounts.config_dir("claude"), Some(rig.home.join(".claude")));
        assert_eq!(rig.accounts.config_dir("codex"), Some(rig.home.join(".codex")));
        assert!(rig.accounts.env_for("claude").is_empty());
        let id = rig.accounts.add(Provider::Claude, "Studio").unwrap();
        let dir = rig.data.join("accounts").join("claude").join(&id);
        assert!(dir.is_dir());
        assert_eq!(rig.accounts.env_for(&id), [("CLAUDE_CONFIG_DIR".to_string(), dir.to_string_lossy().into_owned())]);
        let codex = rig.accounts.add(Provider::Codex, "Work").unwrap();
        assert_eq!(rig.accounts.env_for(&codex)[0].0, "CODEX_HOME");
        assert_eq!(rig.accounts.config_dir(&codex), Some(rig.data.join("accounts").join("codex").join(&codex)));
    }

    #[test]
    fn adding_an_account_shares_the_primary_setup_without_the_credential() {
        let rig = rig();
        fs::create_dir_all(rig.home.join(".claude").join("skills")).unwrap();
        fs::write(rig.home.join(".claude").join("CLAUDE.md"), "rules").unwrap();
        fs::write(rig.home.join(".claude").join(".credentials.json"), "SECRET").unwrap();
        let id = rig.accounts.add(Provider::Claude, "Studio").unwrap();
        let dir = rig.accounts.config_dir(&id).unwrap();
        assert_eq!(fs::read_to_string(dir.join("CLAUDE.md")).unwrap(), "rules");
        assert!(dir.join("skills").is_dir());
        assert!(!dir.join(".credentials.json").exists());
        assert!(!rig.accounts.logged_in(&id));
    }

    #[test]
    fn accounts_survive_a_restart_in_their_order() {
        let rig = rig();
        let a = rig.accounts.add(Provider::Claude, "A").unwrap();
        let b = rig.accounts.add(Provider::Claude, "B").unwrap();
        rig.accounts.reorder(Provider::Claude, &[b.clone(), "claude".into(), a.clone()]).unwrap();
        rig.accounts.rename(&a, "Alpha").unwrap();
        let again = Accounts::new(rig.data.clone(), Homes::new(rig.home.clone(), rig.home.join(".codex")));
        let claude: Vec<(String, String)> = again.list().into_iter().filter(|a| a.provider == Provider::Claude).map(|a| (a.id, a.label)).collect();
        assert_eq!(claude, [(b, "B".to_string()), ("claude".to_string(), "Personal".to_string()), (a, "Alpha".to_string())]);
    }

    #[test]
    fn removing_deletes_the_folder_but_never_the_primary_content() {
        let rig = rig();
        fs::create_dir_all(rig.home.join(".claude").join("plugins")).unwrap();
        fs::write(rig.home.join(".claude").join("plugins").join("keep.txt"), "keep").unwrap();
        let id = rig.accounts.add(Provider::Claude, "Studio").unwrap();
        let dir = rig.accounts.config_dir(&id).unwrap();
        assert!(dir.join("plugins").exists());
        assert!(rig.accounts.remove("claude").is_err());
        rig.accounts.remove(&id).unwrap();
        assert!(!dir.exists());
        assert_eq!(fs::read_to_string(rig.home.join(".claude").join("plugins").join("keep.txt")).unwrap(), "keep");
        assert_eq!(rig.accounts.list().len(), 2);
    }

    #[test]
    fn next_for_follows_the_order_and_skips_logged_out_and_the_current_one() {
        let rig = rig();
        let a = rig.accounts.add(Provider::Claude, "A").unwrap();
        let b = rig.accounts.add(Provider::Claude, "B").unwrap();
        let s = settings(100, 100);
        assert!(rig.accounts.next_for(Provider::Claude, None, &s).is_none());
        sign_in(&rig, "claude");
        sign_in(&rig, &b);
        assert_eq!(rig.accounts.next_for(Provider::Claude, None, &s).unwrap().id, "claude");
        assert_eq!(rig.accounts.next_for(Provider::Claude, Some("claude"), &s).unwrap().id, b);
        assert_eq!(rig.accounts.next_for(Provider::Claude, Some(&b), &s).unwrap().id, "claude");
        assert!(rig.accounts.next_for(Provider::Codex, None, &s).is_none());
        sign_in(&rig, &a);
        assert_eq!(rig.accounts.next_for(Provider::Claude, Some("claude"), &s).unwrap().id, a);
    }

    #[test]
    fn next_for_skips_accounts_at_the_trigger_and_below_100_when_lowered() {
        let rig = rig();
        let b = rig.accounts.add(Provider::Claude, "B").unwrap();
        sign_in(&rig, "claude");
        sign_in(&rig, &b);
        set(&rig, "claude", 99.0, 10.0);
        set(&rig, &b, 5.0, 5.0);
        assert_eq!(rig.accounts.next_for(Provider::Claude, None, &settings(100, 100)).unwrap().id, "claude");
        assert_eq!(rig.accounts.next_for(Provider::Claude, None, &settings(95, 100)).unwrap().id, b);
        set(&rig, "claude", 50.0, 80.0);
        assert_eq!(rig.accounts.next_for(Provider::Claude, None, &settings(100, 80)).unwrap().id, b);
        set(&rig, "claude", 100.0, 10.0);
        set(&rig, &b, 100.0, 100.0);
        assert!(rig.accounts.next_for(Provider::Claude, None, &settings(100, 100)).is_none());
    }

    #[test]
    fn a_window_that_already_reset_does_not_count_and_a_model_limit_never_does() {
        let rig = rig();
        sign_in(&rig, "claude");
        rig.accounts
            .with_entry("claude", |e| {
                e.windows = vec![
                    Window { key: "five_hour".into(), label: "5 hours".into(), percent: 100.0, resets_at: Some(1_000), blocked: true },
                    Window { key: "model:Fable".into(), label: "Fable limit".into(), percent: 100.0, resets_at: None, blocked: true },
                ];
            })
            .unwrap();
        assert_eq!(rig.accounts.next_at(Provider::Claude, None, &settings(100, 100), 2_000).unwrap().id, "claude");
        assert!(rig.accounts.next_at(Provider::Claude, None, &settings(100, 100), 500).is_none());
    }

    #[test]
    fn mark_limited_holds_the_account_back_until_the_time_passes() {
        let rig = rig();
        sign_in(&rig, "claude");
        let s = settings(100, 100);
        rig.accounts.mark_limited("claude", 5_000);
        assert!(rig.accounts.next_at(Provider::Claude, None, &s, 4_999).is_none());
        assert_eq!(rig.accounts.next_at(Provider::Claude, None, &s, 5_000).unwrap().id, "claude");
        assert_eq!(rig.accounts.list()[0].limited_until, Some(5_000));
        rig.accounts.mark_limited("nobody", 1);
    }

    #[test]
    fn reads_are_throttled_to_one_per_thirty_seconds_unless_forced() {
        let rig = rig();
        sign_in(&rig, "claude");
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        assert_eq!(rig.accounts.begin("claude", false, t0), Some(Provider::Claude));
        assert_eq!(rig.accounts.begin("claude", true, at(1)), None);
        rig.accounts.with_entry("claude", |e| e.busy = false);
        assert_eq!(rig.accounts.begin("claude", false, at(29)), None);
        assert_eq!(rig.accounts.begin("claude", true, at(29)), Some(Provider::Claude));
        rig.accounts.with_entry("claude", |e| e.busy = false);
        assert_eq!(rig.accounts.begin("claude", false, at(60)), Some(Provider::Claude));
        assert_eq!(rig.accounts.begin("codex", true, t0), None);
    }

    #[test]
    fn probing_fills_the_windows_from_the_fake_claude_for_that_account_only() {
        let rig = rig();
        let id = rig.accounts.add(Provider::Claude, "Studio").unwrap();
        sign_in(&rig, &id);
        fs::write(rig.accounts.config_dir(&id).unwrap().join(".claude.json"), r#"{"oauthAccount":{"emailAddress":"st@outlook.com"}}"#).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let tmp_path = tmp.path().to_path_buf();
        let handle = rig
            .accounts
            .refresh_with(&id, true, move |accounts, id| {
                let dir = accounts.config_dir(id).unwrap();
                let mut cmd = usage::fake("fake-claude", &tmp_path, &[]);
                cmd.env("CLAUDE_CONFIG_DIR", dir);
                Ok(cmd)
            })
            .unwrap();
        handle.join().unwrap();
        let account = rig.accounts.list().into_iter().find(|a| a.id == id).unwrap();
        assert_eq!(account.plan.as_deref(), Some("max"));
        assert_eq!(account.email.as_deref(), Some("st@outlook.com"));
        assert_eq!(account.windows.iter().map(|w| w.key.as_str()).collect::<Vec<_>>(), ["five_hour", "seven_day", "model:Fable"]);
        assert!(account.read_at > 0);
        let dir = fs::read_to_string(tmp.path().join("fake-config-dir.txt")).unwrap();
        assert_eq!(PathBuf::from(dir), rig.accounts.config_dir(&id).unwrap());
        let primary = rig.accounts.list().into_iter().find(|a| a.id == "claude").unwrap();
        assert!(primary.windows.is_empty() && primary.plan.is_none());
        assert!(!rig.accounts.lock().iter().any(|e| e.busy));
    }

    #[test]
    fn a_failed_probe_keeps_the_last_reading_and_frees_the_account() {
        let rig = rig();
        sign_in(&rig, "claude");
        set(&rig, "claude", 40.0, 10.0);
        let handle = rig.accounts.refresh_with("claude", true, |_, _| Err("The CLI is missing".into())).unwrap();
        handle.join().unwrap();
        let account = &rig.accounts.list()[0];
        assert_eq!(account.windows.len(), 2);
        assert!(rig.accounts.refresh_with("claude", true, |_, _| Err("again".into())).is_some());
    }

    #[test]
    fn logged_out_accounts_are_never_probed() {
        let rig = rig();
        assert!(rig.accounts.refresh_with("claude", true, |_, _| panic!("probed a logged-out account")).is_none());
    }

    #[test]
    fn live_messages_update_only_their_account() {
        let rig = rig();
        sign_in(&rig, "claude");
        sign_in(&rig, "codex");
        let reject = json!({"type": "rate_limit_event", "rate_limit_info": {"status": "rejected", "rateLimitType": "five_hour", "resetsAt": 1_796_410_800}});
        assert!(usage::observe(&rig.accounts, "claude", &reject));
        assert!(!usage::observe(&rig.accounts, "claude", &reject));
        let list = rig.accounts.list();
        assert_eq!((list[0].limited_until, list[0].windows[0].blocked, list[0].windows[0].percent), (Some(1_796_410_800), true, 100.0));
        assert!(list[1].windows.is_empty());
        assert!(!usage::observe(&rig.accounts, "claude", &json!({"type": "rate_limit_event", "rate_limit_info": {"status": "allowed_warning"}})));
        let read = json!({"id": 3, "result": {"rateLimits": {"limitId": "codex", "planType": "plus", "primary": {"usedPercent": 25, "windowDurationMins": 300, "resetsAt": null}}}});
        assert!(usage::observe(&rig.accounts, "codex", &read));
        let update = json!({"method": "account/rateLimits/updated", "params": {"rateLimits": {"limitId": "codex", "primary": {"usedPercent": 31, "windowDurationMins": 300, "resetsAt": null}}}});
        assert!(usage::observe(&rig.accounts, "codex", &update));
        let codex = &rig.accounts.list()[1];
        assert_eq!((codex.plan.as_deref(), codex.windows[0].key.as_str(), codex.windows[0].percent), (Some("plus"), "primary", 31.0));
        assert!(!usage::observe(&rig.accounts, "nobody", &update));
    }

    #[test]
    fn a_version_change_between_reads_is_reported_once() {
        let rig = rig();
        let cli = |v: Option<&str>| Cli { provider: Provider::Claude, installed: v.is_some(), version: v.map(String::from), latest: None, install_call: String::new(), update_call: None };
        assert!(rig.accounts.note_versions(&[cli(Some("2.4.0"))]).is_empty());
        assert!(rig.accounts.note_versions(&[cli(Some("2.4.0"))]).is_empty());
        assert!(rig.accounts.note_versions(&[cli(None)]).is_empty());
        let updates = rig.accounts.note_versions(&[cli(Some("2.4.1"))]);
        assert_eq!(updates, [CliUpdated { provider: Provider::Claude, from: "2.4.0".into(), to: "2.4.1".into() }]);
        assert!(rig.accounts.note_versions(&[cli(Some("2.4.1"))]).is_empty());
    }

    #[test]
    fn exhaustion_says_which_window_and_when_it_resets() {
        let rig = rig();
        let future = now_secs() + 3600;
        rig.accounts
            .with_entry("claude", |e| {
                e.windows = vec![
                    Window { key: "five_hour".into(), label: "5 hours".into(), percent: 92.0, resets_at: Some(future), blocked: false },
                    Window { key: "seven_day".into(), label: "Weekly".into(), percent: 30.0, resets_at: None, blocked: false },
                ];
            })
            .unwrap();
        assert_eq!(rig.accounts.exhaustion("claude", &settings(100, 100)), None);
        let found = rig.accounts.exhaustion("claude", &settings(90, 100)).unwrap();
        assert_eq!((found.weekly, found.hit, found.percent, found.resets_at), (false, false, 92.0, Some(future)));
        let weekly = rig.accounts.exhaustion("claude", &settings(100, 30)).unwrap();
        assert_eq!((weekly.weekly, weekly.hit), (true, false));
        rig.accounts.mark_limited("codex", future + 60);
        let limited = rig.accounts.exhaustion("codex", &settings(100, 100)).unwrap();
        assert_eq!((limited.hit, limited.resets_at), (true, Some(future + 60)));
        assert_eq!(rig.accounts.exhaustion("nobody", &settings(100, 100)), None);
        assert_eq!(rig.accounts.account("codex").unwrap().provider, Provider::Codex);
    }

    #[test]
    fn first_reset_is_the_soonest_among_logged_in_accounts() {
        let rig = rig();
        sign_in(&rig, "claude");
        let second = rig.accounts.add(Provider::Claude, "Studio").unwrap();
        sign_in(&rig, &second);
        let now = now_secs();
        assert_eq!(rig.accounts.first_reset(Provider::Claude, &settings(100, 100)), None);
        rig.accounts.mark_limited("claude", now + 7200);
        rig.accounts.mark_limited(&second, now + 3600);
        assert_eq!(rig.accounts.first_reset(Provider::Claude, &settings(100, 100)), Some(now + 3600));
        assert_eq!(rig.accounts.first_reset(Provider::Codex, &settings(100, 100)), None);
    }

    #[test]
    fn the_login_line_sets_the_account_folder_only_for_that_terminal() {
        let dir = Path::new("D:/Meu App/it's/acc");
        let line = login_line("CLAUDE_CONFIG_DIR", Some(dir), "claude", "auth login").unwrap();
        if cfg!(windows) {
            assert_eq!(line, "$env:CLAUDE_CONFIG_DIR='D:/Meu App/it''s/acc'; claude auth login");
        } else {
            assert_eq!(line, r"CLAUDE_CONFIG_DIR='D:/Meu App/it'\''s/acc' claude auth login");
        }
        assert_eq!(login_line("CODEX_HOME", None, "codex", "login").unwrap(), "codex login");
        if cfg!(windows) {
            let curly = login_line("CODEX_HOME", Some(Path::new("C:/D\u{2019}Angelo/\u{2018}x\u{201A}\u{201B}")), "codex", "login").unwrap();
            assert_eq!(curly, "$env:CODEX_HOME='C:/D\u{2019}\u{2019}Angelo/\u{2018}\u{2018}x\u{201A}\u{201A}\u{201B}\u{201B}'; codex login");
        }
        assert!(login_line("CODEX_HOME", Some(Path::new("C:/a\nb")), "codex", "login").is_err());
        assert!(login_line("CODEX_HOME", Some(Path::new("C:/a\rb")), "codex", "login").is_err());
    }

    #[test]
    fn mcp_login_quotes_the_server_for_the_account_terminal() {
        assert_eq!(shell_arg("meshy").unwrap(), "meshy");
        assert_eq!(shell_arg("plugin:figma:figma").unwrap(), "plugin:figma:figma");
        if cfg!(windows) {
            assert_eq!(shell_arg("it's mine").unwrap(), "'it''s mine'");
            assert_eq!(shell_arg("a\u{2019}b; rm").unwrap(), "'a\u{2019}\u{2019}b; rm'");
        } else {
            assert_eq!(shell_arg("it's mine").unwrap(), r"'it'\''s mine'");
        }
        for bad in ["", "-x", "a\nb", "a\rb", "a\0b"] {
            assert!(shell_arg(bad).is_err(), "{bad:?}");
        }
        let dir = Path::new("D:/acc");
        let verb = format!("mcp login {}", shell_arg("meshy").unwrap());
        let line = login_line("CODEX_HOME", Some(dir), "codex", &verb).unwrap();
        if cfg!(windows) {
            assert_eq!(line, "$env:CODEX_HOME='D:/acc'; codex mcp login meshy");
        } else {
            assert_eq!(line, "CODEX_HOME='D:/acc' codex mcp login meshy");
        }
        assert_eq!(login_line("CLAUDE_CONFIG_DIR", None, "claude", &verb).unwrap(), "claude mcp login meshy");
    }

    #[test]
    fn mcp_login_refuses_bad_names_and_unknown_accounts_without_running_anything() {
        let rig = rig();
        assert!(rig.accounts.mcp_login("claude", "-x", "x").is_err());
        assert_eq!(rig.accounts.mcp_login("nope", "meshy", "meshy").unwrap_err(), "That account no longer exists");
    }

    #[test]
    fn mcp_status_reads_only_the_status_line_of_claude() {
        let sample = |status: &str| format!("plugin:figma:figma:\n  Scope: User config\n  Status: {status}\n  Type: http\n  URL: https://mcp.figma.com/mcp\n  Headers:\n    X-Figma-Region: us-east-1\n");
        assert_eq!(claude_mcp_signed_in(&sample("! Needs authentication")), Some(false));
        assert_eq!(claude_mcp_signed_in(&sample("\u{2713} Connected")), Some(true));
        assert_eq!(claude_mcp_signed_in(&sample("\u{2717} Failed to connect")), None);
        assert_eq!(claude_mcp_signed_in("No MCP server named \"x\". Configured servers: Connected"), None);
        assert_eq!(claude_mcp_signed_in(""), None);
    }

    #[test]
    fn mcp_status_reads_the_auth_status_of_the_codex_server() {
        let list = r#"[
            {"name": "blender", "enabled": true, "transport": {"type": "stdio", "command": "x", "env": {"KEY": "o_auth"}}, "auth_status": "unsupported"},
            {"name": "meshy", "enabled": true, "transport": {"type": "streamable_http", "url": "https://mcp.meshy.ai/mcp"}, "auth_status": "o_auth"},
            {"name": "linear", "enabled": true, "transport": {"type": "streamable_http", "url": "https://x"}, "auth_status": "not_logged_in"},
            {"name": "gh", "enabled": true, "transport": {"type": "streamable_http", "url": "https://x"}, "auth_status": "bearer_token"},
            {"name": "odd", "enabled": true, "transport": {"type": "streamable_http", "url": "https://x"}, "auth_status": "later"}
        ]"#;
        assert_eq!(codex_mcp_signed_in(list, "meshy"), Some(true));
        assert_eq!(codex_mcp_signed_in(list, "gh"), Some(true));
        assert_eq!(codex_mcp_signed_in(list, "linear"), Some(false));
        assert_eq!(codex_mcp_signed_in(list, "blender"), Some(false));
        assert_eq!(codex_mcp_signed_in(list, "odd"), None);
        assert_eq!(codex_mcp_signed_in(list, "missing"), None);
        assert_eq!(codex_mcp_signed_in("Unsupported", "meshy"), None);
    }

    #[test]
    fn mcp_status_asks_the_fake_cli_with_the_account_folder() {
        let rig = rig();
        let id = rig.accounts.add(Provider::Claude, "Studio").unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let claude = |status: &str| {
            let mut cmd = usage::fake("fake-claude", tmp.path(), &[("FAKE_MCP_STATUS", status)]);
            cmd.envs(rig.accounts.env_for(&id));
            cmd
        };
        let wait = Duration::from_secs(20);
        assert_eq!(mcp_signed_in(Provider::Claude, claude("\u{2713} Connected"), "plugin:figma:figma", wait), Some(true));
        let args: Vec<String> = serde_json::from_str(&fs::read_to_string(tmp.path().join("fake-args.json")).unwrap()).unwrap();
        assert_eq!(args, ["mcp", "get", "plugin:figma:figma"]);
        assert_eq!(PathBuf::from(fs::read_to_string(tmp.path().join("fake-config-dir.txt")).unwrap()), rig.accounts.config_dir(&id).unwrap());
        assert_eq!(mcp_signed_in(Provider::Claude, claude("! Needs authentication"), "plugin:figma:figma", wait), Some(false));
        assert_eq!(mcp_signed_in(Provider::Claude, claude("\u{2713} Connected"), "-x", wait), None);
        let hung = usage::fake("fake-claude", tmp.path(), &[("FAKE_MCP_HANG", "1")]);
        let start = Instant::now();
        assert_eq!(mcp_signed_in(Provider::Claude, hung, "plugin:figma:figma", Duration::from_secs(2)), None);
        assert!(start.elapsed() < Duration::from_secs(10));

        let work = rig.accounts.add(Provider::Codex, "Work").unwrap();
        let codex = |auth: &str| {
            let mut cmd = usage::fake("fake-codex", tmp.path(), &[("FAKE_MCP_AUTH", auth)]);
            cmd.envs(rig.accounts.env_for(&work));
            cmd
        };
        assert_eq!(mcp_signed_in(Provider::Codex, codex("o_auth"), "meshy", wait), Some(true));
        assert_eq!(PathBuf::from(fs::read_to_string(tmp.path().join("fake-codex-home.txt")).unwrap()), rig.accounts.config_dir(&work).unwrap());
        assert_eq!(mcp_signed_in(Provider::Codex, codex("not_logged_in"), "meshy", wait), Some(false));
        assert_eq!(mcp_signed_in(Provider::Codex, codex("o_auth"), "nope", wait), None);
        assert_eq!(rig.accounts.mcp_status_command("gone", tmp.path()).unwrap_err(), "That account no longer exists");
    }
}
