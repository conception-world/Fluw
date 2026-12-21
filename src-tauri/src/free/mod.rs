pub mod admin;
pub mod service;

use crate::chat_commands::blocking;
use crate::store::DataDir;
use admin::Link;
use serde::Serialize;
use service::{Located, Paths};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use crate::vault::Vault;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

const VERSION: &str = include_str!("../../../vendor/freellmapi/VERSION");
const NOT_RUNNING: &str = "The router isn't running";
const WAKE_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FreePhase {
    Stopped,
    Starting,
    #[serde(rename_all = "camelCase")]
    Running { requests_today: u64, fallbacks_today: u64 },
    NoNode,
    Missing,
    Crashed { message: String },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeStatus {
    pub phase: FreePhase,
    pub version: String,
    pub catalog: u64,
    pub has_keys: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeKey {
    pub id: String,
    pub platform: String,
    pub label: String,
    pub masked: String,
    pub used: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeModel {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub platform: String,
    pub name: String,
    pub url: String,
    pub free: String,
    pub fields: Vec<String>,
}

struct Shared {
    phase: FreePhase,
    port: Option<u16>,
    pid: Option<u32>,
    token: Option<String>,
    unified: Option<String>,
    catalog: u64,
    nvidia_synced: u64,
    favorites: Vec<String>,
    has_keys: Option<bool>,
    used: Instant,
}

pub struct Free {
    shared: Mutex<Shared>,
    syncing: Mutex<()>,
    waking: Mutex<()>,
    generation: AtomicU64,
    data: PathBuf,
    version: String,
    retry: Duration,
    vault: Box<dyn Vault>,
    locate: fn() -> Located,
    notify: Box<dyn Fn(&FreeStatus) + Send + Sync>,
}

impl Free {
    pub fn new(data: PathBuf, notify: impl Fn(&FreeStatus) + Send + Sync + 'static) -> Arc<Self> {
        let vault = crate::vault::system("free-router", &data);
        Self::with(data, VERSION.trim().to_string(), Duration::from_secs(5), vault, service::locate, notify)
    }

    pub fn with(data: PathBuf, version: String, retry: Duration, vault: Box<dyn Vault>, locate: fn() -> Located, notify: impl Fn(&FreeStatus) + Send + Sync + 'static) -> Arc<Self> {
        let has_keys = std::fs::read_to_string(data.join("has-keys")).ok().map(|s| s.trim() == "1");
        Arc::new(Self {
            shared: Mutex::new(Shared { phase: FreePhase::Stopped, port: None, pid: None, token: None, unified: None, catalog: 0, nvidia_synced: 0, favorites: Vec::new(), has_keys, used: Instant::now() }),
            syncing: Mutex::new(()),
            waking: Mutex::new(()),
            generation: AtomicU64::new(0),
            data,
            version,
            retry,
            vault,
            locate,
            notify: Box::new(notify),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn dir(&self) -> PathBuf {
        self.data.clone()
    }

    pub fn vault(&self) -> &dyn Vault {
        &*self.vault
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn retry_delay(&self) -> Duration {
        self.retry
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }

    fn announce(&self) {
        (self.notify)(&self.status());
    }

    pub fn set_phase(&self, generation: u64, phase: FreePhase) -> bool {
        {
            let mut s = self.lock();
            if !self.is_current(generation) {
                return false;
            }
            s.phase = phase;
        }
        self.announce();
        true
    }

    pub fn set_pid(&self, generation: u64, pid: u32) {
        let mut s = self.lock();
        if self.is_current(generation) {
            s.pid = Some(pid);
        }
    }

    pub fn set_running(&self, generation: u64, port: u16, token: String, unified: String) -> bool {
        {
            let mut s = self.lock();
            if !self.is_current(generation) {
                return false;
            }
            s.port = Some(port);
            s.token = Some(token);
            s.unified = Some(unified);
            s.phase = FreePhase::Running { requests_today: 0, fallbacks_today: 0 };
        }
        self.announce();
        true
    }

    pub fn set_crashed(&self, generation: u64, message: String) -> bool {
        {
            let mut s = self.lock();
            if !self.is_current(generation) {
                return false;
            }
            s.port = None;
            s.pid = None;
            s.token = None;
            s.unified = None;
            s.phase = FreePhase::Crashed { message };
        }
        self.announce();
        true
    }

    pub fn status(&self) -> FreeStatus {
        let s = self.lock();
        FreeStatus { phase: s.phase.clone(), version: self.version.clone(), catalog: s.catalog, has_keys: s.has_keys == Some(true) }
    }

    pub fn known_keys(&self) -> Option<bool> {
        self.lock().has_keys
    }

    fn learn_keys(&self, has: bool) {
        if self.lock().has_keys.replace(has) == Some(has) {
            return;
        }
        let _ = std::fs::create_dir_all(&self.data);
        let _ = std::fs::write(self.data.join("has-keys"), if has { "1" } else { "0" });
        self.announce();
    }

    pub fn touch(&self) {
        self.lock().used = Instant::now();
    }

    pub fn wake(self: &Arc<Self>) {
        let _one = self.waking.lock().unwrap_or_else(|e| e.into_inner());
        self.touch();
        if self.status().phase == FreePhase::Stopped {
            self.start((self.locate)());
        }
        let end = Instant::now() + WAKE_WAIT;
        while self.status().phase == FreePhase::Starting && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn sleep_idle(&self, after: Duration) -> bool {
        let _one = self.waking.lock().unwrap_or_else(|e| e.into_inner());
        let quiet = {
            let s = self.lock();
            matches!(s.phase, FreePhase::Running { .. }) && s.used.elapsed() >= after
        };
        if quiet {
            self.stop();
            self.announce();
        }
        quiet
    }

    pub fn secrets(&self) -> Vec<String> {
        let s = self.lock();
        [s.token.clone(), s.unified.clone()].into_iter().flatten().collect()
    }

    pub fn endpoint(&self) -> Option<(String, String)> {
        let s = self.lock();
        match (&s.phase, s.port, &s.unified) {
            (FreePhase::Running { .. }, Some(port), Some(key)) => Some((format!("http://127.0.0.1:{port}"), key.clone())),
            _ => None,
        }
    }

    pub fn start(self: &Arc<Self>, located: Located) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.kill_current();
        match located {
            Located::NoNode => {
                self.set_phase(generation, FreePhase::NoNode);
            }
            Located::Missing => {
                self.set_phase(generation, FreePhase::Missing);
            }
            Located::Ready(paths) => self.spawn(generation, paths),
        }
    }

    fn spawn(self: &Arc<Self>, generation: u64, paths: Paths) {
        self.set_phase(generation, FreePhase::Starting);
        let free = self.clone();
        std::thread::spawn(move || service::supervise(free, generation, paths));
    }

    fn kill_current(&self) {
        let pid = {
            let mut s = self.lock();
            s.port = None;
            s.token = None;
            s.unified = None;
            s.pid.take()
        };
        if let Some(pid) = pid {
            crate::process::kill_tree(pid);
        }
    }

    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.kill_current();
        self.lock().phase = FreePhase::Stopped;
    }

    fn link<T>(&self, work: impl Fn(&Link) -> Result<T, String>) -> Result<T, String> {
        for attempt in 0..2 {
            let (port, token) = {
                let s = self.lock();
                match (&s.phase, s.port, s.token.clone()) {
                    (FreePhase::Running { .. }, Some(port), Some(token)) => (port, token),
                    _ => return Err(NOT_RUNNING.into()),
                }
            };
            match work(&Link { port, token: &token, hide: &[] }) {
                Err(e) if e == admin::UNAUTHORIZED && attempt == 0 => {
                    let fresh = admin::session(port)?;
                    self.lock().token = Some(fresh);
                }
                other => return other,
            }
        }
        Err(NOT_RUNNING.into())
    }

    pub fn providers(&self) -> Result<Vec<Provider>, String> {
        self.link(admin::providers)
    }

    pub fn keys(&self) -> Result<Vec<FreeKey>, String> {
        let keys = self.link(admin::keys)?;
        self.learn_keys(!keys.is_empty());
        Ok(keys)
    }

    pub fn models(&self) -> Result<Vec<FreeModel>, String> {
        self.link(admin::models)
    }

    pub fn add_key(&self, platform: &str, key: &str, label: &str) -> Result<Vec<FreeKey>, String> {
        if platform.trim().is_empty() || key.trim().is_empty() {
            return Err("Choose a service and paste its key".into());
        }
        self.link(|l| admin::add_key(l, platform.trim(), key.trim(), label.trim()))?;
        self.sync_nvidia();
        self.keys()
    }

    pub fn remove_key(&self, id: &str) -> Result<Vec<FreeKey>, String> {
        self.link(|l| admin::remove_key(l, id))?;
        self.sync_nvidia();
        self.keys()
    }

    fn try_sync_nvidia(&self) -> Result<bool, String> {
        let _one = self.syncing.lock().unwrap_or_else(|e| e.into_inner());
        let generation = self.generation.load(Ordering::SeqCst);
        let (rediscover, favorites) = {
            let s = self.lock();
            (s.nvidia_synced != generation, s.favorites.clone())
        };
        let changed = self.link(|l| admin::sync_nvidia(l, rediscover, &favorites, &self.data))?;
        let mut s = self.lock();
        if rediscover {
            s.nvidia_synced = generation;
        }
        if changed {
            s.catalog += 1;
        }
        Ok(changed)
    }

    pub fn sync_nvidia(&self) -> bool {
        match self.try_sync_nvidia() {
            Ok(changed) => changed,
            Err(e) if e == NOT_RUNNING => false,
            Err(e) => {
                eprintln!("Fluw couldn't set up the NVIDIA models: {e}");
                false
            }
        }
    }

    pub fn sync_nvidia_now(self: &Arc<Self>) {
        let free = self.clone();
        std::thread::spawn(move || {
            let _ = free.keys();
            if free.sync_nvidia() {
                free.announce();
            }
        });
    }

    pub fn set_favorites(self: &Arc<Self>, favorites: Vec<String>) {
        {
            let mut s = self.lock();
            if s.favorites == favorites {
                return;
            }
            s.favorites = favorites;
            s.nvidia_synced = 0;
        }
        self.sync_nvidia_now();
    }

    pub fn refresh_usage(&self) {
        let Ok((requests_today, fallbacks_today)) = self.link(admin::summary) else { return };
        let mut s = self.lock();
        if let FreePhase::Running { .. } = s.phase {
            s.phase = FreePhase::Running { requests_today, fallbacks_today };
        }
    }
}

pub fn start_app(free: &Arc<Free>) {
    if free.known_keys().is_none() {
        free.start((free.locate)());
    }
}

#[tauri::command]
pub async fn free_status(free: State<'_, Arc<Free>>) -> Result<FreeStatus, String> {
    let free = free.inner().clone();
    blocking(move || {
        free.touch();
        free.refresh_usage();
        Ok(free.status())
    })
    .await
}

#[tauri::command]
pub async fn free_wake(free: State<'_, Arc<Free>>) -> Result<FreeStatus, String> {
    let free = free.inner().clone();
    blocking(move || {
        free.wake();
        Ok(free.status())
    })
    .await
}

#[tauri::command]
pub async fn free_restart(free: State<'_, Arc<Free>>) -> Result<FreeStatus, String> {
    let free = free.inner().clone();
    blocking(move || {
        free.start(service::locate());
        Ok(free.status())
    })
    .await
}

#[tauri::command]
pub async fn free_providers(free: State<'_, Arc<Free>>) -> Result<Vec<Provider>, String> {
    let free = free.inner().clone();
    blocking(move || {
        free.wake();
        free.providers()
    })
    .await
}

#[tauri::command]
pub async fn free_models(free: State<'_, Arc<Free>>) -> Result<Vec<FreeModel>, String> {
    let free = free.inner().clone();
    blocking(move || {
        free.wake();
        free.models()
    })
    .await
}

#[tauri::command]
pub async fn free_keys(free: State<'_, Arc<Free>>) -> Result<Vec<FreeKey>, String> {
    let free = free.inner().clone();
    blocking(move || {
        free.wake();
        free.keys()
    })
    .await
}

#[tauri::command]
pub async fn free_key_add(free: State<'_, Arc<Free>>, platform: String, key: String, label: String) -> Result<Vec<FreeKey>, String> {
    let free = free.inner().clone();
    blocking(move || {
        free.wake();
        free.add_key(&platform, &key, &label)
    })
    .await
}

#[tauri::command]
pub async fn free_key_remove(free: State<'_, Arc<Free>>, id: String) -> Result<Vec<FreeKey>, String> {
    let free = free.inner().clone();
    blocking(move || {
        free.wake();
        free.remove_key(&id)
    })
    .await
}

pub fn launch_ctx(free: &Arc<Free>, config_dir: impl FnOnce() -> Result<PathBuf, String>) -> Result<crate::agent::launch::FreeCtx, String> {
    if free.known_keys() != Some(false) {
        free.wake();
    }
    let endpoint = free.endpoint();
    let has_key = match endpoint {
        Some(_) => !free.keys().map_err(|_| crate::agent::launch::FREE_NOT_RUNNING.to_string())?.is_empty(),
        None => false,
    };
    Ok(crate::agent::launch::FreeCtx { endpoint, has_key, config_dir: config_dir()? })
}

pub fn make(data: &DataDir, app: AppHandle) -> Arc<Free> {
    let free = Free::new(data.path("free"), move |status| {
        let _ = app.emit("free:changed", status);
    });
    free.lock().favorites = crate::settings::load(&data.path("settings.json")).free_favorites;
    free
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Instant;

    fn fake() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-freellm").join("fake-freellm.mjs")
    }

    fn real() -> Located {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        service::locate_with(None, None, std::env::var_os("PATH"), root, root)
    }

    fn located() -> Located {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        service::locate_with(None, Some(fake().into()), std::env::var_os("PATH"), dir, dir)
    }

    const FAVORITES: [&str; 4] = ["kimi-k3.1-pro", "glm-5.3-flash", "minimax-m3.1-flash", "nemotron-3-ultra-550b"];

    fn open(dir: &Path) -> Arc<Free> {
        let free = Free::with(dir.to_path_buf(), "0.16.75".into(), Duration::from_millis(100), Box::new(crate::vault::File(dir.join("vault"))), located, |_| {});
        free.lock().favorites = FAVORITES.map(String::from).to_vec();
        free
    }

    fn rig() -> (tempfile::TempDir, Arc<Free>) {
        let dir = tempfile::tempdir().unwrap();
        let free = open(dir.path());
        (dir, free)
    }

    fn until(what: &str, ok: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !ok() {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn wait(free: &Free, what: &str, ready: impl Fn(&FreePhase) -> bool) -> FreePhase {
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            let phase = free.status().phase;
            if ready(&phase) {
                return phase;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("timed out waiting for {what}: {:?}", free.status().phase);
    }

    fn running(p: &FreePhase) -> bool {
        matches!(p, FreePhase::Running { .. })
    }

    #[test]
    fn boots_lists_adds_masks_removes_and_stops() {
        let (_dir, free) = rig();
        assert_eq!(free.endpoint(), None);
        free.start(located());
        wait(&free, "running", running);
        let (url, key) = free.endpoint().expect("endpoint");
        assert!(url.starts_with("http://127.0.0.1:"));
        assert!(key.starts_with("freellmapi-"));

        let port: u16 = url.rsplit(':').next().unwrap().parse().unwrap();
        let env = admin::call(port, None, "GET", "/__env", None).unwrap().body;
        assert_eq!(env["HOST"], "127.0.0.1");
        assert_eq!(env["NODE_ENV"], "production");
        assert_eq!(env["FREEAPI_DESKTOP"], "1");
        assert_eq!(env["IMAGE_NORMALIZE"], "off");
        assert_eq!(env["FREEAPI_VERSION"], "0.16.75");
        assert_eq!(env["CUSTOM_MODEL_SYNC_INTERVAL_MS"], "0");
        assert_eq!(env["CATALOG_SYNC_DISABLED"], "1");
        assert_eq!(env["keyLength"], 64);
        assert!(env["dbPath"].as_str().unwrap().replace('\\', "/").ends_with("/freeapi.db"));
        let map = free.link(|l| admin::call(l.port, Some(l.token), "GET", "/api/settings/anthropic-map", None).map(|r| r.body)).unwrap();
        assert_eq!(map["map"]["opus"], "auto");

        let names: Vec<String> = free.providers().unwrap().into_iter().map(|p| p.platform).collect();
        assert_eq!(names, ["google", "nvidia", "groq"]);
        assert!(free.keys().unwrap().is_empty());
        let models = free.models().unwrap();
        let glm = models.iter().find(|m| m.id == "glm-5.3-flash").unwrap();
        assert_eq!((glm.name.as_str(), glm.available, glm.platforms.clone()), ("GLM 5.3 Flash", false, vec!["Groq".to_string(), "Google AI Studio".to_string(), "NVIDIA NIM".to_string()]));
        assert!(models.iter().find(|m| m.id == "hermes-4-70b").unwrap().available);

        let secret = "gsk_abcdefghijklmnopqrstuvwxyzQm4";
        let added = free.add_key("groq", secret, "main").unwrap();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].masked, "gsk_•••••••Qm4");
        assert_eq!(added[0].platform, "groq");
        assert_eq!(added[0].label, "main");
        assert_eq!(added[0].used, "12 / 500 requests this month");
        assert!(free.models().unwrap().iter().find(|m| m.id == "glm-5.3-flash").unwrap().available);
        assert!(!serde_json::to_string(&added).unwrap().contains(secret));

        let err = free.add_key("groq", "short", "").unwrap_err();
        assert!(!err.contains("short"), "{err}");

        free.refresh_usage();
        assert_eq!(free.status().phase, FreePhase::Running { requests_today: 7, fallbacks_today: 2 });

        assert!(free.remove_key(&added[0].id).unwrap().is_empty());
        assert!(free.remove_key("abc").is_err());

        free.stop();
        assert_eq!(free.endpoint(), None);
        assert_eq!(free.status().phase, FreePhase::Stopped);
        assert!(!admin::alive(port));
    }

    fn chain(free: &Free) -> Vec<String> {
        let rows = free.link(|l| admin::call(l.port, Some(l.token), "GET", "/api/fallback", None).map(|r| r.body)).unwrap();
        rows.as_array().unwrap().iter().map(|r| format!("{}:{}", r["platform"].as_str().unwrap(), r["modelId"].as_str().unwrap())).collect()
    }

    fn strategy(free: &Free) -> String {
        free.link(|l| admin::call(l.port, Some(l.token), "GET", "/api/fallback/routing", None).map(|r| r.body["strategy"].as_str().unwrap_or_default().to_string())).unwrap()
    }

    fn set_strategy(free: &Free, strategy: &str) {
        free.link(|l| admin::call(l.port, Some(l.token), "PUT", "/api/fallback/routing", Some(&serde_json::json!({ "strategy": strategy })))).unwrap();
    }

    const RESERVE: [&str; 5] = ["groq:glm-5.3-flash", "google:glm-5.3-flash", "aihorde:hermes-4-70b", "nvidia:deepseek-ai/deepseek-v4-flash", "groq:llama-3.3-70b"];

    #[test]
    fn an_nvidia_key_brings_every_nvidia_chat_model_first_in_auto_and_leaves_with_the_key() {
        let (dir, free) = rig();
        free.start(located());
        wait(&free, "running", running);
        let before = free.status().catalog;
        assert!(!free.sync_nvidia());
        assert_eq!(strategy(&free), "balanced");
        set_strategy(&free, "smartest");
        let remembered = dir.path().join(admin::STRATEGY_FILE);
        assert!(!remembered.exists());

        let secret = "nvapi-abcdefghijklmnopqrstuvwxyz0123456789";
        let keys = free.add_key("nvidia", secret, "").unwrap();
        assert_eq!(keys.iter().map(|k| k.platform.as_str()).collect::<Vec<_>>(), ["nvidia"]);
        assert!(!serde_json::to_string(&keys).unwrap().contains(secret));
        assert!(free.status().catalog > before);

        let order = chain(&free);
        let custom: Vec<&str> = order.iter().filter_map(|r| r.strip_prefix("custom:")).collect();
        assert_eq!(custom.len(), 14);
        assert!(custom.contains(&"moonshotai/kimi-k3.1-pro") && custom.contains(&"nvidia/nemotron-3-ultra-550b-a55b"));
        assert!(!custom.iter().any(|m| m.contains("embed") || m.contains("guard") || m.contains("starcoder") || m.contains("z-ai/glm") || m.contains("minimax")));
        assert_eq!(&order[..4], ["custom:moonshotai/kimi-k3.1-pro", "nvidia:z-ai/glm-5.3-flash", "nvidia:minimaxai/minimax-m3.1-flash", "custom:nvidia/nemotron-3-ultra-550b-a55b"]);
        assert!(order[4..16].iter().all(|r| r.starts_with("custom:")));
        assert_eq!(&order[16..], RESERVE);
        assert_eq!(strategy(&free), "priority");
        assert_eq!(std::fs::read_to_string(&remembered).unwrap(), "smartest");

        let models = free.models().unwrap();
        let find = |id: &str| models.iter().find(|m| m.id == id).cloned();
        for id in FAVORITES {
            let model = find(id).unwrap_or_else(|| panic!("{id} missing"));
            assert!(model.available, "{id}");
            assert!(model.platforms.contains(&"NVIDIA NIM".to_string()), "{id}");
        }
        assert_eq!(find("kimi-k3.1-pro").unwrap().name, "Kimi K3.1 Pro");
        assert_eq!(find("nemotron-3-ultra-550b").unwrap().name, "Nemotron 3 Ultra 550B");
        assert_eq!(models.iter().filter(|m| m.name == "GLM 5.3 Flash").count(), 1);

        let settled = free.status().catalog;
        assert!(!free.sync_nvidia());
        free.add_key("groq", "gsk_abcdefghijklmnopqrstuvwxyzQm4", "").unwrap();
        assert_eq!(chain(&free), order);
        assert_eq!(free.status().catalog, settled);

        free.lock().nvidia_synced = 0;
        assert!(!free.sync_nvidia());
        assert_eq!(chain(&free), order);

        free.set_favorites(vec!["nemotron-3-ultra-550b".into(), "glm-5.3-flash".into()]);
        let end = Instant::now() + Duration::from_secs(10);
        while chain(&free)[0] != "custom:nvidia/nemotron-3-ultra-550b-a55b" && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        let reordered = chain(&free);
        assert_eq!(&reordered[..2], ["custom:nvidia/nemotron-3-ultra-550b-a55b", "nvidia:z-ai/glm-5.3-flash"]);
        assert!(reordered[2..16].iter().all(|r| !RESERVE.contains(&r.as_str())));
        assert_eq!(&reordered[16..], RESERVE);

        std::fs::write(dir.path().join("nvidia-down"), "").unwrap();
        free.lock().nvidia_synced = 0;
        let err = free.try_sync_nvidia().unwrap_err();
        assert!(!err.contains(secret), "{err}");
        assert!(err.contains("•••"), "{err}");
        assert!(free.models().unwrap().iter().any(|m| m.id == "kimi-k3.1-pro"));
        std::fs::remove_file(dir.path().join("nvidia-down")).unwrap();

        let second = "nvapi-zyxwvutsrqponmlkjihgfedcba9876543210";
        free.add_key("nvidia", second, "").unwrap();
        let first = free.keys().unwrap().into_iter().find(|k| k.platform == "nvidia").unwrap();
        free.remove_key(&first.id).unwrap();
        free.lock().nvidia_synced = 0;
        assert_eq!(free.try_sync_nvidia(), Ok(false));
        assert_eq!(chain(&free).iter().filter(|r| r.starts_with("custom:")).count(), 14);

        let nvidia = free.keys().unwrap().into_iter().find(|k| k.platform == "nvidia").unwrap();
        let left = free.remove_key(&nvidia.id).unwrap();
        assert_eq!(left.iter().map(|k| k.platform.as_str()).collect::<Vec<_>>(), ["groq"]);
        assert!(!chain(&free).iter().any(|r| r.starts_with("custom:")));
        assert!(free.models().unwrap().iter().all(|m| m.id != "kimi-k3.1-pro"));
        assert_eq!(strategy(&free), "smartest");
        assert!(!remembered.exists());

        let again = free.add_key("nvidia", second, "").unwrap();
        assert_eq!(strategy(&free), "priority");
        std::fs::remove_file(&remembered).unwrap();
        free.remove_key(&again.iter().find(|k| k.platform == "nvidia").unwrap().id).unwrap();
        assert_eq!(strategy(&free), "balanced");
        free.stop();
    }

    #[test]
    fn launch_ctx_wakes_the_router_unless_it_is_known_to_have_no_key() {
        let (dir, free) = rig();
        let cfg = || Ok(dir.path().join("cfg"));
        let bare = launch_ctx(&free, cfg).unwrap();
        assert!(bare.endpoint.is_some() && !bare.has_key);
        free.stop();
        let asleep = launch_ctx(&free, cfg).unwrap();
        assert_eq!((asleep.endpoint, asleep.has_key, free.status().phase), (None, false, FreePhase::Stopped));
        free.wake();
        free.add_key("groq", "gsk_abcdefghijklmnopqrstuvwxyzQm4", "main").unwrap();
        free.stop();
        assert!(launch_ctx(&free, cfg).unwrap().endpoint.is_some());
        assert_eq!(launch_ctx(&free, || Err("boom".into())).err().as_deref(), Some("boom"));
        free.stop();
    }

    #[test]
    fn a_stopped_router_wakes_on_demand_and_goes_back_to_sleep_when_quiet() {
        let (_dir, free) = rig();
        assert_eq!(free.status().phase, FreePhase::Stopped);
        free.wake();
        assert!(running(&free.status().phase));
        assert!(!free.sleep_idle(Duration::from_secs(600)));
        assert!(free.sleep_idle(Duration::ZERO));
        assert_eq!((free.status().phase, free.endpoint()), (FreePhase::Stopped, None));
        free.wake();
        assert!(running(&free.status().phase));
        free.stop();
    }

    #[test]
    fn the_router_learns_whether_it_has_keys_and_remembers_it() {
        let (dir, free) = rig();
        assert_eq!((free.known_keys(), free.status().has_keys), (None, false));
        free.wake();
        until("keys known", || free.known_keys() == Some(false));
        free.add_key("groq", "gsk_abcdefghijklmnopqrstuvwxyzQm4", "main").unwrap();
        assert!(free.status().has_keys);
        free.stop();
        assert_eq!(open(dir.path()).known_keys(), Some(true));
    }

    #[test]
    fn the_app_starts_the_router_only_while_it_does_not_know_about_keys() {
        let (dir, free) = rig();
        start_app(&free);
        wait(&free, "running", running);
        until("keys known", || free.known_keys() == Some(false));
        free.stop();
        let again = open(dir.path());
        start_app(&again);
        assert_eq!(again.status().phase, FreePhase::Stopped);
    }

    #[test]
    fn a_dead_process_becomes_crashed_and_comes_back() {
        let (_dir, free) = rig();
        free.start(located());
        wait(&free, "running", running);
        let (url, _) = free.endpoint().unwrap();
        let port: u16 = url.rsplit(':').next().unwrap().parse().unwrap();
        let _ = admin::call(port, None, "GET", "/__crash", None);
        let crashed = wait(&free, "crashed", |p| matches!(p, FreePhase::Crashed { .. }));
        assert!(!format!("{crashed:?}").contains("freellmapi-"));
        assert_eq!(crashed, FreePhase::Crashed { message: "The free models router stopped (exit code 1)".into() });
        assert_eq!(free.endpoint(), None);
        wait(&free, "running again", running);
        free.stop();
    }

    #[test]
    fn gives_up_after_three_failed_starts() {
        let (dir, free) = rig();
        std::fs::write(dir.path().join("fail"), "").unwrap();
        free.start(located());
        let end = Instant::now() + Duration::from_secs(30);
        let mut since = None;
        while Instant::now() < end {
            match (free.status().phase, since) {
                (FreePhase::Crashed { .. }, None) => since = Some(Instant::now()),
                (FreePhase::Crashed { .. }, Some(at)) if at.elapsed() > Duration::from_millis(1500) => break,
                (FreePhase::Crashed { .. }, _) => {}
                _ => since = None,
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(free.status().phase, FreePhase::Crashed { message: "The free models router stopped while starting (exit code 1)".into() });
        free.stop();
    }

    #[test]
    fn missing_pieces_have_their_own_phase() {
        let (_dir, free) = rig();
        free.start(Located::NoNode);
        assert_eq!(free.status().phase, FreePhase::NoNode);
        free.start(Located::Missing);
        assert_eq!(free.status().phase, FreePhase::Missing);
        assert!(free.keys().is_err());
    }

    #[test]
    #[ignore]
    fn the_real_router_boots_and_answers() {
        let dir = tempfile::tempdir().unwrap();
        let free = Free::with(dir.path().to_path_buf(), VERSION.trim().into(), Duration::from_millis(100), Box::new(crate::vault::File(dir.path().join("vault"))), real, |_| {});
        free.wake();
        wait(&free, "running", running);
        let (url, key) = free.endpoint().unwrap();
        assert!(key.starts_with("freellmapi-"));
        assert!(url.starts_with("http://127.0.0.1:"));
        assert!(free.providers().unwrap().len() > 5);
        assert!(free.keys().unwrap().is_empty());
        let added = free.add_key("groq", "gsk_abcdefghijklmnopqrstuvwxyzQm4", "smoke").unwrap();
        assert_eq!(added[0].masked, "gsk_•••••••Qm4");
        assert!(free.remove_key(&added[0].id).unwrap().is_empty());
        free.refresh_usage();
        free.stop();
        assert!(!admin::alive(url.rsplit(':').next().unwrap().parse().unwrap()));
    }
}
