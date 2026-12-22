//! SSH front end: `ssh -p 2222 host` plays Root Cause with nothing installed.

mod backend;
mod input;
mod leaderboard;
mod server;

pub use backend::RemoteBackend;
pub use input::{Decoder, Input, MOUSE_OFF, MOUSE_ON, decode};
pub use leaderboard::{DAYS_SHOWN, Leaderboard};
pub use server::{Connection, GameServer, player_id};

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use russh::keys::{Algorithm, PrivateKey, ssh_key::LineEnding};
use russh::server::Config;

/// Loads the host key at `path`, or creates an Ed25519 key there (mode 0600
/// on Unix) if it does not exist yet, so the server keeps its identity across
/// restarts. The file is created exclusively: if another process created it
/// first, its key is loaded instead, so every process uses the identity on disk.
pub fn load_or_create_host_key(path: &Path) -> std::io::Result<PrivateKey> {
    let load = || russh::keys::load_secret_key(path, None).map_err(std::io::Error::other);
    if path.exists() {
        return load();
    }
    let key =
        PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).map_err(std::io::Error::other)?;
    let text = key
        .to_openssh(LineEnding::LF)
        .map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match write_private(path, text.as_bytes()) {
        Ok(()) => Ok(key),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => load(),
        Err(e) => Err(e),
    }
}

/// Creates `path` with `bytes`, failing if it already exists.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(bytes)
}

/// Server settings for the game.
pub fn config(host_key: PrivateKey) -> Arc<Config> {
    Arc::new(Config {
        inactivity_timeout: Some(Duration::from_secs(30 * 60)),
        auth_rejection_time: Duration::from_secs(1),
        auth_rejection_time_initial: Some(Duration::from_secs(0)),
        keys: vec![host_key],
        nodelay: true,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_key_is_created_once_and_reused() {
        let dir = std::env::temp_dir().join(format!("rc-hostkey-{}", std::process::id()));
        let path = dir.join("key");
        let _ = std::fs::remove_file(&path);
        let first = load_or_create_host_key(&path).unwrap();
        let second = load_or_create_host_key(&path).unwrap();
        assert_eq!(first.public_key(), second.public_key());
        // A key that appears between the check and the write wins.
        assert_eq!(
            write_private(&path, b"x").unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
