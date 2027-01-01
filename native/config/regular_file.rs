//! Open only ordinary configuration/credential files, without blocking on a FIFO.
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::Path,
};

pub(super) fn open(path: &Path) -> io::Result<File> {
    let invalid = || io::Error::other("Configuration or credential must be a regular file.");
    // Follow regular symlinks as before, but reject special targets before opening.
    if !fs::metadata(path)?.is_file() {
        return Err(invalid());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A concurrent replacement with a FIFO must not block the runtime at open().
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid());
    }
    Ok(file)
}
