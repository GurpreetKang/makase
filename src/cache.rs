//! The folder the model is kept in.
//!
//! The model is loaded by a large C++ library that trusts the file it is
//! given. Its hash is worked out once and remembered in a note beside it, so
//! the note is worth as much as the folder both of them are in. That folder
//! has to belong to the user and be closed to everyone else. Neither it nor
//! anything in it may be a link, a pipe or somebody else's file.

use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Write permission for the group or for everyone.
const WRITE_BY_OTHERS: u32 = 0o022;

fn user() -> u32 {
    extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: geteuid takes nothing and cannot fail.
    unsafe { geteuid() }
}

fn refuse(path: &Path, why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, format!("{} {why}", path.display()))
}

/// Holds a folder to the rules and closes it to other users. Returns whether
/// it was closed to their writing already. If it was not, what is in there
/// may be theirs, whatever a note says about it.
pub fn check_dir(dir: &Path) -> io::Result<bool> {
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() {
        return Err(refuse(dir, "is a link, and Makase keeps its files in a folder of its own. Put a real folder there"));
    }
    if !meta.is_dir() {
        return Err(refuse(dir, "is not a folder"));
    }
    if meta.uid() != user() {
        return Err(refuse(dir, "belongs to another user"));
    }
    if meta.mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(meta.mode() & WRITE_BY_OTHERS == 0)
}

/// `check_dir` for a folder that may not be there yet.
pub fn make_dir(dir: &Path) -> io::Result<bool> {
    if std::fs::symlink_metadata(dir).is_err() {
        if let Some(parent) = dir.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match std::fs::DirBuilder::new().mode(0o700).create(dir) {
            // Another Makase was faster.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            made => made?,
        }
    }
    check_dir(dir)
}

/// The rules for one file, given what is known about it.
fn check_file(path: &Path, meta: &Metadata) -> io::Result<()> {
    if meta.file_type().is_symlink() {
        return Err(refuse(path, "is a link"));
    }
    if !meta.is_file() {
        return Err(refuse(path, "is not a plain file"));
    }
    if meta.uid() != user() {
        return Err(refuse(path, "belongs to another user"));
    }
    Ok(())
}

/// Opens a file after looking at what is there, and makes sure that what was
/// opened is what was looked at. So a link is never followed, and a pipe
/// never waited on.
fn open_as(path: &Path, options: &OpenOptions) -> io::Result<File> {
    let seen = std::fs::symlink_metadata(path)?;
    check_file(path, &seen)?;
    let file = options.open(path)?;
    let opened = file.metadata()?;
    check_file(path, &opened)?;
    if (seen.dev(), seen.ino()) != (opened.dev(), opened.ino()) {
        return Err(refuse(path, "changed while it was being opened"));
    }
    Ok(file)
}

/// Opens one of the folder's files for reading. The second value is false
/// when other users could write to it until now.
pub fn open(path: &Path) -> io::Result<(File, bool)> {
    let file = open_as(path, OpenOptions::new().read(true))?;
    let mode = file.metadata()?.mode();
    if mode & 0o077 != 0 {
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    Ok((file, mode & WRITE_BY_OTHERS == 0))
}

/// Opens the file whose lock says that a download is under way.
pub fn open_lock(path: &Path) -> io::Result<File> {
    match OpenOptions::new().write(true).create_new(true).mode(0o600).open(path) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => open_as(path, OpenOptions::new().write(true)),
        made => made,
    }
}

/// Puts `text` in a file of the folder under a name of its own first, so the
/// file is there whole or not at all, and a link in its place is replaced and
/// never written through.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    let fresh = PathBuf::from(format!("{}.{}.new", path.display(), std::process::id()));
    let _ = std::fs::remove_file(&fresh);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&fresh)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&fresh, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&fresh);
    }
    written
}

/// How many bytes of a file are there. A link or anything else that is not a
/// file of the user's counts as none.
pub fn size(path: &Path) -> u64 {
    std::fs::symlink_metadata(path)
        .ok()
        .filter(|meta| check_file(path, meta).is_ok())
        .map_or(0, |meta| meta.len())
}

/// Removes whatever is at `path` unless it is a plain file of the user's.
pub fn clear_strange(path: &Path) {
    if std::fs::symlink_metadata(path).is_ok_and(|meta| check_file(path, &meta).is_err()) {
        let _ = std::fs::remove_file(path);
    }
}

/// What a file looked like when it was hashed. The change time is set by the
/// kernel on every write, rename and change of permissions, and no program
/// can set it back, which any program can do with the modification time.
///
/// The number of the disk is left out. Btrfs, which Omarchy installs on,
/// gives out a new one at every boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub size: u64,
    pub modified: i128,
    pub changed: i128,
    pub inode: u64,
}

impl Mark {
    pub fn of(file: &File) -> io::Result<Mark> {
        let meta = file.metadata()?;
        let nanos = |seconds: i64, nanos: i64| i128::from(seconds) * 1_000_000_000 + i128::from(nanos);
        Ok(Mark {
            size: meta.len(),
            modified: nanos(meta.mtime(), meta.mtime_nsec()),
            changed: nanos(meta.ctime(), meta.ctime_nsec()),
            inode: meta.ino(),
        })
    }

    /// Reads what `Display` writes. The notes of 0.4.2 and earlier have two
    /// numbers, and come back as `None`.
    pub fn read(text: &str) -> Option<Mark> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let [size, modified, changed, inode] = words[..] else { return None };
        Some(Mark {
            size: size.parse().ok()?,
            modified: modified.parse().ok()?,
            changed: changed.parse().ok()?,
            inode: inode.parse().ok()?,
        })
    }
}

impl std::fmt::Display for Mark {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} {} {} {}", self.size, self.modified, self.changed, self.inode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::temp_paths;
    use std::os::unix::fs::symlink;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().mode() & 0o777
    }

    fn chmod(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn the_folder_is_made_private_and_kept_so() {
        let dir = temp_paths().home.join("share/makase");
        assert!(check_dir(&dir).is_err(), "there is none yet");
        assert!(make_dir(&dir).unwrap());
        assert_eq!(mode(&dir), 0o700);
        // What 0.4.2 left: others can look but not write.
        chmod(&dir, 0o755);
        assert!(check_dir(&dir).unwrap());
        assert_eq!(mode(&dir), 0o700);
        // Others could write. It is closed, and the caller is told.
        for open in [0o775, 0o757, 0o777] {
            chmod(&dir, open);
            assert!(!make_dir(&dir).unwrap());
            assert_eq!(mode(&dir), 0o700);
            assert!(make_dir(&dir).unwrap());
        }
    }

    #[test]
    fn a_folder_that_is_a_link_or_not_a_folder_is_refused() {
        let home = temp_paths().home;
        let elsewhere = home.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        chmod(&elsewhere, 0o755);
        let dir = home.join("makase");
        symlink(&elsewhere, &dir).unwrap();
        assert!(make_dir(&dir).unwrap_err().to_string().contains("is a link"));
        assert_eq!(mode(&elsewhere), 0o755, "the folder behind the link is left as it was");
        std::fs::remove_file(&dir).unwrap();
        std::fs::write(&dir, "").unwrap();
        assert!(make_dir(&dir).unwrap_err().to_string().contains("not a folder"));
    }

    #[test]
    fn what_belongs_to_someone_else_is_refused() {
        // Every machine has these, and no test runs as their owner.
        if user() == 0 {
            return;
        }
        assert!(check_dir(Path::new("/usr")).unwrap_err().to_string().contains("another user"));
        assert!(open(Path::new("/etc/hosts")).unwrap_err().to_string().contains("another user"));
        assert_eq!(size(Path::new("/etc/hosts")), 0);
    }

    #[test]
    fn only_plain_files_are_opened() {
        let dir = temp_paths().home;
        let real = dir.join("real");
        std::fs::write(&real, "body").unwrap();
        let link = dir.join("link");
        symlink(&real, &link).unwrap();
        let dangling = dir.join("dangling");
        symlink(dir.join("nowhere"), &dangling).unwrap();
        let folder = dir.join("folder");
        std::fs::create_dir(&folder).unwrap();
        let pipe = dir.join("pipe");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        for strange in [&link, &dangling, &folder, &pipe] {
            assert!(open(strange).is_err(), "{}", strange.display());
            assert!(open_lock(strange).is_err(), "{}", strange.display());
            assert_eq!(size(strange), 0);
        }
        assert!(!dir.join("nowhere").exists(), "a lock is not made through a link");
        assert_eq!(size(&real), 4);
        assert!(open(&real).is_ok() && open_lock(&real).is_ok());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "body", "a lock empties nothing");

        for strange in [&link, &dangling, &pipe, &real] {
            clear_strange(strange);
        }
        assert!(real.exists() && !link.exists() && !pipe.exists());
        assert!(std::fs::symlink_metadata(&dangling).is_err());
    }

    #[test]
    fn a_file_others_could_write_is_closed_and_not_trusted() {
        let path = temp_paths().home.join("file");
        std::fs::write(&path, "body").unwrap();
        for (before, trusted) in [(0o644, true), (0o600, true), (0o664, false), (0o666, false)] {
            chmod(&path, before);
            assert_eq!(open(&path).unwrap().1, trusted, "{before:o}");
            assert_eq!(mode(&path), 0o600);
        }
    }

    #[test]
    fn a_write_replaces_a_link_and_leaves_what_is_behind_it() {
        let dir = temp_paths().home;
        let (behind, path) = (dir.join("behind"), dir.join("note"));
        std::fs::write(&behind, "mine").unwrap();
        symlink(&behind, &path).unwrap();
        write(&path, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&behind).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(!std::fs::symlink_metadata(&path).unwrap().file_type().is_symlink());
        assert_eq!(mode(&path), 0o600);
        // A failed write leaves nothing behind.
        let folder = dir.join("folder");
        std::fs::create_dir(&folder).unwrap();
        assert!(write(&folder, "new").is_err());
        assert!(std::fs::read_dir(&dir)
            .unwrap()
            .all(|entry| !entry.unwrap().file_name().to_string_lossy().ends_with(".new")));
    }

    #[test]
    fn a_mark_notices_what_a_modification_time_does_not() {
        let path = temp_paths().home.join("file");
        std::fs::write(&path, "body").unwrap();
        let mark = || Mark::of(&open(&path).unwrap().0).unwrap();
        let first = mark();
        assert_eq!(Mark::read(&first.to_string()), Some(first));
        assert_eq!(mark(), first, "reading changes nothing");
        assert_eq!(Mark::read("4 1700000000000000000"), None);
        assert_eq!(Mark::read(""), None);
        assert_eq!(Mark::read("4 5 6 x"), None);

        // Other bytes of the same length, with the time set back.
        let time = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, "bodx").unwrap();
        File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
        let second = mark();
        assert_eq!((second.size, second.modified), (first.size, first.modified));
        assert_ne!(second, first);
    }
}
