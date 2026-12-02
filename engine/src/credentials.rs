//! Windows Credential Manager access, compatible with the keyring layout the
//! Python app writes: service "visual-learning", compound "{user}@visual-learning".

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_ENTERPRISE,
        CRED_TYPE_GENERIC,
    };

    const SERVICE: &str = "visual-learning";

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value).encode_wide().chain(Some(0)).collect()
    }

    struct Stored {
        user: String,
        blob: Vec<u8>,
    }

    unsafe fn read_target(target: &str) -> Option<Stored> {
        let name = wide(target);
        let mut raw: *mut CREDENTIALW = ptr::null_mut();
        if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) == 0 || raw.is_null() {
            return None;
        }
        let credential = &*raw;
        let user = if credential.UserName.is_null() {
            String::new()
        } else {
            let len = (0..).take_while(|&i| *credential.UserName.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(credential.UserName, len))
        };
        let blob = if credential.CredentialBlob.is_null() || credential.CredentialBlobSize == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(
                credential.CredentialBlob,
                credential.CredentialBlobSize as usize,
            )
            .to_vec()
        };
        CredFree(raw as *const _);
        Some(Stored { user, blob })
    }

    // keyring writes the password as UTF-16LE bytes.
    fn decode(blob: &[u8]) -> String {
        let units: Vec<u16> = blob
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    }

    pub fn get(provider: &str) -> Option<String> {
        if let Some(stored) = unsafe { read_target(SERVICE) } {
            if stored.user == provider {
                return Some(decode(&stored.blob));
            }
        }
        let compound = format!("{provider}@{SERVICE}");
        unsafe { read_target(&compound) }.map(|stored| decode(&stored.blob))
    }

    unsafe fn write(target: &str, user: &str, blob: &[u8]) -> bool {
        let target = wide(target);
        let user = wide(user);
        let mut credential: CREDENTIALW = std::mem::zeroed();
        credential.Type = CRED_TYPE_GENERIC;
        credential.TargetName = target.as_ptr() as *mut u16;
        credential.UserName = user.as_ptr() as *mut u16;
        credential.CredentialBlob = blob.as_ptr() as *mut u8;
        credential.CredentialBlobSize = blob.len() as u32;
        credential.Persist = CRED_PERSIST_ENTERPRISE;
        CredWriteW(&credential, 0) != 0
    }

    pub fn set(provider: &str, value: &str) -> Result<(), ()> {
        // keyring moves any other provider saved under the service name to its compound target.
        if let Some(existing) = unsafe { read_target(SERVICE) } {
            if existing.user != provider {
                let compound = format!("{}@{SERVICE}", existing.user);
                if !unsafe { write(&compound, &existing.user, &existing.blob) } {
                    return Err(());
                }
            }
        }
        let blob: Vec<u8> = value
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        if unsafe { write(SERVICE, provider, &blob) } {
            Ok(())
        } else {
            Err(())
        }
    }

    pub fn delete(provider: &str) -> Result<bool, ()> {
        let mut found = false;
        let service = wide(SERVICE);
        if let Some(stored) = unsafe { read_target(SERVICE) } {
            if stored.user == provider {
                found = true;
                unsafe { CredDeleteW(service.as_ptr(), CRED_TYPE_GENERIC, 0) };
            }
        }
        let compound = wide(&format!("{provider}@{SERVICE}"));
        if let Some(stored) = unsafe { read_target(&format!("{provider}@{SERVICE}")) } {
            if stored.user == provider {
                found = true;
                unsafe { CredDeleteW(compound.as_ptr(), CRED_TYPE_GENERIC, 0) };
            }
        }
        if found {
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn get(_provider: &str) -> Option<String> {
        None
    }
    pub fn set(_provider: &str, _value: &str) -> Result<(), ()> {
        Err(())
    }
    pub fn delete(_provider: &str) -> Result<bool, ()> {
        Ok(false)
    }
}

/// Saved key for a provider. Browser-test builds keep keys in memory (D-01).
pub fn get(provider: &str) -> Option<String> {
    #[cfg(feature = "test-fixtures")]
    if crate::test_hooks::enabled() {
        return crate::test_hooks::credentials().get(provider);
    }
    imp::get(provider)
}

pub fn set(provider: &str, value: &str) -> Result<(), ()> {
    #[cfg(feature = "test-fixtures")]
    if crate::test_hooks::enabled() {
        return crate::test_hooks::credentials().set(provider, value);
    }
    imp::set(provider, value)
}

pub fn delete(provider: &str) -> Result<bool, ()> {
    #[cfg(feature = "test-fixtures")]
    if crate::test_hooks::enabled() {
        return crate::test_hooks::credentials().delete(provider);
    }
    imp::delete(provider)
}
