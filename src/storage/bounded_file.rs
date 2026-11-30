use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

/// Reads a regular path up to `max_bytes`, rejecting files that exceed the limit.
pub fn read_bytes(path: impl AsRef<Path>, max_bytes: u64) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    // Reject special files before opening: a FIFO can otherwise block the
    // verification thread indefinitely waiting for a writer.
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a regular file"));
    }
    read_file(File::open(path)?, max_bytes)
}

pub fn read_file(file: File, max_bytes: u64) -> io::Result<Vec<u8>> {
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a regular file"));
    }
    if metadata.len() > max_bytes {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file exceeds size limit"));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file exceeds size limit"));
    }
    Ok(bytes)
}

pub fn read_utf8(path: impl AsRef<Path>, max_bytes: u64) -> io::Result<String> {
    String::from_utf8(read_bytes(path, max_bytes)?)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Reads only the final `max_bytes` of a file, for bounded log inspection.
pub fn read_tail(path: impl AsRef<Path>, max_bytes: u64) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(max_bytes).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_reader_rejects_non_files_and_oversized_artifacts() {
        let root = std::env::temp_dir().join(format!("dominion-bounded-reader-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("proof.txt");
        std::fs::write(&path, b"abcd").unwrap();
        assert_eq!(read_bytes(&path, 4).unwrap(), b"abcd");
        assert_eq!(read_bytes(&path, 3).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(read_bytes(&root, 4).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        #[cfg(unix)]
        {
            let fifo = root.join("pipe");
            let created = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap();
            assert!(created.success());
            assert_eq!(read_bytes(&fifo, 4).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
