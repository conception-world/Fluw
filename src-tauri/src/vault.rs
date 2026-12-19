use std::path::Path;
#[cfg(any(test, not(windows)))]
use std::path::PathBuf;

pub trait Vault: Send + Sync {
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, value: &str) -> Result<(), String>;
}

#[cfg(any(test, not(windows)))]
pub struct File(pub PathBuf);

#[cfg(any(test, not(windows)))]
impl Vault for File {
    fn get(&self) -> Result<Option<String>, String> {
        match std::fs::read_to_string(&self.0) {
            Ok(text) => Ok(Some(text.trim().to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Couldn't read {}: {e}", self.0.display())),
        }
    }

    fn set(&self, value: &str) -> Result<(), String> {
        if let Some(dir) = self.0.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(&self.0, value).map_err(|e| format!("Couldn't save {}: {e}", self.0.display()))
    }
}

pub fn system(name: &str, dir: &Path) -> Box<dyn Vault> {
    #[cfg(windows)]
    {
        Box::new(win::Credential(target(name, dir)))
    }
    #[cfg(not(windows))]
    {
        Box::new(File(dir.join(format!("{name}.key"))))
    }
}

#[cfg(windows)]
fn target(name: &str, dir: &Path) -> String {
    use sha2::{Digest, Sha256};
    let tag: String = Sha256::digest(dir.to_string_lossy().to_lowercase().as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("Fluw/{name}/{tag}")
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW, CredWriteW};

    pub struct Credential(pub String);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    impl super::Vault for Credential {
        fn get(&self) -> Result<Option<String>, String> {
            let target = wide(&self.0);
            let mut found: *mut CREDENTIALW = std::ptr::null_mut();
            if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) } == 0 {
                return if unsafe { GetLastError() } == ERROR_NOT_FOUND { Ok(None) } else { Err("Couldn't read the Windows credential store".into()) };
            }
            let value = unsafe {
                let cred = &*found;
                let blob = std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
                let value = String::from_utf8(blob.to_vec()).ok();
                CredFree(found as *const _);
                value
            };
            Ok(value)
        }

        fn set(&self, value: &str) -> Result<(), String> {
            let mut target = wide(&self.0);
            let mut user = wide("fluw");
            let mut blob = value.as_bytes().to_vec();
            let cred = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: target.as_mut_ptr(),
                UserName: user.as_mut_ptr(),
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            if unsafe { CredWriteW(&cred, 0) } == 0 { Err("Couldn't save to the Windows credential store".into()) } else { Ok(()) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_vault_reads_back_what_it_saved() {
        let dir = tempfile::tempdir().unwrap();
        let vault = File(dir.path().join("deep").join("k"));
        assert_eq!(vault.get().unwrap(), None);
        vault.set("abc").unwrap();
        assert_eq!(vault.get().unwrap().as_deref(), Some("abc"));
    }

    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_windows_credential_store_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let vault = system("vault-test", dir.path());
        assert_eq!(vault.get().unwrap(), None);
        vault.set("abc").unwrap();
        assert_eq!(vault.get().unwrap().as_deref(), Some("abc"));
        let _ = std::process::Command::new("cmdkey").arg(format!("/delete:{}", target("vault-test", dir.path()))).output();
        assert_eq!(vault.get().unwrap(), None);
    }
}
