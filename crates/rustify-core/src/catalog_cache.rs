//! On-disk cache for Spotify Pathfinder catalog responses (home, album, playlist, artist, search,
//! library and browse pages). Keeping the raw JSON saves the network round trip and parsing stays
//! identical; it never holds the pages in RAM.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DISK_BUDGET: u64 = 12 * 1024 * 1024;
const MAX_ENTRY: u64 = 4 * 1024 * 1024;
const MAX_FILES: usize = 240;
static WRITES: AtomicU64 = AtomicU64::new(0);

fn cache_root() -> PathBuf {
    if let Ok(p) = std::env::var("RUSTIFY_CACHE") {
        PathBuf::from(p).join("catalog")
    } else {
        crate::user_data::data_dir().join("cache").join("catalog")
    }
}

fn cache_key(text: &str) -> String {
    let mut a = 0xcbf29ce484222325u64;
    let mut b = 0x84222325cbf29ce4u64;
    for byte in text.as_bytes() {
        a ^= u64::from(*byte);
        a = a.wrapping_mul(0x100000001b3);
        b = b.rotate_left(5) ^ u64::from(*byte);
        b = b.wrapping_mul(0x100000001b3);
    }
    format!("{a:016x}{b:016x}.json")
}

fn path_in(dir: &Path, key: &str) -> PathBuf {
    dir.join(cache_key(key))
}

fn load_at(dir: &Path, key: &str, max_age: Duration) -> Option<Value> {
    let path = path_in(dir, key);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_ENTRY {
        return None;
    }
    if let Ok(modified) = meta.modified() {
        if modified.elapsed().is_ok_and(|age| age > max_age) {
            return None;
        }
    }
    serde_json::from_slice(&fs::read(&path).ok()?).ok()
}

fn prune_at(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        files.push((meta.modified().unwrap_or(UNIX_EPOCH), meta.len(), path));
    }
    let mut total: u64 = files.iter().map(|(_, len, _)| *len).sum();
    if total <= DISK_BUDGET && files.len() <= MAX_FILES {
        return;
    }
    files.sort_by_key(|(modified, _, _)| *modified);
    let mut count = files.len();
    for (_, len, path) in files {
        if total <= DISK_BUDGET && count <= MAX_FILES {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
            count = count.saturating_sub(1);
        }
    }
}

fn store_at(dir: &Path, key: &str, value: &Value, do_prune: bool) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec(value) else { return };
    if bytes.is_empty() || bytes.len() as u64 > MAX_ENTRY {
        return;
    }
    let name = cache_key(key);
    let path = dir.join(&name);
    let tmp = dir.join(format!(
        "{name}.tmp-{}-{}",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    if fs::write(&tmp, &bytes).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    if do_prune {
        prune_at(dir);
    }
}

/// A fresh cached response, if one exists and is no older than `max_age`.
pub fn load(key: &str, max_age: Duration) -> Option<Value> {
    load_at(&cache_root(), key, max_age)
}

/// Any cached response, even when stale, used when the network request fails.
pub fn load_stale(key: &str) -> Option<Value> {
    load_at(&cache_root(), key, Duration::from_secs(30 * 24 * 60 * 60))
}

/// Stores a response for later loads. Large or unwritable entries are skipped silently.
pub fn store(key: &str, value: &Value) {
    let prune_now = WRITES.load(Ordering::Relaxed) % 8 == 7;
    store_at(&cache_root(), key, value, prune_now);
}

fn dir_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect()
}

/// Bytes held by the catalog cache.
pub fn bytes() -> std::io::Result<u64> {
    let mut total = 0u64;
    for path in dir_files(&cache_root()) {
        if let Ok(meta) = fs::metadata(&path) {
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    Ok(total)
}

/// Removes all cached catalog pages and returns how many bytes were freed.
pub fn clear() -> std::io::Result<u64> {
    let mut freed = 0u64;
    for path in dir_files(&cache_root()) {
        if let Ok(meta) = fs::metadata(&path) {
            if meta.is_file() && fs::remove_file(&path).is_ok() {
                freed = freed.saturating_add(meta.len());
            }
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustify-catalog-cache-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn roundtrip_ttl_and_clear() {
        let dir = temp_dir();
        let value = json!({ "data": { "home": { "title": "Home" } } });
        assert!(load_at(&dir, "home", Duration::from_secs(60)).is_none());
        store_at(&dir, "home", &value, false);
        store_at(&dir, "album", &json!({ "data": { "album": 1 } }), false);
        assert_eq!(load_at(&dir, "home", Duration::from_secs(60)), Some(value));
        assert!(load_at(&dir, "home", Duration::ZERO).is_none());
        let mut total = 0u64;
        for path in dir_files(&dir) {
            total += fs::metadata(&path).unwrap().len();
            assert!(fs::remove_file(&path).is_ok());
        }
        assert!(total > 0);
        assert_eq!(dir_files(&dir).len(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_do_not_collide_for_different_operations() {
        assert_ne!(cache_key("home:{\"a\":1}"), cache_key("home:{\"a\":2}"));
        assert_ne!(cache_key("album:1"), cache_key("playlist:1"));
    }
}
