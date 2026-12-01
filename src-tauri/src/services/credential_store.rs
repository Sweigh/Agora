// Credential Store - secrets in Windows Credential Manager (not in AgoraTauri.json)
//
// The POESESSID grants full access to the user's PoE account. It used to be
// stored in plain text in %APPDATA%\Agora\AgoraTauri.json (and so in any
// AgoraTauri.json.bak copy). It now lives in Windows Credential Manager as a
// generic credential, protected by the user's Windows login (DPAPI).
//
// View/delete it in: Control Panel > Credential Manager > Windows Credentials
// > "Agora/POESESSID".

/// Credential Manager target name for the PoE session id.
pub const POESESSID_TARGET: &str = "Agora/POESESSID";

#[cfg(windows)]
mod imp {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn is_not_found(e: &windows::core::Error) -> bool {
        e.code() == ERROR_NOT_FOUND.to_hresult()
    }

    pub fn read(target: &str) -> Result<Option<String>, String> {
        let target_w = HSTRING::from(target);
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW allocates `cred`; it is freed with CredFree below.
        let res = unsafe { CredReadW(&target_w, CRED_TYPE_GENERIC, 0, &mut cred) };
        if let Err(e) = res {
            return if is_not_found(&e) {
                Ok(None)
            } else {
                Err(format!("Credential Manager read failed: {}", e))
            };
        }
        // SAFETY: on success `cred` points to a valid CREDENTIALW whose blob is
        // CredentialBlobSize bytes long.
        let value = unsafe {
            let c = &*cred;
            let blob = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
            };
            CredFree(cred as *const core::ffi::c_void);
            blob
        };
        let s = String::from_utf8(value).map_err(|_| "Stored credential is not valid UTF-8".to_string())?;
        Ok(if s.is_empty() { None } else { Some(s) })
    }

    pub fn write(target: &str, secret: &str) -> Result<(), String> {
        let mut target_w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
        let mut user_w: Vec<u16> = "Agora".encode_utf16().chain(std::iter::once(0)).collect();
        let mut blob = secret.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Flags: CRED_FLAGS(0),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target_w.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user_w.as_mut_ptr()),
            ..Default::default()
        };
        // SAFETY: every pointer in `cred` stays valid for the duration of the call.
        let res = unsafe { CredWriteW(&cred, 0) };
        // Don't leave the secret in this buffer longer than needed
        blob.iter_mut().for_each(|b| *b = 0);
        res.map_err(|e| format!("Credential Manager write failed: {}", e))
    }

    pub fn delete(target: &str) -> Result<(), String> {
        let target_w = HSTRING::from(target);
        // SAFETY: plain FFI call with a valid, NUL-terminated target name.
        match unsafe { CredDeleteW(&target_w, CRED_TYPE_GENERIC, 0) } {
            Ok(()) => Ok(()),
            Err(e) if is_not_found(&e) => Ok(()),
            Err(e) => Err(format!("Credential Manager delete failed: {}", e)),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    // Agora is Windows-only; other targets have no secure store wired up.
    pub fn read(_target: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    pub fn write(_target: &str, _secret: &str) -> Result<(), String> {
        Err("No credential store on this platform".to_string())
    }
    pub fn delete(_target: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Read a secret. Missing -> Ok(None).
pub fn read(target: &str) -> Result<Option<String>, String> {
    imp::read(target)
}

/// Create or replace a secret.
pub fn write(target: &str, secret: &str) -> Result<(), String> {
    imp::write(target, secret)
}

/// Delete a secret. Missing is not an error.
pub fn delete(target: &str) -> Result<(), String> {
    imp::delete(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Touches the real Windows Credential Manager (under a test-only target
    /// name it cleans up), so it is opt-in:
    /// cargo test --manifest-path src-tauri/Cargo.toml credential_store -- --ignored
    #[test]
    #[ignore]
    fn round_trip_in_windows_credential_manager() {
        let target = format!("Agora/TEST-{}", std::process::id());
        assert_eq!(read(&target).unwrap(), None);
        write(&target, "abc123").unwrap();
        assert_eq!(read(&target).unwrap().as_deref(), Some("abc123"));
        write(&target, "def456").unwrap();
        assert_eq!(read(&target).unwrap().as_deref(), Some("def456"), "overwrite");
        delete(&target).unwrap();
        assert_eq!(read(&target).unwrap(), None);
        delete(&target).unwrap(); // deleting a missing credential is fine
    }
}
