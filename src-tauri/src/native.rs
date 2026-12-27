//! Calls into PotliPlugin.kt. Every call is async: most of them wait for the
//! user in another app, and a blocking wait on the main thread would freeze
//! the activity that has to deliver the answer.
//!
//! Off Android the same functions exist and refuse, so the crate still
//! builds and lints on the host.

use potli_core::Error;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct TextReply {
    pub text: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PathReply {
    pub path: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SavedReply {
    pub saved: bool,
}

#[cfg(target_os = "android")]
mod imp {
    use potli_core::Error;
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    pub struct Native(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::new("potli-native")
            .setup(|app, api| {
                let handle = api.register_android_plugin("com.zenith.potli", "PotliPlugin")?;
                app.manage(Native(handle));
                Ok(())
            })
            .build()
    }

    pub async fn call<T: DeserializeOwned>(
        app: &AppHandle,
        command: &str,
        payload: impl Serialize,
    ) -> Result<T, Error> {
        let native = app.state::<Native>();
        native
            .0
            .run_mobile_plugin_async(command, payload)
            .await
            .map_err(|e| Error::Invalid(native_message(&e.to_string())))
    }

    /// Kotlin rejections arrive wrapped; the user only needs the sentence.
    fn native_message(raw: &str) -> String {
        raw.rsplit_once(": ").map_or(raw, |(_, m)| m).to_string()
    }
}

#[cfg(target_os = "android")]
pub use imp::{call, plugin};

#[cfg(not(target_os = "android"))]
pub async fn call<T>(
    _app: &tauri::AppHandle,
    _command: &str,
    _payload: impl serde::Serialize,
) -> Result<T, Error> {
    Err(Error::Invalid("Only available on Android".into()))
}

/// Reads a file Kotlin left in the private cache, then deletes it. The cap
/// guards memory even though Kotlin already capped what it wrote.
pub fn take_file(path: &str, cap: usize) -> Result<Vec<u8>, Error> {
    use std::io::Read;
    let read = (|| {
        let file = std::fs::File::open(path)?;
        let mut bytes = Vec::new();
        file.take(cap as u64 + 1).read_to_end(&mut bytes)?;
        Ok::<_, std::io::Error>(bytes)
    })();
    // Removed whatever happened: a stale handoff file is never useful.
    let _ = std::fs::remove_file(path);
    let bytes = read.map_err(|e| Error::Internal(format!("could not read handoff file: {e}")))?;
    if bytes.len() > cap {
        return Err(Error::Invalid("That file is too large".into()));
    }
    Ok(bytes)
}

/// Standard base64 with padding, as Kotlin's `Base64.NO_WRAP` writes it.
/// Thirty lines here instead of a crate for the one place bytes arrive as text.
pub fn base64_decode(text: &str) -> Result<Vec<u8>, Error> {
    fn value(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bad = || Error::Internal("the vault sent malformed data".into());
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(bad());
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let last = bytes.len() / 4;
    for (i, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && i + 1 != last) {
            return Err(bad());
        }
        let mut n = 0u32;
        for &c in &chunk[..4 - pad] {
            n = (n << 6) | value(c).ok_or_else(bad)?;
        }
        n <<= 6 * pad as u32;
        let group = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&group[..3 - pad]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::base64_decode;

    #[test]
    fn decodes_padded_base64() {
        assert_eq!(base64_decode("").unwrap(), b"");
        assert_eq!(base64_decode("Zg==").unwrap(), b"f");
        assert_eq!(base64_decode("Zm8=").unwrap(), b"fo");
        assert_eq!(base64_decode("Zm9v").unwrap(), b"foo");
        assert_eq!(base64_decode("Zm9vYmFy").unwrap(), b"foobar");
        assert_eq!(base64_decode("/+8A").unwrap(), [0xff, 0xef, 0x00]);
    }

    #[test]
    fn rejects_malformed_base64() {
        for bad in ["Zg", "Zg=a", "Z===", "Zg==Zm9v", "Zm9v!A==", "Zm 9"] {
            assert!(base64_decode(bad).is_err(), "{bad}");
        }
    }
}
