//! Descriptor-relative file publication. No symlink traversal or named staging
//! file: a crash before the link closes the unnamed temporary inode.
use crate::runtime::Result;
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

unsafe extern "C" {
    fn openat(dirfd: i32, path: *const std::ffi::c_char, flags: i32, ...) -> i32;
    fn linkat(
        oldfd: i32,
        old: *const std::ffi::c_char,
        newfd: i32,
        new: *const std::ffi::c_char,
        flags: i32,
    ) -> i32;
}

// Linux flag values on the supported Omarchy/Arch platform.
const O_DIRECTORY: i32 = 0x10000;
const O_NOFOLLOW: i32 = 0x20000;
const O_CLOEXEC: i32 = 0x80000;
const O_PATH: i32 = 0x200000;
const O_TMPFILE: i32 = 0x410000;
const O_WRONLY: i32 = 1;
const AT_FDCWD: i32 = -100;
const AT_SYMLINK_FOLLOW: i32 = 0x400;

fn open_relative(dir: &File, name: &CString, flags: i32, mode: u32) -> io::Result<File> {
    // SAFETY: the directory descriptor and NUL-terminated name are live.
    let fd = unsafe { openat(dir.as_raw_fd(), name.as_ptr(), flags | O_CLOEXEC, mode) };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: openat returned a newly owned file descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    }
}

pub(super) struct Destination {
    path: PathBuf,
    parent: File,
    identity: (u64, u64),
    filename: CString,
}

impl Destination {
    pub(super) fn inspect(path: &Path) -> Result<Self> {
        // Use a strict absolute pathname. No normalization of dot components
        // or trailing slashes that might change the user's requested target.
        let bytes = path.as_os_str().as_bytes();
        if !path.is_absolute()
            || bytes.ends_with(b"/")
            || bytes
                .split(|byte| *byte == b'/')
                .skip(1)
                .any(|part| part.is_empty() || part == b"." || part == b"..")
            || path.extension().is_none_or(|extension| extension != "png")
        {
            return Err("destination must be an explicit absolute path to a new .png file");
        }
        let filename = CString::new(
            path.file_name()
                .ok_or("missing destination filename")?
                .as_bytes(),
        )
        .map_err(|_| "invalid destination filename")?;
        let mut parent = OpenOptions::new()
            .read(true)
            .custom_flags(O_DIRECTORY | O_NOFOLLOW)
            .open("/")
            .map_err(|_| "cannot open destination root")?;
        for component in path
            .parent()
            .ok_or("missing destination parent")?
            .components()
        {
            match component {
                Component::RootDir => {}
                Component::Normal(name) => {
                    let name = CString::new(name.as_bytes())
                        .map_err(|_| "invalid destination directory")?;
                    parent = open_relative(&parent, &name, O_DIRECTORY | O_NOFOLLOW, 0)
                        .map_err(|_| "destination directory unavailable or symlinked")?;
                }
                _ => return Err("invalid destination directory"),
            }
        }
        let metadata = parent
            .metadata()
            .map_err(|_| "cannot inspect destination directory")?;
        let destination = Self {
            path: path.to_owned(),
            parent,
            identity: (metadata.dev(), metadata.ino()),
            filename,
        };
        destination.absent()?;
        Ok(destination)
    }

    fn absent(&self) -> Result<()> {
        // O_PATH|O_NOFOLLOW recognizes dangling symlinks as existing entries.
        match open_relative(&self.parent, &self.filename, O_PATH | O_NOFOLLOW, 0) {
            Ok(_) => Err("destination already exists; refusing overwrite"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("cannot establish destination absence"),
        }
    }

    pub(super) fn same_parent(&self, other: &Self) -> bool {
        self.identity == other.identity
    }

    pub(super) fn revalidate(&self) -> Result<()> {
        let fresh = Self::inspect(&self.path)?;
        if !self.same_parent(&fresh) {
            return Err("destination directory changed");
        }
        Ok(())
    }

    pub(super) fn stage(&self, bytes: &[u8]) -> Result<File> {
        let mut file = open_relative(
            &self.parent,
            &CString::new(".").unwrap(),
            O_TMPFILE | O_WRONLY,
            0o600,
        )
        .map_err(|_| "cannot create private unnamed destination file")?;
        let metadata = file
            .metadata()
            .map_err(|_| "cannot inspect private temporary file")?;
        if !metadata.is_file() || metadata.nlink() != 0 || metadata.mode() & 0o777 != 0o600 {
            return Err("unsafe temporary file");
        }
        file.write_all(bytes)
            .map_err(|_| "cannot write complete temporary PNG")?;
        file.sync_all().map_err(|_| "cannot flush temporary PNG")?;
        Ok(file)
    }

    pub(super) fn publish(&self, file: &File) -> Result<()> {
        self.revalidate()?;
        // Link the owned unnamed inode via procfs. Unlike AT_EMPTY_PATH,
        // this does not require CAP_DAC_READ_SEARCH. The destination is a
        // single component relative to the pinned directory descriptor.
        let source = CString::new(format!("/proc/self/fd/{}", file.as_raw_fd())).unwrap();
        // SAFETY: both descriptors and path strings remain live; linkat fails
        // atomically if the destination name exists (including a symlink).
        let result = unsafe {
            linkat(
                AT_FDCWD,
                source.as_ptr(),
                self.parent.as_raw_fd(),
                self.filename.as_ptr(),
                AT_SYMLINK_FOLLOW,
            )
        };
        if result != 0 {
            return Err("atomic screenshot publication failed; no overwrite attempted");
        }
        Ok(())
    }
}
