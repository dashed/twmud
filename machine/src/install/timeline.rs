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
    /// This folder is fresh at every launch. The game makes the complete
    /// original before boot and the supervisor checks for it at readiness.
    pub fn first(root: &Path) -> PathBuf {
        root.join("timeline").join("before")
    }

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
        let first = Self::first(root);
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

/// A recording starts another numbered part on every change of branch.
/// The Mac can share the prefix without duplicating its file blocks.
/// Each part stands alone, including after the previous part is parked.
pub struct Part {
    path: PathBuf,
    file: fs::File,
    pending: Option<PathBuf>,
}

/// A failed publication keeps its own number under the temporary
/// name. Only choose part numbers that the launcher can also read.
pub fn next_part(dir: &Path) -> io::Result<PathBuf> {
    for number in 2..=u32::MAX {
        let path = dir.join(format!("{number}.rec"));
        if !path.try_exists()? && !path.with_extension("pending").try_exists()? {
            return Ok(path);
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

impl Part {
    pub fn first(path: &Path) -> io::Result<Self> {
        let file = fs::File::create_new(path)?;
        Ok(Self {
            path: path.to_owned(),
            file,
            pending: None,
        })
    }

    pub fn open(&self) -> io::Result<fs::File> {
        fs::File::open(&self.path)
    }

    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Reconstruct only from a flushed boundary in an existing part.
    /// No new numbered part is visible before a successful exchange.
    pub fn prefix(&self, limit: u64) -> io::Result<Self> {
        #[cfg(not(target_os = "macos"))]
        use io::Read;
        use io::Seek;
        let dir = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let next = next_part(dir)?;
        let path = next.with_extension("pending");
        #[cfg(target_os = "macos")]
        let file = {
            clone_tree(&self.path, &path)?;
            match fs::OpenOptions::new().write(true).open(&path) {
                Ok(file) => file,
                Err(why) => {
                    let _ = super::remove(&path);
                    return Err(why);
                }
            }
        };
        #[cfg(not(target_os = "macos"))]
        let file = fs::File::create_new(&path)?;
        let mut candidate = Self {
            path,
            file,
            pending: Some(next),
        };
        #[cfg(not(target_os = "macos"))]
        io::copy(&mut self.open()?.take(limit), &mut candidate.file)?;
        if candidate.file.metadata()?.len() < limit {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        candidate.file.set_len(limit)?;
        candidate.file.seek(io::SeekFrom::Start(limit))?;
        candidate.file.sync_all()?;
        Ok(candidate)
    }

    /// Follow the game after the exchange even on a later flush error.
    /// Keep a failed publication under its temporary name for diagnosis.
    pub fn publish(&mut self) -> io::Result<()> {
        let next = self.pending.take().ok_or(io::ErrorKind::InvalidInput)?;
        fs::rename(&self.path, &next)?;
        self.path = next;
        super::flush_folder_of(&self.path)
    }

    pub fn parked(&mut self, at: u64, marker: crate::recording::host::Header) -> io::Result<()> {
        if self.file.metadata()?.len() != at {
            return Err(io::ErrorKind::InvalidData.into());
        }
        marker.write(&mut self.file)?;
        self.file.sync_all()
    }
}

impl io::Write for Part {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if self.pending.is_some() {
            let _ = super::remove(&self.path);
        }
    }
}
