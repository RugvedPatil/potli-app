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
