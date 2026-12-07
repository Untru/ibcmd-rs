//! Cooperatively checked source IO, including lower-level APIs that expose
//! only Read/Seek/Write rather than a StorageBuildError callback.

use ibcmd_core::storage::StorageBuildError;
use std::{
    cell::RefCell,
    io::{self, Read, Seek, SeekFrom, Write},
};

const CHECKED_CHUNK: usize = 8192;

pub(crate) struct IoCheck<'a> {
    callback: RefCell<&'a mut dyn FnMut() -> Result<(), StorageBuildError>>,
    failure: RefCell<Option<StorageBuildError>>,
}

impl<'a> IoCheck<'a> {
    pub(crate) fn new(callback: &'a mut dyn FnMut() -> Result<(), StorageBuildError>) -> Self {
        Self {
            callback: RefCell::new(callback),
            failure: RefCell::new(None),
        }
    }

    pub(crate) fn check(&self) -> Result<(), StorageBuildError> {
        (self.callback.borrow_mut())()
    }

    /// Avoid Err(Interrupted): read_exact/write_all would retry it. The
    /// enclosing adapter recovers the exact typed failure once IO returns.
    fn io_check(&self) -> io::Result<()> {
        if self.failure.borrow().is_some() {
            return Err(io::Error::other("CF source check failed"));
        }
        if let Err(error) = self.check() {
            *self.failure.borrow_mut() = Some(error);
            return Err(io::Error::other("CF source check failed"));
        }
        Ok(())
    }

    pub(crate) fn take_failure(&self) -> Option<StorageBuildError> {
        self.failure.borrow_mut().take()
    }

    pub(crate) fn wrap<T>(&self, inner: T) -> CheckedIo<'_, 'a, T> {
        CheckedIo {
            inner,
            checkpoint: self,
        }
    }
}

pub(crate) struct CheckedIo<'scope, 'check, T> {
    inner: T,
    checkpoint: &'scope IoCheck<'check>,
}

impl<T: Read> Read for CheckedIo<'_, '_, T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.checkpoint.io_check()?;
        let length = buf.len().min(CHECKED_CHUNK);
        self.inner.read(&mut buf[..length])
    }
}

impl<T: Seek> Seek for CheckedIo<'_, '_, T> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.checkpoint.io_check()?;
        self.inner.seek(pos)
    }
}

impl<T: Write> Write for CheckedIo<'_, '_, T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.checkpoint.io_check()?;
        self.inner.write(&buf[..buf.len().min(CHECKED_CHUNK)])
    }
    fn flush(&mut self) -> io::Result<()> {
        self.checkpoint.io_check()?;
        self.inner.flush()
    }
}
