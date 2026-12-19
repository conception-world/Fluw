use super::Provider;
use crate::agent::runtime::write_atomic;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const FILE: &str = "accounts.json";
pub const PRIMARY_LABEL: &str = "Personal";
const LABEL_MAX: usize = 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    pub id: String,
    pub provider: Provider,
    pub label: String,
    #[serde(default)]
    pub dir: Option<String>,
}

impl Stored {
    pub fn primary(&self) -> bool {
        self.dir.is_none()
    }
}

#[derive(Serialize, Deserialize, Default)]
struct File {
    accounts: Vec<Stored>,
}

fn primary_of(provider: Provider) -> Stored {
    Stored { id: provider.as_str().into(), provider, label: PRIMARY_LABEL.into(), dir: None }
}

pub fn ensure_primaries(list: &mut Vec<Stored>) {
    for provider in Provider::ALL {
        let has = list.iter().any(|a| a.provider == provider && a.primary());
        if has {
            continue;
        }
        let at = list.iter().position(|a| a.provider == provider).unwrap_or(list.len());
        list.insert(at, primary_of(provider));
    }
    list.sort_by_key(|a| a.provider as u8);
}

pub fn load(path: &Path) -> Vec<Stored> {
    let mut list = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<File>(text.trim_start_matches('\u{feff}')).ok())
        .map(|f| f.accounts)
        .unwrap_or_default();
    ensure_primaries(&mut list);
    list
}

pub fn save(path: &Path, list: &[Stored]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&File { accounts: list.to_vec() }).map_err(|e| e.to_string())?;
    write_atomic(path, text.as_bytes()).map_err(|e| format!("Couldn't save the accounts: {e}"))
}

static SERIAL: AtomicU64 = AtomicU64::new(0);

fn fresh_id(list: &[Stored]) -> String {
    loop {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let seed = format!("{nanos}-{}-{}", std::process::id(), SERIAL.fetch_add(1, Ordering::Relaxed));
        let hash = Sha256::digest(seed.as_bytes());
        let id: String = hash.iter().take(3).map(|b| format!("{b:02x}")).collect();
        if !list.iter().any(|a| a.id == id) {
            return id;
        }
    }
}

pub fn clean_label(list: &[Stored], provider: Provider, skip: Option<&str>, label: &str) -> Result<String, String> {
    let label = label.trim();
    if label.is_empty() {
        return Err("Give the account a name".into());
    }
    if label.chars().count() > LABEL_MAX {
        return Err(format!("Keep the name under {LABEL_MAX} characters"));
    }
    let taken = list.iter().any(|a| a.provider == provider && Some(a.id.as_str()) != skip && a.label.eq_ignore_ascii_case(label));
    if taken {
        return Err("Another account already has that name".into());
    }
    Ok(label.to_string())
}

pub fn add(list: &mut Vec<Stored>, root: &Path, provider: Provider, label: &str) -> Result<Stored, String> {
    let label = clean_label(list, provider, None, label)?;
    let id = fresh_id(list);
    let dir = root.join("accounts").join(provider.as_str()).join(&id);
    let stored = Stored { id, provider, label, dir: Some(dir.to_string_lossy().into_owned()) };
    let end = list.iter().rposition(|a| a.provider == provider).map_or(list.len(), |i| i + 1);
    list.insert(end, stored.clone());
    Ok(stored)
}

pub fn rename(list: &mut [Stored], id: &str, label: &str) -> Result<(), String> {
    let at = list.iter().position(|a| a.id == id).ok_or("That account no longer exists")?;
    let label = clean_label(list, list[at].provider, Some(id), label)?;
    list[at].label = label;
    Ok(())
}

pub fn remove(list: &mut Vec<Stored>, id: &str) -> Result<Stored, String> {
    let at = list.iter().position(|a| a.id == id).ok_or("That account no longer exists")?;
    if list[at].primary() {
        return Err("The account already on this computer can't be removed".into());
    }
    Ok(list.remove(at))
}

pub fn reorder(list: &mut [Stored], provider: Provider, ids: &[String]) -> Result<(), String> {
    let slots: Vec<usize> = list.iter().enumerate().filter(|(_, a)| a.provider == provider).map(|(i, _)| i).collect();
    let mut sorted_given: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut sorted_have: Vec<&str> = slots.iter().map(|&i| list[i].id.as_str()).collect();
    sorted_given.sort_unstable();
    sorted_have.sort_unstable();
    if sorted_given != sorted_have {
        return Err("The account list changed, try again".into());
    }
    let reordered: Vec<Stored> = ids.iter().filter_map(|id| list.iter().find(|a| &a.id == id).cloned()).collect();
    for (slot, account) in slots.into_iter().zip(reordered) {
        list[slot] = account;
    }
    Ok(())
}

pub fn dir_of(stored: &Stored) -> Option<PathBuf> {
    stored.dir.as_ref().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[Stored], provider: Provider) -> Vec<String> {
        list.iter().filter(|a| a.provider == provider).map(|a| a.id.clone()).collect()
    }

    #[test]
    fn missing_file_gives_one_primary_per_provider() {
        let dir = tempfile::tempdir().unwrap();
        let list = load(&dir.path().join(FILE));
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|a| a.primary() && a.label == "Personal"));
        assert_eq!(ids(&list, Provider::Claude), ["claude"]);
        assert_eq!(ids(&list, Provider::Codex), ["codex"]);
    }

    #[test]
    fn corrupt_file_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), "{ nope").unwrap();
        assert_eq!(load(&dir.path().join(FILE)).len(), 2);
    }

    #[test]
    fn a_file_without_the_primary_gets_it_back_first() {
        let dir = tempfile::tempdir().unwrap();
        let extra = Stored { id: "ab12cd".into(), provider: Provider::Claude, label: "Studio".into(), dir: Some("x".into()) };
        save(&dir.path().join(FILE), &[extra]).unwrap();
        let list = load(&dir.path().join(FILE));
        assert_eq!(ids(&list, Provider::Claude), ["claude", "ab12cd"]);
    }

    #[test]
    fn new_accounts_get_a_short_id_a_folder_and_the_end_of_their_provider() {
        let root = tempfile::tempdir().unwrap();
        let mut list = load(&root.path().join(FILE));
        let a = add(&mut list, root.path(), Provider::Claude, " Studio ").unwrap();
        let b = add(&mut list, root.path(), Provider::Claude, "Work").unwrap();
        let c = add(&mut list, root.path(), Provider::Codex, "Studio").unwrap();
        assert_eq!(a.id.len(), 6);
        assert_ne!(a.id, b.id);
        assert_eq!(a.label, "Studio");
        assert_eq!(dir_of(&a).unwrap(), root.path().join("accounts").join("claude").join(&a.id));
        assert_eq!(ids(&list, Provider::Claude), ["claude".to_string(), a.id, b.id]);
        assert_eq!(ids(&list, Provider::Codex), ["codex".to_string(), c.id]);
    }

    #[test]
    fn names_must_be_filled_short_and_unique_within_a_provider() {
        let root = tempfile::tempdir().unwrap();
        let mut list = load(&root.path().join(FILE));
        assert!(add(&mut list, root.path(), Provider::Claude, "  ").is_err());
        assert!(add(&mut list, root.path(), Provider::Claude, &"x".repeat(33)).is_err());
        assert!(add(&mut list, root.path(), Provider::Claude, "personal").is_err());
        assert!(add(&mut list, root.path(), Provider::Codex, "Studio").is_ok());
        assert!(add(&mut list, root.path(), Provider::Claude, "Studio").is_ok());
    }

    #[test]
    fn the_primary_can_be_renamed_but_never_removed() {
        let root = tempfile::tempdir().unwrap();
        let mut list = load(&root.path().join(FILE));
        rename(&mut list, "claude", "Main").unwrap();
        assert_eq!(list[0].label, "Main");
        assert!(remove(&mut list, "claude").is_err());
        assert_eq!(list.len(), 2);
        let extra = add(&mut list, root.path(), Provider::Claude, "Studio").unwrap();
        assert_eq!(remove(&mut list, &extra.id).unwrap().label, "Studio");
        assert!(remove(&mut list, &extra.id).is_err());
    }

    #[test]
    fn reorder_moves_only_that_provider_and_refuses_a_stale_list() {
        let root = tempfile::tempdir().unwrap();
        let mut list = load(&root.path().join(FILE));
        let a = add(&mut list, root.path(), Provider::Claude, "A").unwrap();
        let b = add(&mut list, root.path(), Provider::Claude, "B").unwrap();
        reorder(&mut list, Provider::Claude, &[b.id.clone(), "claude".into(), a.id.clone()]).unwrap();
        assert_eq!(ids(&list, Provider::Claude), [b.id.clone(), "claude".to_string(), a.id.clone()]);
        assert_eq!(ids(&list, Provider::Codex), ["codex"]);
        assert!(reorder(&mut list, Provider::Claude, &[b.id.clone(), "claude".into()]).is_err());
        assert!(reorder(&mut list, Provider::Claude, &["codex".into(), b.id, a.id]).is_err());
    }

    #[test]
    fn saved_order_survives_a_reload() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join(FILE);
        let mut list = load(&file);
        let a = add(&mut list, root.path(), Provider::Codex, "A").unwrap();
        reorder(&mut list, Provider::Codex, &[a.id.clone(), "codex".into()]).unwrap();
        save(&file, &list).unwrap();
        assert_eq!(ids(&load(&file), Provider::Codex), [a.id, "codex".to_string()]);
    }
}
