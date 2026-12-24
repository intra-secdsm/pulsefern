use crate::{MAX_FILE_BYTES, ProjectError};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Removes the temporary file unless it was renamed into place.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A file that replaces `path` only when [`Self::commit`] is called. Until
/// then the data is in a temporary file beside it.
pub struct Atomic {
    path: PathBuf,
    /// Dropped after `file`, because Windows cannot delete an open file.
    file: Option<File>,
    temp: Temp,
}

impl Atomic {
    pub fn create(path: &Path) -> Result<Self, ProjectError> {
        static SERIAL: AtomicU32 = AtomicU32::new(0);
        let err = ProjectError::io("write", path);
        // Follow a symbolic link so that the link itself survives.
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let Some(name) = path.file_name() else {
            return Err(err(std::io::ErrorKind::InvalidInput.into()));
        };
        let mut temp = std::ffi::OsString::from(".");
        temp.push(name);
        temp.push(format!(".{}-{}.tmp", std::process::id(), SERIAL.fetch_add(1, Relaxed)));
        let temp = path.with_file_name(temp);
        let file = OpenOptions::new().write(true).create_new(true).open(&temp).map_err(&err)?;
        Ok(Self { path, file: Some(file), temp: Temp(temp) })
    }
    /// A second handle on the temporary file, to write through.
    pub fn handle(&self) -> Result<File, ProjectError> {
        let file = self.file.as_ref().ok_or_else(|| std::io::ErrorKind::NotFound.into());
        file.and_then(File::try_clone).map_err(ProjectError::io("write", &self.path))
    }
    /// Call after every other handle has been flushed and dropped.
    pub fn commit(mut self) -> Result<(), ProjectError> {
        let err = ProjectError::io("write", &self.path);
        if let Some(f) = self.file.take() {
            f.sync_all().map_err(&err)?;
        }
        fs::rename(&self.temp.0, &self.path).map_err(&err)?;
        std::mem::forget(self.temp);
        // Persist the rename as well; directories cannot be synced on Windows.
        #[cfg(unix)]
        if let Some(Ok(d)) = self.path.parent().map(File::open) {
            let _ = d.sync_all();
        }
        Ok(())
    }
}

/// Replace `path` with whatever `write` produces, or leave it untouched if
/// anything fails: the data reaches the disk before the old file is replaced.
pub fn write_atomic<T>(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<T, ProjectError>,
) -> Result<T, ProjectError> {
    let a = Atomic::create(path)?;
    let mut w = BufWriter::new(a.handle()?);
    let out = write(&mut w)?;
    w.flush().map_err(ProjectError::io("write", path))?;
    drop(w);
    a.commit()?;
    Ok(out)
}

/// Open a regular file of acceptable size. Pipes and devices could block or
/// never end, so the kind is checked before opening.
pub fn open(path: &Path) -> Result<(File, u64), ProjectError> {
    let err = ProjectError::io("open", path);
    let meta = fs::metadata(path).map_err(&err)?;
    if !meta.is_file() {
        return Err(ProjectError::NotAProject(path.to_owned()));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(ProjectError::TooLarge(format!(
            "\"{}\" is {} MB and the limit is {} MB",
            path.display(),
            meta.len() >> 20,
            MAX_FILE_BYTES >> 20
        )));
    }
    Ok((File::open(path).map_err(&err)?, meta.len()))
}

/// Read to the end, failing once more than `limit` bytes have arrived.
pub fn read_limited(r: impl Read, limit: u64, what: &str) -> Result<Vec<u8>, ProjectError> {
    let mut v = vec![];
    r.take(limit + 1).read_to_end(&mut v).map_err(|e| ProjectError::Damaged(format!("{what}: {e}")))?;
    if v.len() as u64 > limit {
        return Err(ProjectError::TooLarge(format!("{what} exceeds {} MB", limit >> 20)));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_keeps_the_previous_file() {
        let dir = std::env::temp_dir().join(format!("pf-atomic-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song");
        write_atomic(&path, |w| w.write_all(b"good").map_err(ProjectError::io("write", &path))).unwrap();
        let r = write_atomic(&path, |w| {
            w.write_all(&[0; 100_000]).unwrap();
            Err::<(), _>(ProjectError::Damaged("power cut".into()))
        });
        assert!(r.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"good");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "temporary file left behind");
        fs::remove_dir_all(&dir).unwrap();
    }
}
