use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

const BILLING_VARS: [&str; 16] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_SMALL_FAST_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_CUSTOM_HEADERS",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
    "CODEX_API_KEY",
    "CODEX_ACCESS_TOKEN",
];

pub fn command(exe: impl AsRef<OsStr>, cwd: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.current_dir(cwd);
    for key in BILLING_VARS {
        cmd.env_remove(key);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    let mut cmd = command("taskkill", Path::new("."));
    #[cfg(windows)]
    cmd.args(["/T", "/F", "/PID", &pid.to_string()]);
    #[cfg(not(windows))]
    let mut cmd = command("kill", Path::new("."));
    #[cfg(not(windows))]
    cmd.args(["-9", &pid.to_string()]);
    let _ = cmd.stdout(Stdio::null()).stderr(Stdio::null()).status();
}

pub fn wait_exit(pid: u32, timeout: std::time::Duration) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
        let end = std::time::Instant::now() + timeout;
        loop {
            let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !handle.is_null() {
                let left = end.saturating_duration_since(std::time::Instant::now());
                let waited = WaitForSingleObject(handle, left.as_millis().min(u32::MAX as u128 - 1) as u32);
                CloseHandle(handle);
                return waited != WAIT_TIMEOUT;
            }
            if GetLastError() == ERROR_INVALID_PARAMETER {
                return true;
            }
            if std::time::Instant::now() >= end {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    #[cfg(not(windows))]
    {
        let end = std::time::Instant::now() + timeout;
        loop {
            let alive = command("kill", Path::new(".")).args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
            if !alive {
                return true;
            }
            if std::time::Instant::now() >= end {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

#[cfg(windows)]
fn job() -> Option<usize> {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    static JOB: OnceLock<Option<usize>> = OnceLock::new();
    *JOB.get_or_init(|| unsafe {
        let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if handle.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        (SetInformationJobObject(handle, JobObjectExtendedLimitInformation, (&raw const info).cast(), size) != 0).then_some(handle as usize)
    })
}

pub fn bind_to_job(child: &std::process::Child) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        job().is_some_and(|job| unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle() as _) != 0 })
    }
    #[cfg(not(windows))]
    {
        let _ = child;
        false
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::Stdio;
    use windows_sys::Win32::System::JobObjects::{IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, QueryInformationJobObject};

    #[test]
    fn a_bound_child_is_in_the_kill_on_close_job() {
        let mut child = command("ping", Path::new(".")).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        assert!(bind_to_job(&child));
        let job = job().unwrap();
        let mut inside = 0;
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        let (found, queried) = unsafe {
            use std::os::windows::io::AsRawHandle;
            (
                IsProcessInJob(child.as_raw_handle() as _, job as _, &mut inside) != 0,
                QueryInformationJobObject(job as _, JobObjectExtendedLimitInformation, (&raw mut info).cast(), std::mem::size_of_val(&info) as u32, std::ptr::null_mut()) != 0,
            )
        };
        let _ = child.kill();
        let _ = child.wait();
        assert!(found && inside != 0 && queried);
        assert_eq!(info.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE);
    }

    #[test]
    fn wait_exit_waits_for_the_process_and_gives_up_on_time() {
        let mut child = command("ping", Path::new(".")).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        let started = std::time::Instant::now();
        assert!(!wait_exit(child.id(), std::time::Duration::from_millis(200)));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        let _ = child.kill();
        assert!(wait_exit(child.id(), std::time::Duration::from_secs(5)));
        let _ = child.wait();
    }

    #[cfg(windows)]
    #[test]
    fn wait_exit_never_calls_a_process_it_cannot_open_gone() {
        assert!(!wait_exit(4, std::time::Duration::from_millis(100)));
    }

    #[test]
    fn children_never_inherit_a_billing_key() {
        let mut cmd = command("x", Path::new("."));
        cmd.env("ANTHROPIC_BASE_URL", "http://127.0.0.1:4100");
        let envs: Vec<(String, Option<String>)> = cmd.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned()))).collect();
        assert!(envs.contains(&("ANTHROPIC_API_KEY".into(), None)));
        assert!(envs.contains(&("OPENAI_API_KEY".into(), None)));
        assert!(envs.contains(&("ANTHROPIC_BASE_URL".into(), Some("http://127.0.0.1:4100".into()))));
    }

    #[test]
    fn edge_the_yeet_daemon_dies_with_fluw() {
        use std::os::windows::io::AsRawHandle;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".fake-yeet.json"), r#"{"mode":"silent"}"#).unwrap();
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-yeet-daemon").join("fake-yeet-daemon.cmd");
        let mut child = crate::yeet::daemon::spawn(&fake, dir.path()).unwrap();
        let job = job().unwrap();
        let mut inside = 0;
        unsafe { IsProcessInJob(child.as_raw_handle() as _, job as _, &mut inside) };
        kill_tree(child.id());
        let _ = child.wait();
        assert_ne!(inside, 0);
    }
}
