use crate::agent::runtime::write_atomic;
use crate::chat_commands::blocking;
use crate::store::DataDir;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SwitchAt {
    pub five_hour: u32,
    pub weekly: u32,
}

impl Default for SwitchAt {
    fn default() -> Self {
        Self { five_hour: 100, weekly: 100 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AllOut {
    Free,
    Wait,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NightSettings {
    pub start: String,
    pub ceiling: u32,
    pub hours: u32,
}

impl Default for NightSettings {
    fn default() -> Self {
        Self { start: "23:00".into(), ceiling: 80, hours: 8 }
    }
}

pub fn minute_of(start: &str) -> Option<u32> {
    let (h, m) = start.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && start.len() == 5).then_some(h * 60 + m)
}

fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    #[serde(deserialize_with = "lenient")]
    pub zoom: u32,
    #[serde(deserialize_with = "lenient")]
    pub code_size: u32,
}

impl Default for Appearance {
    fn default() -> Self {
        Self { zoom: 100, code_size: 13 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EditorPrefs {
    #[serde(deserialize_with = "lenient")]
    pub tab_size: u32,
    #[serde(deserialize_with = "lenient")]
    pub word_wrap: bool,
    #[serde(deserialize_with = "lenient")]
    pub shell: String,
}

impl Default for EditorPrefs {
    fn default() -> Self {
        Self { tab_size: 4, word_wrap: false, shell: String::new() }
    }
}

const ZOOM: RangeInclusive<u32> = 80..=150;
const CODE_SIZE: RangeInclusive<u32> = 11..=20;
const TAB_SIZE: RangeInclusive<u32> = 1..=8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub switch_at: SwitchAt,
    pub when_all_out: AllOut,
    pub free_fluw_tasks: bool,
    pub warn_tokens: u64,
    pub free_favorites: Vec<String>,
    pub mirror_agents: bool,
    pub night: NightSettings,
    #[serde(deserialize_with = "lenient")]
    pub appearance: Appearance,
    #[serde(deserialize_with = "lenient")]
    pub editor: EditorPrefs,
    #[serde(deserialize_with = "shortcut_entries")]
    pub shortcuts: BTreeMap<String, Option<String>>,
}

fn shortcut_entries<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Option<String>>, D::Error> {
    let serde_json::Value::Object(entries) = serde_json::Value::deserialize(d)? else { return Ok(BTreeMap::new()) };
    Ok(entries
        .into_iter()
        .filter_map(|(id, keys)| match keys {
            serde_json::Value::Null => Some((id, None)),
            serde_json::Value::String(keys) => Some((id, Some(keys))),
            _ => None,
        })
        .collect())
}

const RESERVED_KEYS: [&str; 5] = ["Mod+C", "Mod+V", "Mod+X", "Mod+Z", "Mod+A"];
const MODIFIERS: [&str; 3] = ["Mod", "Alt", "Shift"];
const MAX_SHORTCUTS: usize = 200;

fn function_key(key: &str) -> bool {
    key.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n)) && !key[1..].starts_with('0')
}

pub fn allowed_keys(keys: &str) -> bool {
    let mut parts: Vec<&str> = keys.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    let order: Vec<Option<usize>> = parts.iter().map(|p| MODIFIERS.iter().position(|m| m == p)).collect();
    let ordered = order.iter().all(Option::is_some) && order.windows(2).all(|w| w[0] < w[1]);
    let has = |m: &str| parts.contains(&m);
    !key.is_empty()
        && key.chars().count() <= 20
        && !key.chars().any(|c| c.is_whitespace() || c.is_control())
        && ordered
        && (has("Mod") || has("Alt") || function_key(key))
        && !RESERVED_KEYS.iter().any(|r| r.eq_ignore_ascii_case(keys))
}

fn command_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            switch_at: SwitchAt::default(),
            when_all_out: AllOut::Wait,
            free_fluw_tasks: true,
            warn_tokens: 1_500_000,
            free_favorites: Vec::new(),
            mirror_agents: false,
            night: NightSettings::default(),
            appearance: Appearance::default(),
            editor: EditorPrefs::default(),
            shortcuts: BTreeMap::new(),
        }
    }
}

pub fn tidy(mut settings: Settings) -> Settings {
    let (appearance, editor) = (Appearance::default(), EditorPrefs::default());
    if !ZOOM.contains(&settings.appearance.zoom) {
        settings.appearance.zoom = appearance.zoom;
    }
    if !CODE_SIZE.contains(&settings.appearance.code_size) {
        settings.appearance.code_size = appearance.code_size;
    }
    if !TAB_SIZE.contains(&settings.editor.tab_size) {
        settings.editor.tab_size = editor.tab_size;
    }
    if settings.editor.shell.contains(['\n', '\r', '\0']) {
        settings.editor.shell = editor.shell;
    }
    settings.shortcuts.retain(|id, keys| command_id(id) && keys.as_deref().is_none_or(allowed_keys));
    settings.shortcuts = std::mem::take(&mut settings.shortcuts).into_iter().take(MAX_SHORTCUTS).collect();
    settings
}

const FILE: &str = "settings.json";

pub fn load(path: &Path) -> Settings {
    let settings: Settings = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    tidy(settings)
}

pub fn validate(settings: &Settings) -> Result<(), String> {
    for percent in [settings.switch_at.five_hour, settings.switch_at.weekly] {
        if !(50..=100).contains(&percent) {
            return Err("Switch at must be between 50% and 100%".into());
        }
    }
    if !(100_000..=10_000_000).contains(&settings.warn_tokens) {
        return Err("Warn after must be between 100K and 10M tokens".into());
    }
    if minute_of(&settings.night.start).is_none() {
        return Err("Start at must be a time like 23:00".into());
    }
    if !(1..=100).contains(&settings.night.ceiling) {
        return Err("Stop at usage must be between 1% and 100%".into());
    }
    if !(1..=12).contains(&settings.night.hours) {
        return Err("Run for at most must be between 1 and 12 hours".into());
    }
    Ok(())
}

pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    validate(settings)?;
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    write_atomic(path, text.as_bytes()).map_err(|e| format!("Couldn't save the settings: {e}"))
}

#[tauri::command]
pub async fn settings_get(data: State<'_, DataDir>) -> Result<Settings, String> {
    let path = data.path(FILE);
    blocking(move || Ok(load(&path))).await
}

#[tauri::command]
pub async fn settings_set(app: AppHandle, data: State<'_, DataDir>, settings: Settings) -> Result<Settings, String> {
    let path = data.path(FILE);
    let settings = tidy(settings);
    let saved = blocking(move || save(&path, &settings).map(|_| settings)).await?;
    if let Some(free) = app.try_state::<std::sync::Arc<crate::free::Free>>() {
        free.set_favorites(saved.free_favorites.clone());
    }
    let _ = app.emit("settings:changed", &saved);
    Ok(saved)
}

pub fn path(data: &DataDir) -> PathBuf {
    data.path(FILE)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ran {
    Missing,
    TimedOut,
    Done(bool, String),
}

type Run<'a> = &'a dyn Fn(&str, &[&str]) -> Ran;

const PROGRAM_TIMEOUT: Duration = Duration::from_secs(5);

fn run_program(program: &str, args: &[&str]) -> Ran {
    let spawned = crate::process::command(program, Path::new(".")).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = spawned else { return Ran::Missing };
    let deadline = Instant::now() + PROGRAM_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut out);
                }
                return Ran::Done(status.success(), out.trim().to_string());
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Ran::TimedOut;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GitIdentity {
    pub name: String,
    pub email: String,
}

const NO_GIT: &str = "Git isn't installed";
const SLOW_GIT: &str = "Git didn't answer";

pub fn identity(run: Run) -> Result<GitIdentity, String> {
    let read = |key: &str| match run("git", &["config", "--global", key]) {
        Ran::Done(_, out) => Ok(out),
        Ran::Missing => Err(NO_GIT.to_string()),
        Ran::TimedOut => Err(SLOW_GIT.to_string()),
    };
    Ok(GitIdentity { name: read("user.name")?, email: read("user.email")? })
}

pub fn set_identity(run: Run, name: &str, email: &str) -> Result<GitIdentity, String> {
    for (key, value) in [("user.name", name.trim()), ("user.email", email.trim())] {
        if value.contains(['\n', '\r', '\0']) {
            return Err("Use a single line".into());
        }
        let args: &[&str] = if value.is_empty() { &["config", "--global", "--unset", key] } else { &["config", "--global", key, value] };
        match run("git", args) {
            Ran::Missing => return Err(NO_GIT.into()),
            Ran::TimedOut => return Err(SLOW_GIT.into()),
            Ran::Done(false, _) if !value.is_empty() => return Err(format!("Couldn't save {key}")),
            Ran::Done(..) => {}
        }
    }
    identity(run)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GhState {
    Missing,
    SignedIn,
    SignedOut,
    Unknown,
}

pub fn gh_state(run: Run) -> GhState {
    match run("gh", &["auth", "status"]) {
        Ran::Missing => GhState::Missing,
        Ran::TimedOut => GhState::Unknown,
        Ran::Done(true, _) => GhState::SignedIn,
        Ran::Done(false, _) => GhState::SignedOut,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shell {
    pub name: String,
    pub path: String,
}

pub fn find_shells(env: &dyn Fn(&str) -> Option<String>, exists: &dyn Fn(&Path) -> bool) -> Vec<Shell> {
    let files = env("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into());
    let system = env("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut candidates = vec![
        ("PowerShell 7", format!(r"{files}\PowerShell\7\pwsh.exe")),
        ("Windows PowerShell", format!(r"{system}\System32\WindowsPowerShell\v1.0\powershell.exe")),
        ("Command Prompt", format!(r"{system}\System32\cmd.exe")),
        ("Git Bash", format!(r"{files}\Git\bin\bash.exe")),
    ];
    if let Some(local) = env("LOCALAPPDATA") {
        candidates.push(("Git Bash", format!(r"{local}\Programs\Git\bin\bash.exe")));
    }
    let mut found: Vec<Shell> = Vec::new();
    for (name, path) in candidates {
        if !found.iter().any(|s| s.name == name) && exists(Path::new(&path)) {
            found.push(Shell { name: name.into(), path });
        }
    }
    found
}

#[tauri::command]
pub async fn git_installed() -> Result<bool, String> {
    blocking(|| Ok(!matches!(run_program("git", &["--version"]), Ran::Missing))).await
}

#[tauri::command]
pub async fn git_identity_get() -> Result<GitIdentity, String> {
    blocking(|| identity(&run_program)).await
}

#[tauri::command]
pub async fn git_identity_set(name: String, email: String) -> Result<GitIdentity, String> {
    blocking(move || set_identity(&run_program, &name, &email)).await
}

#[tauri::command]
pub async fn gh_status() -> Result<GhState, String> {
    blocking(|| Ok(gh_state(&run_program))).await
}

#[tauri::command]
pub async fn shells_list() -> Result<Vec<Shell>, String> {
    blocking(|| Ok(if cfg!(windows) { find_shells(&|k| std::env::var(k).ok(), &|p| p.is_file()) } else { Vec::new() })).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join(FILE)), Settings::default());
    }

    #[test]
    fn unreadable_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::write(&path, "{ nope").unwrap();
        assert_eq!(load(&path), Settings::default());
    }

    #[test]
    fn missing_field_keeps_its_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::write(&path, r#"{"warnTokens":2000000,"switchAt":{"weekly":80}}"#).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.warn_tokens, 2_000_000);
        assert_eq!(loaded.switch_at, SwitchAt { five_hour: 100, weekly: 80 });
        assert!(loaded.free_fluw_tasks);
        assert_eq!(loaded.when_all_out, AllOut::Wait);
        assert!(loaded.free_favorites.is_empty());
    }

    #[test]
    fn saved_favorites_come_back_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        save(&path, &Settings { free_favorites: vec!["gemini-3.5-flash".into(), "glm-4.7-flash".into()], ..Settings::default() }).unwrap();
        assert_eq!(load(&path).free_favorites, ["gemini-3.5-flash", "glm-4.7-flash"]);
    }

    #[test]
    fn out_of_range_values_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut low = Settings::default();
        low.switch_at.five_hour = 49;
        assert!(save(&path, &low).is_err());
        let mut high = Settings::default();
        high.warn_tokens = 10_000_001;
        assert!(save(&path, &high).is_err());
        high.warn_tokens = 99_999;
        assert!(save(&path, &high).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn night_defaults_and_limits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::write(&path, r#"{"night":{"hours":3}}"#).unwrap();
        assert_eq!(load(&path).night, NightSettings { start: "23:00".into(), ceiling: 80, hours: 3 });
        for night in [
            NightSettings { start: "24:00".into(), ..NightSettings::default() },
            NightSettings { start: "7:00".into(), ..NightSettings::default() },
            NightSettings { ceiling: 0, ..NightSettings::default() },
            NightSettings { ceiling: 101, ..NightSettings::default() },
            NightSettings { hours: 0, ..NightSettings::default() },
            NightSettings { hours: 13, ..NightSettings::default() },
        ] {
            assert!(save(&path, &Settings { night, ..Settings::default() }).is_err());
        }
        assert_eq!(minute_of("23:00"), Some(1380));
        assert_eq!(minute_of("00:05"), Some(5));
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let settings = Settings {
            switch_at: SwitchAt { five_hour: 90, weekly: 70 },
            when_all_out: AllOut::Wait,
            free_fluw_tasks: false,
            warn_tokens: 800_000,
            free_favorites: vec!["glm-5.3-flash".into()],
            mirror_agents: false,
            night: NightSettings { start: "01:30".into(), ceiling: 60, hours: 4 },
            appearance: Appearance { zoom: 125, code_size: 15 },
            editor: EditorPrefs { tab_size: 2, word_wrap: true, shell: r"C:\Program Files\Git\bin\bash.exe".into() },
            shortcuts: BTreeMap::from([("chat.new".into(), None), ("file.save".into(), Some("Mod+Alt+K".into()))]),
        };
        save(&path, &settings).unwrap();
        assert_eq!(load(&path), settings);
    }

    #[test]
    fn appearance_and_editor_fall_back_to_their_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::write(&path, r#"{"warnTokens":2000000,"appearance":{"zoom":300,"codeSize":"big"},"editor":{"tabSize":0,"wordWrap":"yes","shell":"a\nb"}}"#).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.warn_tokens, 2_000_000);
        assert_eq!(loaded.appearance, Appearance::default());
        assert_eq!(loaded.editor, EditorPrefs::default());
        fs::write(&path, r#"{"appearance":7,"editor":{"tabSize":2}}"#).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.appearance, Appearance::default());
        assert_eq!(loaded.editor, EditorPrefs { tab_size: 2, ..EditorPrefs::default() });
        let tidied = tidy(Settings { appearance: Appearance { zoom: 79, code_size: 21 }, editor: EditorPrefs { tab_size: 9, ..EditorPrefs::default() }, ..Settings::default() });
        assert_eq!((tidied.appearance, tidied.editor.tab_size), (Appearance::default(), 4));
        let kept = tidy(Settings { appearance: Appearance { zoom: 150, code_size: 11 }, ..Settings::default() });
        assert_eq!(kept.appearance, Appearance { zoom: 150, code_size: 11 });
    }

    #[test]
    fn shortcuts_keep_rebinds_and_disabled_and_drop_invalid_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::write(
            &path,
            r#"{"warnTokens":2000000,"shortcuts":{"chat.new":null,"file.save":"Mod+Alt+K","terminal.new":"Mod+C","view.toggleChat":"K","palette.files":"Shift+Mod+P","bad id!":"Mod+K","editor.close":7,"luau.restart":"F5","yeet.log":"Mod++"}}"#,
        )
        .unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.warn_tokens, 2_000_000);
        assert_eq!(
            loaded.shortcuts,
            BTreeMap::from([("chat.new".into(), None), ("file.save".into(), Some("Mod+Alt+K".into())), ("luau.restart".into(), Some("F5".into()))])
        );
        fs::write(&path, r#"{"shortcuts":["Mod+K"]}"#).unwrap();
        assert!(load(&path).shortcuts.is_empty());
        for reserved in ["Mod+C", "mod+v", "Mod+X", "Mod+Z", "Mod+A"] {
            assert!(!allowed_keys(reserved), "{reserved}");
        }
        for ok in ["Mod+Shift+`", "Mod+Alt+\\", "Alt+Shift+F", "F12", "Mod+Shift+C"] {
            assert!(allowed_keys(ok), "{ok}");
        }
        for bad in ["", "Mod+", "Shift+K", "F0", "F25", "Alt+Mod+K", "Mod+Mod+K", "Ctrl+K", "Mod+Page Down"] {
            assert!(!allowed_keys(bad), "{bad}");
        }
        let many = (0..300).map(|i| (format!("c.{i:03}"), None)).collect();
        assert_eq!(tidy(Settings { shortcuts: many, ..Settings::default() }).shortcuts.len(), 200);
    }

    fn fake(calls: &std::cell::RefCell<Vec<String>>, reply: impl Fn(&str, &[&str]) -> Ran) -> impl Fn(&str, &[&str]) -> Ran {
        move |program, args| {
            calls.borrow_mut().push(format!("{program} {}", args.join(" ")));
            reply(program, args)
        }
    }

    #[test]
    fn git_identity_reads_and_writes_the_global_config() {
        let calls = std::cell::RefCell::new(Vec::new());
        let run = fake(&calls, |_, args| match args.last() {
            Some(&"user.name") => Ran::Done(true, "Ana".into()),
            Some(&"user.email") => Ran::Done(false, String::new()),
            _ => Ran::Done(true, String::new()),
        });
        assert_eq!(identity(&run).unwrap(), GitIdentity { name: "Ana".into(), email: String::new() });
        calls.borrow_mut().clear();
        set_identity(&run, " Ana B ", "").unwrap();
        assert_eq!(calls.borrow()[..2], ["git config --global user.name Ana B", "git config --global --unset user.email"]);
        assert!(set_identity(&run, "a\nb", "").is_err());
        let missing = |_: &str, _: &[&str]| Ran::Missing;
        assert_eq!(identity(&missing).unwrap_err(), "Git isn't installed");
        let slow = |_: &str, _: &[&str]| Ran::TimedOut;
        assert_eq!(identity(&slow).unwrap_err(), "Git didn't answer");
        assert!(set_identity(&slow, "Ana", "").is_err());
        let refused = |_: &str, args: &[&str]| Ran::Done(args.len() == 3, String::new());
        assert!(set_identity(&refused, "Ana", "a@b.c").is_err());
    }

    #[test]
    fn gh_state_only_says_installed_and_signed_in() {
        assert_eq!(gh_state(&|_: &str, _: &[&str]| Ran::Missing), GhState::Missing);
        assert_eq!(gh_state(&|_: &str, _: &[&str]| Ran::Done(true, "Logged in to github.com Token: gho_secret".into())), GhState::SignedIn);
        assert_eq!(gh_state(&|_: &str, _: &[&str]| Ran::Done(false, String::new())), GhState::SignedOut);
        assert_eq!(gh_state(&|_: &str, _: &[&str]| Ran::TimedOut), GhState::Unknown);
        assert_eq!(serde_json::to_string(&GhState::SignedIn).unwrap(), r#""signedIn""#);
    }

    #[test]
    fn a_program_that_hangs_is_stopped_at_the_timeout() {
        let (program, args): (&str, &[&str]) = if cfg!(windows) { ("ping", &["-n", "30", "127.0.0.1"]) } else { ("sleep", &["30"]) };
        let started = Instant::now();
        assert_eq!(run_program(program, args), Ran::TimedOut);
        assert!(started.elapsed() < PROGRAM_TIMEOUT + Duration::from_secs(3));
        assert_eq!(run_program("fluw-no-such-program-xyz", &[]), Ran::Missing);
    }

    #[test]
    fn shells_are_found_at_their_known_paths() {
        let env = |k: &str| match k {
            "ProgramFiles" => Some(r"X:\PF".to_string()),
            "SystemRoot" => Some(r"X:\Win".to_string()),
            "LOCALAPPDATA" => Some(r"X:\Local".to_string()),
            _ => None,
        };
        let present = [r"X:\Win\System32\cmd.exe", r"X:\Local\Programs\Git\bin\bash.exe", r"X:\Win\System32\WindowsPowerShell\v1.0\powershell.exe"];
        let shells = find_shells(&env, &|p| present.iter().any(|x| Path::new(x) == p));
        let names: Vec<_> = shells.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Windows PowerShell", "Command Prompt", "Git Bash"]);
        assert_eq!(shells[2].path, r"X:\Local\Programs\Git\bin\bash.exe");
        assert!(find_shells(&|_| None, &|_| false).is_empty());
    }
}
