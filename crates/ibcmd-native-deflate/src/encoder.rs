use std::ffi::{c_int, c_uint, c_void};
use std::io;
use std::ptr::null_mut;

use libz_sys::{
    Z_DEFAULT_STRATEGY, Z_DEFLATED, Z_FINISH, Z_NO_FLUSH, Z_OK, Z_STREAM_END, deflate, deflateEnd,
    deflateInit2_, z_stream, zlibVersion,
};

const VERSION: &std::ffi::CStr = c"1.3.1";
const LEVEL: c_int = 6;
const RAW_WINDOW_BITS: c_int = -15;
const MEMORY_LEVEL: c_int = 9;
const OUTPUT_CHUNK: usize = 64 * 1024;

/// Writes one raw stream using the native configuration writer's settings.
pub fn encode(input: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder = Encoder::new()?;
    let mut output = Vec::new();
    let mut buffer = vec![0_u8; OUTPUT_CHUNK];
    let mut remaining = input;
    loop {
        // The zlib ABI uses 32-bit lengths even on a 64-bit target.
        let length = remaining.len().min(c_uint::MAX as usize);
        let (chunk, tail) = remaining.split_at(length);
        let flush = if tail.is_empty() {
            Z_FINISH
        } else {
            Z_NO_FLUSH
        };
        let stream = &mut *encoder.0;
        stream.next_in = chunk.as_ptr().cast_mut();
        stream.avail_in = length as c_uint;
        loop {
            stream.next_out = buffer.as_mut_ptr();
            stream.avail_out = OUTPUT_CHUNK as c_uint;
            // SAFETY: the initialized stream has a stable address. The input
            // slice and writable output buffer cover both declared lengths.
            // deflate only reads next_in, despite the mutable ABI pointer.
            let status = unsafe { deflate(stream, flush) };
            output.extend_from_slice(&buffer[..OUTPUT_CHUNK - stream.avail_out as usize]);
            match status {
                Z_STREAM_END => return Ok(output),
                Z_OK if flush == Z_NO_FLUSH && stream.avail_in == 0 => break,
                Z_OK => {}
                _ => return Err(zlib_error("deflate", status)),
            }
        }
        remaining = tail;
    }
}

// The C state stores the stream's address, so it remains on the heap until
// deflateEnd releases it. This type owns only successfully initialized streams.
struct Encoder(Box<z_stream>);

impl Encoder {
    fn new() -> io::Result<Self> {
        // SAFETY: zlibVersion returns a process-lifetime NUL-terminated string.
        let linked = unsafe { std::ffi::CStr::from_ptr(zlibVersion()) };
        if linked != VERSION {
            return Err(io::Error::other(format!(
                "native DEFLATE needs zlib {}, linked {}",
                VERSION.to_string_lossy(),
                linked.to_string_lossy(),
            )));
        }
        let mut stream = Box::new(z_stream {
            next_in: null_mut(),
            avail_in: 0,
            total_in: 0,
            next_out: null_mut(),
            avail_out: 0,
            total_out: 0,
            msg: null_mut(),
            state: null_mut(),
            zalloc: allocate,
            zfree: release,
            opaque: null_mut(),
            data_type: 0,
            adler: 0,
            reserved: 0,
        });
        // SAFETY: stream has zlib's C layout and a valid allocator pair. The
        // version, size and settings match the statically linked implementation.
        let status = unsafe {
            deflateInit2_(
                &mut *stream,
                LEVEL,
                Z_DEFLATED,
                RAW_WINDOW_BITS,
                MEMORY_LEVEL,
                Z_DEFAULT_STRATEGY,
                VERSION.as_ptr(),
                std::mem::size_of::<z_stream>() as c_int,
            )
        };
        if status != Z_OK {
            return Err(zlib_error("deflateInit2", status));
        }
        Ok(Self(stream))
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: this is the same successfully initialized stream and drop
        // runs once. deflateEnd only releases its state, not the I/O buffers.
        unsafe { deflateEnd(&mut *self.0) };
    }
}

unsafe extern "C" fn allocate(_: *mut c_void, items: c_uint, size: c_uint) -> *mut c_void {
    // SAFETY: calloc owns the size check and this callback transfers the
    // resulting allocation to zlib until it calls release.
    unsafe { libc::calloc(items as usize, size as usize) }
}

unsafe extern "C" fn release(_: *mut c_void, address: *mut c_void) {
    // SAFETY: zlib supplies only allocations returned by allocate or null.
    unsafe { libc::free(address) };
}

fn zlib_error(operation: &str, status: c_int) -> io::Error {
    io::Error::other(format!("zlib {operation} returned {status}"))
}
