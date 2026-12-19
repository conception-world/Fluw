use crate::agent::runtime::Runtime;
use serde::Serialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

pub const RELEASE: &str = "io.github.conception-world.fluw";

#[derive(Default)]
pub struct Pending {
    found: Mutex<Option<Option<Update>>>,
    announced: AtomicBool,
}

impl Pending {
    fn cached(&self) -> Option<Option<Update>> {
        self.found.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, update: Option<Update>) {
        *self.found.lock().unwrap_or_else(|e| e.into_inner()) = Some(update);
    }

    fn waiting(&self) -> Option<Update> {
        self.cached().flatten()
    }
}

#[derive(Serialize, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    current: String,
    version: Option<String>,
    notes: String,
    local: bool,
    announce: bool,
}

fn summary(current: String, update: Option<&Update>, announce: bool) -> Check {
    Check {
        current,
        version: update.map(|u| u.version.clone()),
        notes: update.and_then(|u| u.body.clone()).unwrap_or_default(),
        local: false,
        announce,
    }
}

fn reason(e: &Error) -> String {
    match e {
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => {
            "The update signature doesn't match. Nothing was installed".into()
        }
        Error::Reqwest(_) | Error::Network(_) => "Can't reach the update server".into(),
        Error::ReleaseNotFound => "No published version was found".into(),
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => "The new version has no installer for this system".into(),
        other => format!("Update failed: {other}"),
    }
}

fn blocked(busy: usize, confirmed: bool) -> Option<usize> {
    (busy > 0 && !confirmed).then_some(busy)
}

#[tauri::command]
pub async fn update_check(app: AppHandle, manual: bool) -> Result<Check, String> {
    let current = app.package_info().version.to_string();
    if app.config().identifier != RELEASE {
        return Ok(Check { current, local: true, ..Check::default() });
    }
    let pending = app.state::<Pending>();
    if !manual && let Some(found) = pending.cached() {
        return Ok(summary(current, found.as_ref(), false));
    }
    let exit = app.clone();
    let updater = app.updater_builder().on_before_exit(move || crate::shutdown(&exit)).build().map_err(|e| reason(&e))?;
    let found = updater.check().await.map_err(|e| reason(&e))?;
    let announce = !manual && found.is_some() && !pending.announced.swap(true, Ordering::SeqCst);
    let check = summary(current, found.as_ref(), announce);
    pending.set(found);
    Ok(check)
}

#[tauri::command]
pub async fn update_install(app: AppHandle, confirmed: bool) -> Result<Option<usize>, String> {
    if let Some(n) = blocked(app.state::<Runtime>().busy(), confirmed) {
        return Ok(Some(n));
    }
    let update = app.state::<Pending>().waiting().ok_or("No new version is waiting. Check again")?;
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| reason(&e))?;
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn local_builds_keep_the_dev_identity_and_only_the_release_build_updates() {
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], "dev.fluw.next");
        let updater = &conf["plugins"]["updater"];
        assert!(updater["pubkey"].as_str().unwrap().len() > 40);
        assert_eq!(updater["endpoints"], json!(["https://github.com/conception-world/Fluw/releases/latest/download/latest.json"]));
        assert_eq!(updater["requireSignedVersion"], true);
        assert_eq!(updater["windows"]["installMode"], "passive");
        assert!(conf["bundle"].get("createUpdaterArtifacts").is_none());
        let release: Value = serde_json::from_str(include_str!("../tauri.release.conf.json")).unwrap();
        assert_eq!(release, json!({"identifier": RELEASE, "bundle": {"createUpdaterArtifacts": true}}));
    }

    #[test]
    fn release_workflow_builds_the_free_router_and_signs_the_updater() {
        let workflow = include_str!("../../.github/workflows/release.yml");
        for needed in [
            "args: --config src-tauri/tauri.release.conf.json",
            "TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}",
            "run: npm run freellm",
            "run: npm run yeet-daemon",
            "includeUpdaterJson: true",
            "releaseDraft: true",
        ] {
            assert!(workflow.contains(needed), "missing from the workflow: {needed}");
        }
        let pinned = regex::Regex::new(r"^[\w.-]+/[\w.-]+@[0-9a-f]{40} # \S.*$").unwrap();
        for action in workflow.lines().filter_map(|l| l.trim().trim_start_matches("- ").strip_prefix("uses: ")) {
            assert!(pinned.is_match(action), "action without SHA: {action}");
        }
    }

    #[test]
    fn errors_read_clearly() {
        let signature = "The update signature doesn't match. Nothing was installed";
        assert_eq!(reason(&Error::SignatureUtf8("x".into())), signature);
        assert_eq!(reason(&Error::MissingSignedVersion), signature);
        assert_eq!(reason(&Error::SignedVersionMismatch { signed: "1.0.0".into(), announced: "2.0.0".into() }), signature);
        assert_eq!(reason(&Error::Network("503".into())), "Can't reach the update server");
        assert_eq!(reason(&Error::ReleaseNotFound), "No published version was found");
        assert_eq!(reason(&Error::TargetsNotFound(vec!["windows-x86_64".into()])), "The new version has no installer for this system");
        assert!(reason(&Error::EmptyEndpoints).starts_with("Update failed: "));
    }

    #[test]
    fn install_waits_for_confirmation_only_while_agents_work() {
        assert_eq!(blocked(0, false), None);
        assert_eq!(blocked(2, false), Some(2));
        assert_eq!(blocked(2, true), None);
    }

    #[test]
    fn nothing_found_reads_as_up_to_date() {
        assert_eq!(summary("0.3.0".into(), None, false), Check { current: "0.3.0".into(), ..Check::default() });
    }
}
