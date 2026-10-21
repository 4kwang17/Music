//! The cutout model: downloaded once into the app's cache folder and checked
//! against its pinned size and SHA-256 before use. The model is SkyTNT's
//! anime-segmentation ISNet (Hugging Face `skytnt/anime-seg`, Apache-2.0).
#![allow(dead_code)] // TEMP: the cutout worker uses these from Task 3

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub const MODEL_URL: &str = "https://huggingface.co/skytnt/anime-seg/resolve/main/isnetis.onnx";
/// Pinned 2026-10-21 from the downloaded file.
pub const MODEL_SIZE: u64 = 176_069_933;
pub const MODEL_SHA256: &str = "f15622d853e8260172812b657053460e20806f04b9e05147d49af7bed31a6e99";

const FILE: &str = "isnetis.onnx";

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `file` is the model: the right size and SHA-256.
fn valid(file: &Path, size: u64, sha256: &str) -> bool {
    if fs::metadata(file).map(|m| m.len()).ok() != Some(size) {
        return false;
    }
    let Ok(mut reader) = File::open(file) else { return false };
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    hex(&hasher.finalize()) == sha256
}

/// The model's file in `dir`, downloading it from `url` first when it isn't
/// there (or isn't right). `progress(done, total)` follows the download. The
/// download goes to a `.part` file and only becomes the model once its size
/// and SHA-256 match.
pub fn ensure_model(
    dir: &Path,
    url: &str,
    size: u64,
    sha256: &str,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let file = dir.join(FILE);
    if valid(&file, size, sha256) {
        return Ok(file);
    }
    let failed = |e: &dyn std::fmt::Display| format!("Couldn't download the cutout model: {e}");
    fs::create_dir_all(dir).map_err(|e| failed(&e))?;
    let part = dir.join(format!("{FILE}.part"));
    let _ = fs::remove_file(&part);
    let response = ureq::get(url).call().map_err(|e| failed(&e))?;
    let mut reader = response.into_body().into_reader();
    let mut out = File::create(&part).map_err(|e| failed(&e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    let mut done = 0u64;
    let copied: io::Result<()> = (|| {
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                return out.flush();
            }
            out.write_all(&buffer[..n])?;
            hasher.update(&buffer[..n]);
            done += n as u64;
            progress(done, size);
        }
    })();
    drop(out);
    if let Err(e) = copied {
        let _ = fs::remove_file(&part);
        return Err(failed(&e));
    }
    if done != size || hex(&hasher.finalize()) != sha256 {
        let _ = fs::remove_file(&part);
        return Err("The cutout model didn't download correctly".into());
    }
    fs::rename(&part, &file).map_err(|e| failed(&e))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use sha2::{Digest, Sha256};

    use super::*;

    const BODY: &[u8] = b"pretend this is an onnx model";

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A one-file web server; returns its URL and how many requests it answered.
    fn serve(body: &'static [u8]) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/isnetis.onnx", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                seen.fetch_add(1, Ordering::SeqCst);
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        (url, count)
    }

    #[test]
    fn downloads_verifies_and_renames() {
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(BODY);
        let mut seen = 0;
        let file = ensure_model(dir.path(), &url, BODY.len() as u64, &sha(BODY), &mut |done, _| seen = done).unwrap();
        assert_eq!(fs::read(&file).unwrap(), BODY);
        assert_eq!(seen, BODY.len() as u64);
        assert!(!dir.path().join("isnetis.onnx.part").exists());
    }

    #[test]
    fn a_wrong_checksum_deletes_the_part() {
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(BODY);
        let wrong = "0".repeat(64);
        let error = ensure_model(dir.path(), &url, BODY.len() as u64, &wrong, &mut |_, _| {}).unwrap_err();
        assert_eq!(error, "The cutout model didn't download correctly");
        assert!(!dir.path().join("isnetis.onnx.part").exists());
        assert!(!dir.path().join("isnetis.onnx").exists());
    }

    #[test]
    fn a_valid_file_is_not_downloaded_again() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("isnetis.onnx"), BODY).unwrap();
        let (url, count) = serve(BODY);
        ensure_model(dir.path(), &url, BODY.len() as u64, &sha(BODY), &mut |_, _| {}).unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_leftover_part_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("isnetis.onnx.part"), b"half a file").unwrap();
        let (url, _) = serve(BODY);
        let file = ensure_model(dir.path(), &url, BODY.len() as u64, &sha(BODY), &mut |_, _| {}).unwrap();
        assert_eq!(fs::read(file).unwrap(), BODY);
    }
}
