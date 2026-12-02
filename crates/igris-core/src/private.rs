//! What IGRIS writes under its home folder holds task text and a tail of the agents' screens, so
//! it is readable by its owner only (Unix; other systems keep the platform default).
use std::fs::{DirBuilder, OpenOptions};
use std::io;
use std::path::Path;

/// `create_dir_all`, with mode 0700 for every folder it creates.
pub fn create_dir_all(dir: &Path) -> io::Result<()> {
    let mut b = DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
}

/// Options that create a missing file with mode 0600. An existing file keeps the mode it has.
pub fn file_options() -> OpenOptions {
    let mut o = OpenOptions::new();
    o.create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o
}
