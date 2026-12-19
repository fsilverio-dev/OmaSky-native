//! Supervise only the process groups spawned for fixed, trusted helpers.
//! No raw compositor JSON is collected in Rust: query pipelines send it to jq.
use crate::{lifecycle::Execution, runtime::Result};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdout, Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
}

const F_GETFL: i32 = 3;
const F_SETFL: i32 = 4;
const O_NONBLOCK: i32 = 0x800;
const SIGKILL: i32 = 9;
const POLL: Duration = Duration::from_millis(10);
const OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

pub(crate) struct Helper {
    child: Child,
    status: Option<ExitStatus>,
}

impl Helper {
    pub(crate) fn spawn(
        command: &mut Command,
        execution: Option<&Execution>,
        commit: bool,
    ) -> Result<Self> {
        command.process_group(0).stdout(Stdio::piped());
        let child = match execution {
            Some(execution) => execution.spawn(command, commit),
            None if !commit => command.spawn().map_err(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    "GNU timeout helper unavailable"
                } else {
                    "cannot start bounded helper"
                }
            }),
            None => Err("dispatch requires an execution controller"),
        }?;
        Ok(Self {
            child,
            status: None,
        })
    }

    pub(crate) fn stdout(&mut self) -> Result<ChildStdout> {
        self.child
            .stdout
            .take()
            .ok_or("helper output pipe unavailable")
    }

    fn poll(&mut self) -> Result<Option<ExitStatus>> {
        if self.status.is_none() {
            self.status = self.child.try_wait().map_err(|_| "helper wait failed")?;
        }
        Ok(self.status)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // Check ownership immediately before signalling. An unexpected wait
        // error (including ECHILD) invalidates ownership certainty.
        if !matches!(self.poll(), Ok(None)) {
            return;
        }
        // SAFETY: the child was spawned as leader of its own group and has
        // not been reaped, so its PID cannot have been recycled. No PID is
        // read from IPC, environment, or a stale process record.
        unsafe {
            kill(-(self.child.id() as i32), SIGKILL);
        }
        let deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < deadline {
            if !matches!(self.child.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(POLL);
        }
    }
}

fn nonblocking(pipe: &ChildStdout) -> Result<()> {
    let fd = pipe.as_raw_fd();
    // SAFETY: pipe owns a live descriptor. fcntl changes only its read flags.
    let flags = unsafe { fcntl(fd, F_GETFL) };
    if flags == -1 || unsafe { fcntl(fd, F_SETFL, flags | O_NONBLOCK) } == -1 {
        return Err("cannot supervise helper output");
    }
    Ok(())
}

pub(crate) fn collect(
    mut helper: Helper,
    mut upstream: Option<Helper>,
    execution: Option<&Execution>,
    limit: Duration,
) -> Result<(Output, Option<ExitStatus>)> {
    let mut pipe = helper.stdout()?;
    nonblocking(&pipe)?;
    let deadline = Instant::now() + limit;
    let mut output = Vec::new();
    let mut buffer = [0_u8; 16384];
    let mut eof = false;
    loop {
        if let Some(execution) = execution {
            execution.checkpoint()?;
        }
        if !eof {
            match pipe.read(&mut buffer) {
                Ok(0) => eof = true,
                Ok(count) => {
                    if output.len() + count > OUTPUT_LIMIT {
                        return Err("helper output exceeded allowed size");
                    }
                    output.extend_from_slice(&buffer[..count]);
                }
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        || error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err("helper output read failed"),
            }
        }
        let status = helper.poll()?;
        let upstream_status = upstream.as_mut().map(Helper::poll).transpose()?.flatten();
        if let Some(status) = status {
            if eof && (upstream.is_none() || upstream_status.is_some()) {
                return Ok((
                    Output {
                        status,
                        stdout: output,
                        stderr: Vec::new(),
                    },
                    upstream_status,
                ));
            }
        }
        if Instant::now() >= deadline {
            return Err("bounded helper timed out");
        }
        std::thread::sleep(POLL);
    }
}
