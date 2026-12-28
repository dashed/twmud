//! The supervisor has locked this game and made an empty timeline.
//! A branch always starts with the same files, before the first boot.
//! The live directory and every abandoned present stay outside timeline.

use std::path::{Path, PathBuf};
use std::{fs, io};

/// On the Mac the archive and each reconstruction can share unchanged blocks.
#[cfg(target_os = "macos")]
pub fn clone_tree(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let name =
        |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (source, target) = (name(from)?, name(to)?);
    // SAFETY: both are valid C strings for the length of the call.
    match unsafe { libc::clonefile(source.as_ptr(), target.as_ptr(), 0) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Also exercise the full game on generated, ordinary files in Linux CI.
#[cfg(not(target_os = "macos"))]
pub fn clone_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    let result = copy_files(from, to);
    if result.is_err() {
        let _ = fs::remove_dir_all(to);
    }
    result
}

#[cfg(not(target_os = "macos"))]
fn copy_files(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            clone_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        } else {
            return Err(io::ErrorKind::Unsupported.into());
        }
    }
    Ok(())
}

/// A name can be reused. Like owns_lib in the original recorder,
/// compare the device and inode. Keeping the directory open keeps
/// its number from being reused for another directory.
#[derive(Clone)]
pub struct Folder(std::rc::Rc<fs::File>);

impl Folder {
    pub fn hold(path: &Path) -> io::Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        Ok(Self(std::rc::Rc::new(file)))
    }

    pub fn check(&self, path: &Path) -> io::Result<()> {
        let found = fs::symlink_metadata(path)?;
        if !found.is_dir() || super::inode(&found) != super::inode(&self.0.metadata()?) {
            return Err(io::Error::other("the game folder has changed"));
        }
        Ok(())
    }
}

pub struct Origin {
    original: Folder,
    first: PathBuf,
    kept: PathBuf,
}

impl Origin {
    pub fn capture(current: &Path) -> io::Result<Self> {
        let root = current.parent().ok_or(io::ErrorKind::InvalidInput)?;
        if current != root.join("lib") {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let history = root.join("timeline");
        let kept = root.join("rewound");
        for folder in [current, &history, &kept] {
            if !fs::symlink_metadata(folder)?.is_dir() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
        }
        super::ready(current)?;
        let first = history.join("before");
        clone_tree(current, &first)?;
        let original = Folder::hold(&first)?;
        Ok(Self {
            original,
            first,
            kept,
        })
    }

    pub fn prepare(&self) -> io::Result<Candidate> {
        let replay = self.first.with_file_name("replaying");
        self.original.check(&self.first)?;
        clone_tree(&self.first, &replay)?;
        let folder = Folder::hold(&replay)?;
        Ok(Candidate {
            folder,
            replay,
            kept: self.kept.clone(),
            pending: true,
        })
    }
}

/// Never construct this from a caller-selected directory. It only owns
/// work in progress, even after a successful publication or a failed flush.
pub struct Candidate {
    folder: Folder,
    replay: PathBuf,
    kept: PathBuf,
    pending: bool,
}

impl Candidate {
    pub fn folder(&self) -> Folder {
        self.folder.clone()
    }

    pub fn path(&self) -> &Path {
        &self.replay
    }

    pub fn shelve(mut self, expected: &Path, stamp: u64) -> io::Result<PathBuf> {
        if self.replay != expected {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.folder.check(&self.replay)?;
        let to = next_name(&self.kept, stamp)?;
        fs::rename(&self.replay, &to)?;
        self.pending = false;
        Ok(to)
    }
}

impl Drop for Candidate {
    fn drop(&mut self) {
        if self.pending && self.folder.check(&self.replay).is_ok() {
            let _ = fs::remove_dir_all(&self.replay);
        }
    }
}

/// The runner and the standalone server use the same names under rewound.
pub fn next_name(kept: &Path, stamp: u64) -> io::Result<PathBuf> {
    let mut name = stamp.to_string();
    loop {
        let path = kept.join(&name);
        match fs::symlink_metadata(&path) {
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(path),
            Err(why) => return Err(why),
            Ok(_) => name.push_str(".again"),
        }
    }
}
