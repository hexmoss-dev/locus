use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::path::Path;

/// Minimum spare buffer offered to each `read(2)` call so Linux `seq_file` entries can
/// deliver a full page per call.
const READ_CHUNK: usize = 4096;

/// Upper bound on a single /proc or /sys text file, preventing unbounded allocation.
pub(super) const MAX_READ_BYTES: usize = 16 * 1024 * 1024;

/// Reads a file of /proc or /sys to EOF without asking for its size, which virtual files
/// report as zero.
#[expect(
    unsafe_code,
    reason = "fills string buffer directly and validates UTF-8 before returning"
)]
pub(super) fn read_text(path: impl AsRef<Path>, into: &mut String) -> io::Result<()> {
    into.clear();
    let file = File::open(path)?;
    // SAFETY: the bytes are checked to be UTF-8 before this returns, and cleared if not.
    let bytes = unsafe { into.as_mut_vec() };
    let read = read_to_eof(file.as_fd(), bytes, MAX_READ_BYTES);
    if read.is_ok() && std::str::from_utf8(bytes).is_ok() {
        return Ok(());
    }
    bytes.clear();
    read.and(Err(io::ErrorKind::InvalidData.into()))
}

#[expect(
    unsafe_code,
    reason = "reads directly into spare capacity through libc::read"
)]
pub(super) fn read_to_eof(
    fd: BorrowedFd<'_>,
    bytes: &mut Vec<u8>,
    max_bytes: usize,
) -> io::Result<()> {
    loop {
        if bytes.len() > max_bytes {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "file exceeds maximum read size",
            ));
        }
        let remaining_with_sentinel = (max_bytes - bytes.len()).saturating_add(1);
        if bytes.capacity() - bytes.len() < READ_CHUNK {
            bytes
                .try_reserve(READ_CHUNK.min(remaining_with_sentinel))
                .map_err(|err| io::Error::new(io::ErrorKind::OutOfMemory, err))?;
        }
        let room = bytes.spare_capacity_mut();
        let limit = remaining_with_sentinel.min(room.len());
        // SAFETY: `fd` is open for this call and `read` writes at most `limit <= room.len()`
        // bytes into `room`.
        let count = unsafe { libc::read(fd.as_raw_fd(), room.as_mut_ptr().cast(), limit) };
        let Ok(count) = usize::try_from(count) else {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        };
        if count == 0 {
            return Ok(());
        }
        // SAFETY: `read` initialized `count` bytes past `bytes.len()`.
        unsafe { bytes.set_len(bytes.len() + count) };
    }
}

pub(super) fn push_u32(into: &mut String, mut value: u32) {
    let mut digits = [0u8; 10];
    let mut at = digits.len();
    loop {
        at -= 1;
        digits[at] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    for &byte in &digits[at..] {
        into.push(char::from(byte));
    }
}

pub(super) fn parse_pid(name: &[u8]) -> Option<u32> {
    if name.is_empty() {
        return None;
    }
    let mut value = 0u32;
    for &byte in name {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u32::from(byte - b'0'))?;
    }
    Some(value)
}

pub(super) fn set_proc_pid(path: &mut String, pid: u32) -> usize {
    path.clear();
    path.push_str("/proc/");
    push_u32(path, pid);
    path.push('/');
    path.len()
}

pub(super) fn proc_file<'a>(path: &'a mut String, prefix: usize, file: &str) -> &'a str {
    path.truncate(prefix);
    path.push_str(file);
    path
}

pub(super) fn proc_path<'a>(path: &'a mut String, pid: u32, file: &str) -> &'a str {
    let prefix = set_proc_pid(path, pid);
    proc_file(path, prefix, file)
}
