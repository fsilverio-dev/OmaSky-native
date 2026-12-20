//! A private compositor-session execution lease and Stop/dispatch gate.
//! Linux flock ownership is inherited by bounded helpers, so a crashed CLI
//! cannot release single-flight protection while an issued helper is alive.
use crate::runtime::Result;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
    fn geteuid() -> u32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn signal(signum: i32, handler: usize) -> usize;
}

const LOCK_EX_NB: i32 = 2 | 4;
const O_NOFOLLOW: i32 = 0x20000;
const O_NONBLOCK: i32 = 0x800;
const F_SETFD: i32 = 2;
const POLL: Duration = Duration::from_millis(10);
const GATE_LIMIT: Duration = Duration::from_secs(1);

/// Called once by the standalone CLI before any child can be spawned.
/// Linux may inherit SIGCHLD=SIG_IGN across exec, which auto-reaps children
/// and makes numeric process group IDs unsafe. Retain normal wait semantics
/// in this dedicated process; no desktop or other process signal handlers change.
pub fn prepare_supervision() -> Result<()> {
    const SIGCHLD: i32 = 17;
    const SIG_DFL: usize = 0;
    // SAFETY: set the disposition of this process's SIGCHLD to SIG_DFL.
    if unsafe { signal(SIGCHLD, SIG_DFL) } == usize::MAX {
        Err("cannot establish child supervision")
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Phase {
    Idle,
    Planning,
    Committed,
    Verifying,
    StopBefore,
    StopAfter,
    Stopped,
    Interrupted,
    NoAction,
    Verified,
    Failed,
    Unverified,
}

impl Phase {
    const ALL: [Self; 12] = [
        Self::Idle,
        Self::Planning,
        Self::Committed,
        Self::Verifying,
        Self::StopBefore,
        Self::StopAfter,
        Self::Stopped,
        Self::Interrupted,
        Self::NoAction,
        Self::Verified,
        Self::Failed,
        Self::Unverified,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Planning => "planning",
            Self::Committed => "dispatch-committed",
            Self::Verifying => "verifying",
            Self::StopBefore => "stop-requested-before-dispatch",
            Self::StopAfter => "stop-requested-after-commit",
            Self::Stopped => "stopped-before-dispatch",
            Self::Interrupted => "interrupted-before-dispatch",
            Self::NoAction => "complete-without-dispatch",
            Self::Verified => "verified",
            Self::Failed => "failed-before-dispatch",
            Self::Unverified => "potentially-delivered-unverified",
        }
    }

    fn stale(self) -> Self {
        match self {
            Self::Planning => Self::Interrupted,
            Self::StopBefore => Self::Stopped,
            Self::Committed | Self::Verifying | Self::StopAfter => Self::Unverified,
            other => other,
        }
    }
}

fn private_metadata(metadata: &fs::Metadata, directory: bool) -> bool {
    // SAFETY: geteuid has no arguments or memory access.
    let uid = unsafe { geteuid() };
    metadata.uid() == uid
        && if directory {
            metadata.is_dir() && metadata.mode() & 0o777 == 0o700
        } else {
            metadata.is_file() && metadata.mode() & 0o777 == 0o600 && metadata.nlink() == 1
        }
}

fn private_dir(path: &Path) -> Result<()> {
    let metadata =
        fs::symlink_metadata(path).map_err(|_| "private runtime directory unavailable")?;
    if !private_metadata(&metadata, true) {
        return Err("unsafe runtime directory ownership or permissions");
    }
    Ok(())
}

fn open_lock(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
        .open(path)
        .map_err(|_| "cannot open execution lock")?;
    if !private_metadata(
        &file
            .metadata()
            .map_err(|_| "cannot inspect execution lock")?,
        false,
    ) {
        return Err("unsafe execution lock ownership or permissions");
    }
    Ok(file)
}

fn try_lock(file: &File) -> Result<bool> {
    // SAFETY: file is live and the operation is a nonblocking exclusive flock.
    if unsafe { flock(file.as_raw_fd(), LOCK_EX_NB) } == 0 {
        Ok(true)
    } else if io::Error::last_os_error().kind() == io::ErrorKind::WouldBlock {
        Ok(false)
    } else {
        Err("execution lock failed")
    }
}

struct Session {
    dir: PathBuf,
}

impl Session {
    fn open() -> Result<Self> {
        let root = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or("private XDG_RUNTIME_DIR is required")?;
        private_dir(&root)?;
        let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
            .map_err(|_| "Hyprland session identity is required")?;
        if signature.is_empty()
            || signature.len() > 180
            || !signature
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        {
            return Err("invalid Hyprland session identity");
        }
        let dir = root.join(format!("omasky-{signature}"));
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("cannot create private execution directory"),
        }
        private_dir(&dir)?;
        Ok(Self { dir })
    }

    fn gate(&self) -> Result<File> {
        let file = open_lock(&self.dir.join("gate.lock"))?;
        let deadline = Instant::now() + GATE_LIMIT;
        while !try_lock(&file)? {
            if Instant::now() >= deadline {
                return Err("execution control busy; Stop was not acknowledged");
            }
            std::thread::sleep(POLL);
        }
        Ok(file)
    }

    fn owner(&self) -> Result<File> {
        open_lock(&self.dir.join("owner.lock"))
    }

    // All phase reads/writes occur under the gate. No PID, target, command
    // argument, title, or desktop data is stored here.
    fn read(&self, active: bool) -> Result<Phase> {
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW | O_NONBLOCK)
            .open(self.dir.join("state"))
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound && !active => {
                return Ok(Phase::Idle);
            }
            Err(_) => return Err("execution state missing or unreadable"),
        };
        if !private_metadata(
            &file
                .metadata()
                .map_err(|_| "cannot inspect execution state")?,
            false,
        ) {
            return Err("unsafe execution state ownership or permissions");
        }
        let mut text = String::new();
        file.take(128)
            .read_to_string(&mut text)
            .map_err(|_| "malformed execution state")?;
        Phase::ALL
            .into_iter()
            .find(|phase| text == format!("v1 {}\n", phase.name()))
            .ok_or("malformed execution state")
    }

    fn write(&self, phase: Phase) -> Result<()> {
        let temp = self.dir.join("state.tmp");
        // A prior process can die before rename. Only this private temporary
        // filename is removed, under the gate, never a lock inode.
        match fs::remove_file(&temp) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err("cannot clear temporary execution state"),
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(O_NOFOLLOW | O_NONBLOCK)
            .open(&temp)
            .map_err(|_| "cannot write execution state")?;
        writeln!(file, "v1 {}", phase.name()).map_err(|_| "cannot write execution state")?;
        fs::rename(temp, self.dir.join("state")).map_err(|_| "cannot publish execution state")
    }

    fn observed(&self) -> Result<(Phase, bool)> {
        let owner = self.owner()?;
        let active = !try_lock(&owner)?;
        let phase = self.read(active)?;
        if active {
            return Ok((phase, true));
        }
        let recovered = phase.stale();
        if recovered != phase {
            self.write(recovered)?;
        }
        Ok((recovered, false))
    }
}

pub fn status() -> Result<()> {
    let session = Session::open()?;
    let gate = session.gate()?;
    let (phase, active) = session.observed()?;
    drop(gate);
    println!("Execution: {}", phase.name());
    println!(
        "Single-flight: {}",
        if active { "held" } else { "available" }
    );
    Ok(())
}

pub fn stop() -> Result<()> {
    let session = Session::open()?;
    let gate = session.gate()?;
    let (phase, active) = session.observed()?;
    let message = match (active, phase) {
        (true, Phase::Planning | Phase::StopBefore) => {
            session.write(Phase::StopBefore)?;
            "Stop acknowledged before dispatch; no dispatch may start for this action.".to_owned()
        }
        (true, Phase::Committed | Phase::Verifying | Phase::StopAfter) => {
            session.write(Phase::StopAfter)?;
            "Stop acknowledged after dispatch commitment; action may have been delivered."
                .to_owned()
        }
        _ => format!("No cancellable action; execution: {}", phase.name()),
    };
    drop(gate);
    println!("{message}");
    Ok(())
}

pub struct Execution {
    session: Session,
    // Never unlock explicitly: inherited copies must retain the lease until
    // their bounded command exits, even if this process has crashed.
    ownership: File,
}

impl Execution {
    pub fn run<T>(operation: impl FnOnce(&Self) -> Result<T>) -> Result<T> {
        let session = Session::open()?;
        let gate = open_lock(&session.dir.join("gate.lock"))?;
        if !try_lock(&gate)? {
            return Err("another OmaSky action or control operation is active; no action queued");
        }
        let ownership = session.owner()?;
        if !try_lock(&ownership)? {
            return Err("another OmaSky action is active; no action queued");
        }
        // Malformed state is a concrete failure, not an authorization to reset.
        let previous = session.read(false)?;
        session.write(Phase::Planning)?;
        drop(gate);
        if previous != previous.stale() && previous.stale() == Phase::Unverified {
            eprintln!(
                "Previous action may have been delivered before its owner exited; this is a fresh request."
            );
        }
        let execution = Self { session, ownership };
        let result = operation(&execution);
        execution.finish(result)
    }

    fn allowed(phase: Phase) -> Result<()> {
        match phase {
            Phase::Planning | Phase::Committed | Phase::Verifying => Ok(()),
            Phase::StopBefore => Err("stopped before dispatch"),
            Phase::StopAfter => Err("stopped after dispatch commitment; outcome unverified"),
            _ => Err("invalid execution phase"),
        }
    }

    pub(crate) fn checkpoint(&self) -> Result<()> {
        let _gate = self.session.gate()?;
        Self::allowed(self.session.read(true)?)
    }

    pub(crate) fn spawn(&self, command: &mut Command, commit: bool) -> Result<Child> {
        let _gate = self.session.gate()?;
        let phase = self.session.read(true)?;
        Self::allowed(phase)?;
        if commit {
            if phase != Phase::Planning {
                return Err("dispatch already committed; refusing second dispatch");
            }
            // Persist commitment before spawn. A crash at either side of spawn
            // is conservatively uncertain. Stop cannot interleave with spawn.
            self.session.write(Phase::Committed)?;
        }
        let fd = self.ownership.as_raw_fd();
        // SAFETY: pre_exec only calls async-signal-safe fcntl on the inherited
        // ownership descriptor. The parent retains CLOEXEC on its own copy.
        unsafe {
            command.pre_exec(move || {
                if fcntl(fd, F_SETFD, 0) == -1 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
        command.spawn().map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                "GNU timeout helper unavailable"
            } else {
                "cannot start bounded helper"
            }
        })
    }

    pub(crate) fn verifying(&self) -> Result<()> {
        let _gate = self.session.gate()?;
        let phase = self.session.read(true)?;
        Self::allowed(phase)?;
        if phase != Phase::Committed {
            return Err("dispatch commitment missing");
        }
        self.session.write(Phase::Verifying)
    }

    // Publication is a second side-effect boundary within an already
    // committed capture. Stop and the atomic publication syscall share the
    // gate. Callers must finish all preparation before entering this closure.
    pub(crate) fn publish(&self, operation: impl FnOnce() -> Result<()>) -> Result<()> {
        let _gate = self.session.gate()?;
        let phase = self.session.read(true)?;
        Self::allowed(phase)?;
        if phase != Phase::Verifying {
            return Err("publication requires verified capture preparation");
        }
        operation()
    }

    fn finish<T>(&self, result: Result<T>) -> Result<T> {
        let _gate = self.session.gate()?;
        let phase = self.session.read(true)?;
        let terminal = match (phase, result.is_ok()) {
            (Phase::Planning, true) => Phase::NoAction,
            (Phase::Planning, false) => Phase::Failed,
            (Phase::StopBefore, _) => Phase::Stopped,
            (Phase::Verifying | Phase::StopAfter, true) => Phase::Verified,
            (Phase::Committed | Phase::Verifying | Phase::StopAfter, _) => Phase::Unverified,
            _ => return Err("invalid execution completion state; inspect status"),
        };
        self.session.write(terminal)?;
        match terminal {
            Phase::Stopped => Err("stopped before dispatch"),
            Phase::Unverified => {
                Err("potentially delivered; action outcome unverified; no retry was attempted")
            }
            _ => result,
        }
    }
}
