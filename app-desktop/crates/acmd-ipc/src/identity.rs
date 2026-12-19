//! Persistent desktop client identity (`ClientHello`) and platform kind.

use std::fs;
use std::path::Path;

use acmd_wire::ClientHello;
use uuid::Uuid;

/// Persistent client identity announced to the daemon during `hello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientIdentity {
    pub id: String,
    pub kind: String,
    pub device: String,
    pub caps: Vec<String>,
    pub on_host: bool,
}

impl ClientIdentity {
    /// Loads the client UUID from `id_path` or generates and persists a new one.
    pub fn load_or_create(id_path: &Path) -> Self {
        let id = fs::read_to_string(id_path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let fresh = Uuid::new_v4().to_string();
                if let Some(parent) = id_path.parent() {
                    drop(fs::create_dir_all(parent));
                }
                drop(fs::write(id_path, &fresh));
                fresh
            });

        Self {
            id,
            kind: default_client_kind().to_string(),
            device: device_name(),
            caps: default_caps(),
            on_host: true,
        }
    }

    #[must_use]
    pub fn to_hello(&self) -> ClientHello {
        ClientHello {
            id: self.id.clone(),
            kind: self.kind.clone(),
            device: (!self.device.is_empty()).then(|| self.device.clone()),
            caps: Some(self.caps.clone()),
            on_host: Some(self.on_host),
        }
    }
}

#[must_use]
pub const fn default_client_kind() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "mac"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "linux"
    }
}

#[must_use]
pub fn default_caps() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        vec![
            "notify".to_string(),
            "sound".to_string(),
            "attach".to_string(),
            "speech".to_string(),
        ]
    }
    #[cfg(not(target_os = "macos"))]
    {
        vec![
            "notify".to_string(),
            "sound".to_string(),
            "attach".to_string(),
        ]
    }
}

fn device_name() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "desktop".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_persists_uuid_across_loads() {
        let dir = std::env::temp_dir().join(format!("acmd-id-test-{}", Uuid::new_v4()));
        let path = dir.join("client-id");
        let a = ClientIdentity::load_or_create(&path);
        let b = ClientIdentity::load_or_create(&path);
        assert_eq!(a.id, b.id);
        assert!(!a.id.is_empty());
        let hello = a.to_hello();
        assert_eq!(hello.id, a.id);
        assert_eq!(hello.on_host, Some(true));
        drop(fs::remove_dir_all(dir));
    }
}
