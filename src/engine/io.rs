//! Safe file I/O utilities with size bounds, UTF-8/BOM handling, and atomic writes.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Retained size constant for large-file buffer thresholds and test compatibility.
pub const MMAP_THRESHOLD_BYTES: u64 = 1024 * 1024; // 1 MB
/// Hard safety limit to prevent unbounded memory exhaustion on accidental huge binary opens.
pub const MAX_FILE_SIZE_BYTES: u64 = 128 * 1024 * 1024; // 128 MB

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Reads a regular file safely into a UTF-8 `String` (stripping any leading UTF-8 BOM)
/// with consistent UTF-8 validation and upper size bounds across all file sizes.
pub fn read_file_content<P: AsRef<Path>>(path: P) -> io::Result<String> {
    let path = path.as_ref();
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Path is not a regular file",
        ));
    }
    let len = metadata.len();
    if len > MAX_FILE_SIZE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("File exceeds maximum supported size of {} MB", MAX_FILE_SIZE_BYTES / (1024 * 1024)),
        ));
    }

    let capacity = usize::try_from(len).unwrap_or(0).min(16 * 1024 * 1024);
    let mut bytes = Vec::with_capacity(capacity);
    let mut reader = BufReader::new(file.take(MAX_FILE_SIZE_BYTES + 1));
    reader.read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_SIZE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File grew beyond maximum supported size while reading",
        ));
    }

    let mut content = String::from_utf8(bytes)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("File is not valid UTF-8: {e}")))?;
    if content.starts_with('\u{FEFF}') {
        content.remove(0);
    }
    Ok(content)
}

/// Atomically writes `content` to `path` via a unique temporary file in the same directory + sync + rename.
pub fn write_file_atomic<P: AsRef<Path>>(path: P, content: &str) -> io::Result<()> {
    let target = path.as_ref();
    let parent = target.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let temp_path: PathBuf = parent.join(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));

    let write_res = (|| -> io::Result<()> {
        let mut temp_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)?;
        temp_file.write_all(content.as_bytes())?;
        temp_file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&temp_path, target) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    Ok(())
}
