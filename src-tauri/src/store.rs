use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const RECENT_MAX: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Layout {
    pub side: bool,
    pub side_width: u32,
    pub panel: bool,
    pub panel_height: u32,
    pub panel_min: bool,
    pub view: String,
    pub editor_share: f64,
    pub editor: serde_json::Value,
    pub chat: String,
    pub editor_pane: String,
}

impl Default for Layout {
    fn default() -> Self {
        Self { side: true, side_width: 264, panel: false, panel_height: 240, panel_min: false, view: "chats".into(), editor_share: 0.55, editor: serde_json::Value::Null, chat: "open".into(), editor_pane: "open".into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    pub path: String,
    pub name: String,
    pub opened: u64,
    #[serde(default)]
    pub yeet: bool,
}

#[derive(Deserialize)]
struct Location {
    data: PathBuf,
}

fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn folder(identifier: &str) -> &str {
    if identifier == "dev.fluw.next" { "FluwNext" } else { identifier }
}

pub fn locate(env: Option<PathBuf>, exe_dir: &Path, fallback: PathBuf) -> PathBuf {
    if let Some(path) = env.filter(|p| !p.as_os_str().is_empty()) {
        return path;
    }
    fs::read_to_string(exe_dir.join("fluw-location.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Location>(without_bom(&text)).ok())
        .map(|loc| loc.data)
        .unwrap_or(fallback)
}

pub struct DataDir {
    root: PathBuf,
    writing: Mutex<()>,
}

impl DataDir {
    pub fn open(root: PathBuf) -> std::io::Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self { root, writing: Mutex::new(()) })
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn load<T: DeserializeOwned + Default>(&self, name: &str) -> Result<T, String> {
        let path = self.path(name);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
            Err(e) => return Err(format!("Couldn't read {name}: {e}")),
        };
        let parsed = String::from_utf8(bytes).ok().and_then(|text| serde_json::from_str(without_bom(&text)).ok());
        match parsed {
            Some(value) => Ok(value),
            None => {
                let mut bad = path.clone().into_os_string();
                bad.push(".bad");
                fs::rename(&path, PathBuf::from(bad)).map_err(|e| format!("Couldn't set {name} aside: {e}"))?;
                Ok(T::default())
            }
        }
    }

    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        self.load(name).unwrap_or_default()
    }

    fn write<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
        let target = self.path(name);
        let temp = target.with_extension("tmp");
        fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        fs::rename(&temp, &target).map_err(|e| e.to_string())
    }

    pub fn recent(&self) -> Vec<Recent> {
        self.read("recent.json")
    }

    pub fn existing_recent(&self) -> Vec<Recent> {
        self.recent().into_iter().filter(|r| Path::new(&r.path).is_dir()).collect()
    }

    pub fn touch_recent(&self, path: &str, name: &str) -> Result<(), String> {
        let _guard = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let all = self.load::<Vec<Recent>>("recent.json")?;
        let yeet = all.iter().any(|r| r.path == path && r.yeet);
        let mut list: Vec<Recent> = all.into_iter().filter(|r| r.path != path).collect();
        list.insert(0, Recent { path: path.into(), name: name.into(), opened: now(), yeet });
        list.truncate(RECENT_MAX);
        self.write("recent.json", &list)
    }

    pub fn yeet_on(&self, path: &str) -> bool {
        self.recent().iter().any(|r| r.path == path && r.yeet)
    }

    pub fn set_yeet(&self, path: &str, on: bool) -> Result<(), String> {
        let _guard = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let mut list: Vec<Recent> = self.load("recent.json")?;
        match list.iter_mut().find(|r| r.path == path) {
            Some(recent) if recent.yeet != on => recent.yeet = on,
            _ => return Ok(()),
        }
        self.write("recent.json", &list)
    }

    pub fn layout(&self, key: &str) -> Layout {
        self.read::<BTreeMap<String, Layout>>("layouts.json").remove(key).unwrap_or_default()
    }

    pub fn set_layout(&self, key: &str, layout: Layout) -> Result<(), String> {
        let _guard = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let mut all: BTreeMap<String, Layout> = self.load("layouts.json")?;
        all.insert(key.into(), layout);
        self.write("layouts.json", &all)
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn data() -> (tempfile::TempDir, DataDir) {
        let dir = tempfile::tempdir().unwrap();
        let data = DataDir::open(dir.path().join("dados")).unwrap();
        (dir, data)
    }

    #[test]
    fn local_builds_keep_their_folder_and_the_release_gets_its_own() {
        assert_eq!(folder("dev.fluw.next"), "FluwNext");
        assert_eq!(folder("io.github.conception-world.fluw"), "io.github.conception-world.fluw");
    }

    #[test]
    fn env_wins_over_marker_and_fallback() {
        let exe = tempfile::tempdir().unwrap();
        fs::write(exe.path().join("fluw-location.json"), r#"{"data":"D:/marcador"}"#).unwrap();
        let got = locate(Some(PathBuf::from("D:/env")), exe.path(), PathBuf::from("D:/padrao"));
        assert_eq!(got, PathBuf::from("D:/env"));
    }

    #[test]
    fn marker_with_bom_wins_over_fallback() {
        let exe = tempfile::tempdir().unwrap();
        fs::write(exe.path().join("fluw-location.json"), "\u{feff}{\"data\":\"D:/marcador\"}").unwrap();
        let got = locate(None, exe.path(), PathBuf::from("D:/padrao"));
        assert_eq!(got, PathBuf::from("D:/marcador"));
    }

    #[test]
    fn fallback_when_nothing_set() {
        let exe = tempfile::tempdir().unwrap();
        let got = locate(Some(PathBuf::new()), exe.path(), PathBuf::from("D:/padrao"));
        assert_eq!(got, PathBuf::from("D:/padrao"));
    }

    #[test]
    fn open_creates_the_folder() {
        let (dir, _data) = data();
        assert!(dir.path().join("dados").is_dir());
    }

    #[test]
    fn recent_moves_to_front_and_caps() {
        let (_dir, data) = data();
        for i in 0..25 {
            data.touch_recent(&format!("D:/p{i}"), &format!("p{i}")).unwrap();
        }
        data.touch_recent("D:/p10", "p10").unwrap();
        let list = data.recent();
        assert_eq!(list.len(), RECENT_MAX);
        assert_eq!(list[0].path, "D:/p10");
        assert_eq!(list[1].path, "D:/p24");
        assert_eq!(list.iter().filter(|r| r.path == "D:/p10").count(), 1);
    }

    #[test]
    fn existing_recent_skips_missing_folders() {
        let (dir, data) = data();
        let real = dir.path().join("real");
        fs::create_dir(&real).unwrap();
        data.touch_recent("D:/nao/existe", "sumiu").unwrap();
        data.touch_recent(&real.to_string_lossy(), "real").unwrap();
        let list = data.existing_recent();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "real");
    }

    #[test]
    fn layout_defaults_when_missing() {
        let (_dir, data) = data();
        assert_eq!(data.layout("d:/x"), Layout::default());
        assert_eq!(Layout::default().side_width, 264);
    }

    #[test]
    fn layout_round_trip_keeps_other_projects() {
        let (_dir, data) = data();
        let a = Layout { side_width: 320, ..Layout::default() };
        let b = Layout { panel: true, panel_min: true, chat: "min".into(), editor_pane: "closed".into(), view: "git".into(), ..Layout::default() };
        data.set_layout("d:/a", a.clone()).unwrap();
        data.set_layout("d:/b", b.clone()).unwrap();
        assert_eq!(data.layout("d:/a"), a);
        assert_eq!(data.layout("d:/b"), b);
        let text = fs::read_to_string(data.path("layouts.json")).unwrap();
        assert!(text.contains("\"sideWidth\": 320"));
        assert!(text.contains("\"panelMin\": true") && text.contains("\"editorPane\": \"closed\""));
    }

    #[test]
    fn corrupt_layouts_fall_back_to_default() {
        let (_dir, data) = data();
        fs::write(data.path("layouts.json"), "{ quebrado").unwrap();
        assert_eq!(data.layout("d:/a"), Layout::default());
    }

    #[test]
    fn corrupt_layouts_are_set_aside_and_next_write_works() {
        let (_dir, data) = data();
        fs::write(data.path("layouts.json"), "{ quebrado").unwrap();
        data.set_layout("d:/a", Layout { panel: true, ..Layout::default() }).unwrap();
        assert_eq!(fs::read_to_string(data.path("layouts.json.bad")).unwrap(), "{ quebrado");
        assert!(data.layout("d:/a").panel);
    }

    #[test]
    fn recent_with_bom_is_read() {
        let (_dir, data) = data();
        fs::write(data.path("recent.json"), "\u{feff}[{\"path\":\"D:/p\",\"name\":\"p\",\"opened\":1}]").unwrap();
        let list = data.recent();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "p");
    }

    #[test]
    fn yeet_flag_defaults_off_and_survives_touch() {
        let (_dir, data) = data();
        fs::write(data.path("recent.json"), r#"[{"path":"D:/p","name":"p","opened":1}]"#).unwrap();
        assert!(!data.yeet_on("D:/p"));
        data.set_yeet("D:/p", true).unwrap();
        assert!(data.yeet_on("D:/p"));
        data.touch_recent("D:/p", "p").unwrap();
        assert!(data.yeet_on("D:/p"));
        data.set_yeet("D:/p", false).unwrap();
        assert!(!data.yeet_on("D:/p"));
        data.set_yeet("D:/outro", true).unwrap();
        assert!(!data.yeet_on("D:/outro"));
    }

    #[test]
    fn partial_layout_keeps_defaults() {
        let (_dir, data) = data();
        fs::write(data.path("layouts.json"), r#"{"d:/a":{"panel":true}}"#).unwrap();
        let got = data.layout("d:/a");
        assert!(got.panel);
        assert_eq!(got.side_width, 264);
        assert_eq!(got.view, "chats");
    }

    #[test]
    fn legacy_layout_without_pane_fields_gets_open_defaults() {
        let (_dir, data) = data();
        fs::write(data.path("layouts.json"), r#"{"d:/a":{"side":false,"sideWidth":300,"panel":true,"panelHeight":200,"view":"git","editorShare":0.4,"editor":null}}"#).unwrap();
        let got = data.layout("d:/a");
        assert!(!got.side && got.panel && !got.panel_min);
        assert_eq!(got.view, "git");
        assert_eq!(got.chat, "open");
        assert_eq!(got.editor_pane, "open");
    }
}
