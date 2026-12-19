use notify_debouncer_full::notify::RecursiveMode;
use notify_debouncer_full::{DebounceEventResult, new_debouncer};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

use crate::workspace::{TEMP_SUFFIX, rel_of};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::Manager;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FsChanged {
    pub paths: Vec<String>,
}

pub struct WatchGuard {
    _inner: Box<dyn Send>,
}

struct Slot {
    id: u64,
    guard: Option<WatchGuard>,
}

#[derive(Default)]
pub struct Watchers {
    slots: Mutex<HashMap<String, Slot>>,
    next: AtomicU64,
}

impl Watchers {
    pub fn start(&self, app: &AppHandle, label: &str, root: &Path) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.slots.lock().unwrap_or_else(|e| e.into_inner()).insert(label.to_string(), Slot { id, guard: None });
        let app = app.clone();
        let label = label.to_string();
        let root = root.to_path_buf();
        std::thread::spawn(move || {
            let target = label.clone();
            let emitter = app.clone();
            let git_emitter = app.clone();
            let git_target = label.clone();
            let mirror_app = app.clone();
            let mirror_label = label.clone();
            let mirror_root = root.clone();
            let built = watch(
                &root,
                move |change| {
                    if change.paths.iter().any(|p| p == "CLAUDE.md") {
                        crate::rules::on_claude_changed(&mirror_app, &mirror_label, &mirror_root);
                    }
                    for tool in crate::space::changed_tools(&change.paths) {
                        let _ = emitter.emit_to(target.as_str(), "space:changed", crate::space::Changed { tool });
                    }
                    let _ = emitter.emit_to(target.as_str(), "fs:changed", change);
                },
                move || {
                    let _ = git_emitter.emit_to(git_target.as_str(), "git:changed", ());
                },
            );
            let guard = match built {
                Ok(guard) => guard,
                Err(e) => {
                    eprintln!("Fluw couldn't watch {}: {e}", root.display());
                    return;
                }
            };
            let watchers = app.state::<Watchers>();
            let mut slots = watchers.slots.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(slot) = slots.get_mut(&label).filter(|slot| slot.id == id) {
                slot.guard = Some(guard);
            }
        });
    }

    pub fn stop(&self, label: &str) {
        self.slots.lock().unwrap_or_else(|e| e.into_inner()).remove(label);
    }
}

pub fn ignore_rules(root: &Path) -> Gitignore {
    let mut builder = GitignoreBuilder::new(root);
    builder.add(root.join(".gitignore"));
    builder.build().unwrap_or_else(|_| Gitignore::empty())
}

const ALWAYS: [&str; 3] = [".yeet/active-place.json", ".fluw/place.json", ".fluw/auto.md"];

pub fn relevant_paths(root: &Path, rules: &Gitignore, paths: impl IntoIterator<Item = PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .filter(|p| !p.to_string_lossy().ends_with(TEMP_SUFFIX))
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(crate::files::PROBE_PREFIX)))
        .filter_map(|p| rel_of(root, &p).map(|rel| (rel, p)))
        .filter(|(rel, _)| rel.split('/').next() != Some(".git"))
        .filter(|(rel, p)| ALWAYS.contains(&rel.as_str()) || rel.starts_with("Workspace/") || !rules.matched_path_or_any_parents(rel, p.is_dir()).is_ignore())
        .map(|(rel, _)| rel)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub fn classify(root: &Path, rules: &Gitignore, result: DebounceEventResult) -> Option<FsChanged> {
    let events = match result {
        Ok(events) => events,
        Err(errors) => {
            for e in &errors {
                eprintln!("file watcher: {e}");
            }
            return Some(FsChanged { paths: Vec::new() });
        }
    };
    if events.iter().any(|e| e.need_rescan()) {
        return Some(FsChanged { paths: Vec::new() });
    }
    let paths = relevant_paths(root, rules, events.into_iter().flat_map(|e| e.event.paths));
    (!paths.is_empty()).then_some(FsChanged { paths })
}

pub fn git_state_changed(root: &Path, result: &DebounceEventResult) -> bool {
    let Ok(events) = result else { return false };
    events.iter().flat_map(|e| e.event.paths.iter()).filter_map(|p| rel_of(root, p)).any(|rel| {
        rel.strip_prefix(".git/").is_some_and(|inner| {
            matches!(inner, "HEAD" | "index" | "MERGE_HEAD") || inner.starts_with("refs/") || inner.starts_with("rebase-merge") || inner.starts_with("rebase-apply")
        })
    })
}

fn rules_stale(root: &Path, result: &DebounceEventResult) -> bool {
    result.as_ref().map_or(true, |events| events.iter().any(|e| e.need_rescan() || e.event.paths.iter().any(|p| rel_of(root, p).as_deref() == Some(".gitignore"))))
}

pub fn watch(root: &Path, on_change: impl Fn(FsChanged) + Send + 'static, on_git: impl Fn() + Send + 'static) -> Result<WatchGuard, String> {
    let base = root.to_path_buf();
    let mut rules = ignore_rules(root);
    let mut debouncer = new_debouncer(Duration::from_millis(150), None, move |result: DebounceEventResult| {
        if git_state_changed(&base, &result) {
            on_git();
        }
        if rules_stale(&base, &result) {
            rules = ignore_rules(&base);
        }
        if let Some(change) = classify(&base, &rules, result) {
            on_change(change);
        }
    })
    .map_err(|e| e.to_string())?;
    debouncer.watch(root, RecursiveMode::Recursive).map_err(|e| e.to_string())?;
    Ok(WatchGuard { _inner: Box::new(debouncer) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify_debouncer_full::DebouncedEvent;
    use notify_debouncer_full::notify::event::{Event, EventKind, Flag};
    use std::sync::mpsc;

    #[test]
    fn relevant_paths_drops_git_and_dedupes() {
        let root = PathBuf::from("/proj");
        let got = relevant_paths(
            &root,
            &Gitignore::empty(),
            [
                root.join("src/a.luau"),
                root.join(".git/objects/ab/cd"),
                root.join(".git/HEAD"),
                root.join("src/a.luau"),
                root.join(".gitignore"),
                root.join("src/.a.luau.fluw-tmp"),
                PathBuf::from("/outro/x"),
            ],
        );
        assert_eq!(got, [".gitignore", "src/a.luau"]);
    }

    #[test]
    fn gitignored_paths_are_dropped_and_empty_batch_is_not_emitted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::write(root.join(".gitignore"), "node_modules/\ntarget\n").unwrap();
        let rules = ignore_rules(&root);
        let got = relevant_paths(&root, &rules, [root.join("node_modules/x/y.js"), root.join("target/a"), root.join("src/a.luau")]);
        assert_eq!(got, ["src/a.luau"]);
        assert_eq!(classify(&root, &rules, Ok(vec![event(root.join("node_modules/x/y.js"))])), None);
    }

    #[test]
    fn active_place_passes_even_when_yeet_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::write(root.join(".gitignore"), ".yeet/\n").unwrap();
        let rules = ignore_rules(&root);
        let got = relevant_paths(&root, &rules, [root.join(".yeet/active-place.json"), root.join(".yeet/other.json")]);
        assert_eq!(got, [".yeet/active-place.json"]);
    }

    #[test]
    fn auto_rules_pass_even_when_fluw_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::write(root.join(".gitignore"), ".fluw/\n").unwrap();
        let rules = ignore_rules(&root);
        let got = relevant_paths(&root, &rules, [root.join(".fluw/auto.md"), root.join(".fluw/other.md")]);
        assert_eq!(got, [".fluw/auto.md"]);
    }

    #[test]
    fn workspace_passes_even_when_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::write(root.join(".gitignore"), "Workspace/\n").unwrap();
        let rules = ignore_rules(&root);
        let got = relevant_paths(&root, &rules, [root.join("Workspace/Notes/a.md")]);
        assert_eq!(got, ["Workspace/Notes/a.md"]);
    }

    fn event(path: PathBuf) -> DebouncedEvent {
        DebouncedEvent::new(Event::new(EventKind::Any).add_path(path), std::time::Instant::now())
    }

    #[test]
    fn rules_reload_on_a_gitignore_change_a_rescan_or_an_error() {
        let root = PathBuf::from("/proj");
        assert!(rules_stale(&root, &Ok(vec![event(root.join(".gitignore"))])));
        let mut rescan = event(root.join("a.luau"));
        rescan.event = rescan.event.clone().set_flag(Flag::Rescan);
        assert!(rules_stale(&root, &Ok(vec![rescan])));
        assert!(rules_stale(&root, &Err(vec![notify_debouncer_full::notify::Error::generic("estouro")])));
        assert!(!rules_stale(&root, &Ok(vec![event(root.join("src/a.luau"))])));
    }

    #[test]
    fn classify_maps_events_rescans_and_errors() {
        let root = PathBuf::from("/proj");
        assert_eq!(classify(&root, &Gitignore::empty(), Ok(vec![event(root.join("a.luau"))])), Some(FsChanged { paths: vec!["a.luau".into()] }));
        assert_eq!(classify(&root, &Gitignore::empty(), Ok(vec![event(root.join(".git/objects/x"))])), None);
        let mut rescan = event(root.join("a.luau"));
        rescan.event = rescan.event.clone().set_flag(Flag::Rescan);
        assert_eq!(classify(&root, &Gitignore::empty(), Ok(vec![rescan])), Some(FsChanged { paths: Vec::new() }));
        let error = notify_debouncer_full::notify::Error::generic("estouro");
        assert_eq!(classify(&root, &Gitignore::empty(), Err(vec![error])), Some(FsChanged { paths: Vec::new() }));
    }

    #[test]
    fn watch_reports_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let (tx, rx) = mpsc::channel();
        let _guard = watch(
            &root,
            move |change| {
                let _ = tx.send(change.paths);
            },
            || {},
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        std::fs::write(root.join("novo.luau"), "x").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let paths = rx.recv_timeout(left).expect("no event in 5 s");
            if paths.iter().any(|p| p == "novo.luau") {
                break;
            }
        }
    }

    fn gather(rx: &mpsc::Receiver<Vec<String>>, quiet: Duration, cap: Duration) -> (BTreeSet<String>, bool) {
        let mut seen = BTreeSet::new();
        let mut rescan = false;
        let end = std::time::Instant::now() + cap;
        while let Ok(paths) = rx.recv_timeout(quiet.min(end.saturating_duration_since(std::time::Instant::now()))) {
            rescan |= paths.is_empty();
            seen.extend(paths);
        }
        (seen, rescan)
    }

    fn watched(root: &Path) -> (WatchGuard, mpsc::Receiver<Vec<String>>) {
        let (tx, rx) = mpsc::channel();
        let guard = watch(
            root,
            move |change| {
                let _ = tx.send(change.paths);
            },
            || {},
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(150));
        (guard, rx)
    }

    #[test]
    fn edge_a_checkout_storm_reports_every_file_or_a_rescan() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let (_guard, rx) = watched(&root);
        let started = std::time::Instant::now();
        std::fs::create_dir_all(root.join("src")).unwrap();
        for i in 0..3000 {
            std::fs::write(root.join(format!("src/f{i}.luau")), "x").unwrap();
        }
        let written = started.elapsed();
        let (seen, rescan) = gather(&rx, Duration::from_millis(1500), Duration::from_secs(20));
        let missing = (0..3000).filter(|i| !seen.contains(&format!("src/f{i}.luau"))).count();
        eprintln!("edge timing: 3000 writes in {written:?}, settled after {:?}, {} paths, rescan {rescan}, missing {missing}", started.elapsed(), seen.len());
        assert!(rescan || missing == 0, "missing {missing} without a rescan");
    }

    #[test]
    fn edge_a_gitignore_written_after_open_silences_yeet_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let (_guard, rx) = watched(&root);
        std::fs::write(root.join(".gitignore"), ".yeet/\n").unwrap();
        std::fs::create_dir_all(root.join(".yeet")).unwrap();
        gather(&rx, Duration::from_millis(500), Duration::from_secs(3));
        std::fs::write(root.join(".yeet").join("pairing"), "1").unwrap();
        std::fs::write(root.join("x.luau"), "print(1)").unwrap();
        let (seen, _) = gather(&rx, Duration::from_millis(1000), Duration::from_secs(5));
        assert!(!seen.contains(".yeet/pairing"), "{seen:?}");
        assert!(seen.contains("x.luau"), "{seen:?}");
    }

    #[test]
    fn edge_yeet_heartbeat_is_silent_when_gitignore_lists_yeet() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::write(root.join(".gitignore"), ".yeet/\n").unwrap();
        std::fs::create_dir_all(root.join(".yeet")).unwrap();
        let (_guard, rx) = watched(&root);
        std::fs::write(root.join(".yeet").join("pairing"), "1").unwrap();
        std::fs::write(root.join(".yeet").join("active-place.json"), r#"{"placeId":1}"#).unwrap();
        let (seen, _) = gather(&rx, Duration::from_millis(1000), Duration::from_secs(5));
        assert!(!seen.contains(".yeet/pairing"), "{seen:?}");
        assert!(seen.contains(".yeet/active-place.json"), "{seen:?}");
    }

    #[test]
    fn git_state_changed_sees_head_index_and_refs_only() {
        let root = PathBuf::from("/proj");
        let hit = |p: &str| git_state_changed(&root, &Ok(vec![event(root.join(p))]));
        assert!(hit(".git/HEAD"));
        assert!(hit(".git/index"));
        assert!(hit(".git/refs/heads/main"));
        assert!(hit(".git/MERGE_HEAD"));
        assert!(hit(".git/rebase-merge/head-name"));
        assert!(!hit(".git/index.lock"));
        assert!(!hit(".git/objects/ab/cd"));
        assert!(!hit("src/a.luau"));
    }

    #[test]
    fn watch_emits_git_event_for_commit_state_but_not_fs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".git/refs/heads")).unwrap();
        let (tx, rx) = mpsc::channel();
        let fs_hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = fs_hits.clone();
        let _guard = watch(
            &root,
            move |_| {
                counter.fetch_add(1, Ordering::Relaxed);
            },
            move || {
                let _ = tx.send(());
            },
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        std::fs::write(root.join(".git/refs/heads/main"), "abc").unwrap();
        rx.recv_timeout(Duration::from_secs(5)).expect("no git event in 5 s");
        assert_eq!(fs_hits.load(Ordering::Relaxed), 0);
    }
}
