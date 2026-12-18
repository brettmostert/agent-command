//! Cross-platform `AF_UNIX` stream wrapper (POSIX `UnixStream` + Windows `AF_UNIX`).

use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::path::Path;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::net::UnixStream as InnerStream;

#[cfg(windows)]
use uds_windows::UnixStream as InnerStream;

/// A connected local `AF_UNIX` stream socket.
#[derive(Debug)]
pub struct LocalStream {
    inner: InnerStream,
}

impl LocalStream {
    /// Connects to a local `AF_UNIX` socket path.
    pub fn connect(path: &Path) -> io::Result<Self> {
        let inner = InnerStream::connect(path)?;
        Ok(Self { inner })
    }

    pub fn set_read_timeout(&self, dur: Option<Duration>) -> io::Result<()> {
        self.inner.set_read_timeout(dur)
    }

    pub fn set_write_timeout(&self, dur: Option<Duration>) -> io::Result<()> {
        self.inner.set_write_timeout(dur)
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            inner: self.inner.try_clone()?,
        })
    }

    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        self.inner.shutdown(how)
    }
}

impl Read for LocalStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Write for LocalStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
