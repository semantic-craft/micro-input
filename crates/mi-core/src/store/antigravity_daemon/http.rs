use super::*;
pub(in crate::store) fn build_antigravity_trajectories_request(
    port: u16,
    csrf: &CsrfToken,
    body_len: usize,
) -> String {
    let accept_encoding = if system_gzip::is_available() {
        "Accept-Encoding: gzip\r\n"
    } else {
        ""
    };
    format!(
        "POST /exa.language_server_pb.LanguageServerService/GetAllCascadeTrajectories HTTP/1.0\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Content-Type: application/json\r\n\
         {accept_encoding}\
         Connect-Protocol-Version: 1\r\n\
         x-codeium-csrf-token: {}\r\n\
         Connection: close\r\n\
         Content-Length: {body_len}\r\n\r\n",
        csrf.as_str()
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HttpContentEncoding {
    Identity,
    Gzip,
}

fn trim_ascii_ows(mut bytes: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = bytes.split_first() {
        if matches!(first, b' ' | b'\t') {
            bytes = rest;
        } else {
            break;
        }
    }
    while let Some((&last, rest)) = bytes.split_last() {
        if matches!(last, b' ' | b'\t') {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn split_antigravity_http_200(raw_resp: &[u8]) -> Option<(&[u8], &[u8])> {
    let sep = b"\r\n\r\n";
    let header_end = raw_resp.windows(sep.len()).position(|w| w == sep)?;
    let headers = &raw_resp[..header_end];
    let status_line = headers
        .windows(2)
        .position(|w| w == b"\r\n")
        .map(|pos| &headers[..pos])
        .unwrap_or(headers);
    let is_ok = status_line == b"HTTP/1.1 200"
        || status_line.starts_with(b"HTTP/1.1 200 ")
        || status_line == b"HTTP/1.0 200"
        || status_line.starts_with(b"HTTP/1.0 200 ");
    if !is_ok {
        return None;
    }
    Some((headers, &raw_resp[header_end + sep.len()..]))
}

fn parse_http_content_encoding(headers: &[u8]) -> Option<HttpContentEncoding> {
    let mut encoding = HttpContentEncoding::Identity;
    let mut saw_gzip = false;
    let mut lines = headers.split(|&b| b == b'\n');
    let _status_line = lines.next()?;
    for raw_line in lines {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        let Some(colon) = line.iter().position(|&b| b == b':') else {
            continue;
        };
        let name = &line[..colon];
        let value = &line[colon + 1..];
        if name.eq_ignore_ascii_case(b"transfer-encoding") {
            let unsupported = value.split(|&b| b == b',').any(|raw_token| {
                let token = trim_ascii_ows(raw_token);
                !token.is_empty() && !token.eq_ignore_ascii_case(b"identity")
            });
            if unsupported {
                return None;
            }
            continue;
        }
        if !name.eq_ignore_ascii_case(b"content-encoding") {
            continue;
        }
        for raw_token in value.split(|&b| b == b',') {
            let token = trim_ascii_ows(raw_token);
            if token.is_empty() || token.eq_ignore_ascii_case(b"identity") {
                continue;
            }
            if token.eq_ignore_ascii_case(b"gzip") || token.eq_ignore_ascii_case(b"x-gzip") {
                if saw_gzip {
                    // Reject duplicate/stacked gzip encodings fail-closed.
                    return None;
                }
                saw_gzip = true;
                encoding = HttpContentEncoding::Gzip;
            } else {
                return None;
            }
        }
    }
    Some(encoding)
}

#[cfg(target_os = "macos")]
pub(super) mod system_gzip {
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
    use std::sync::OnceLock;

    const Z_NO_FLUSH: c_int = 0;
    const Z_OK: c_int = 0;
    const Z_STREAM_END: c_int = 1;
    const Z_BUF_ERROR: c_int = -5;
    /// 15-bit window + 16 enforces an RFC 1952 gzip wrapper (rejects zlib/raw deflate).
    const GZIP_WINDOW_BITS: c_int = 16 + 15;
    /// Verified against macOS system libz major ABI version '1' and `sizeof(ZStream)`.
    const ZLIB_VERSION: &[u8] = b"1.2.12\0";
    const INFLATE_CHUNK_BYTES: usize = 32 * 1024;
    // macOS <dlfcn.h>: RTLD_NOW (0x2) | RTLD_LOCAL (0x4)
    const RTLD_NOW_LOCAL: c_int = 0x2 | 0x4;
    const LIBZ_DYLIB_PATH: &[u8] = b"/usr/lib/libz.1.dylib\0";

    #[repr(C)]
    struct ZStream {
        next_in: *const u8,
        avail_in: c_uint,
        total_in: c_ulong,
        next_out: *mut u8,
        avail_out: c_uint,
        total_out: c_ulong,
        msg: *const c_char,
        state: *mut c_void,
        zalloc: *const c_void,
        zfree: *const c_void,
        opaque: *mut c_void,
        data_type: c_int,
        adler: c_ulong,
        reserved: c_ulong,
    }

    type InflateInit2Fn = unsafe extern "C" fn(*mut ZStream, c_int, *const c_char, c_int) -> c_int;
    type InflateFn = unsafe extern "C" fn(*mut ZStream, c_int) -> c_int;
    type InflateResetFn = unsafe extern "C" fn(*mut ZStream) -> c_int;
    type InflateEndFn = unsafe extern "C" fn(*mut ZStream) -> c_int;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    struct LibzApi {
        inflate_init2: InflateInit2Fn,
        inflate: InflateFn,
        inflate_reset: InflateResetFn,
        inflate_end: InflateEndFn,
    }

    // Load Apple's system libz from the dyld shared cache at runtime so `libmi_ffi.a`
    // links cleanly into SwiftPM targets without requiring extra Package.swift flags
    // or additional Rust crate dependencies.
    fn libz_api() -> Option<&'static LibzApi> {
        static LIBZ: OnceLock<Option<LibzApi>> = OnceLock::new();
        LIBZ.get_or_init(|| unsafe {
            let handle = dlopen(LIBZ_DYLIB_PATH.as_ptr().cast::<c_char>(), RTLD_NOW_LOCAL);
            if handle.is_null() {
                return None;
            }
            let init_sym = dlsym(handle, b"inflateInit2_\0".as_ptr().cast::<c_char>());
            let inflate_sym = dlsym(handle, b"inflate\0".as_ptr().cast::<c_char>());
            let reset_sym = dlsym(handle, b"inflateReset\0".as_ptr().cast::<c_char>());
            let end_sym = dlsym(handle, b"inflateEnd\0".as_ptr().cast::<c_char>());
            if init_sym.is_null()
                || inflate_sym.is_null()
                || reset_sym.is_null()
                || end_sym.is_null()
            {
                let _ = dlclose(handle);
                return None;
            }
            // Keep `handle` loaded for the lifetime of the process so function pointers
            // in `LIBZ` remain valid forever.
            Some(LibzApi {
                inflate_init2: std::mem::transmute::<*mut c_void, InflateInit2Fn>(init_sym),
                inflate: std::mem::transmute::<*mut c_void, InflateFn>(inflate_sym),
                inflate_reset: std::mem::transmute::<*mut c_void, InflateResetFn>(reset_sym),
                inflate_end: std::mem::transmute::<*mut c_void, InflateEndFn>(end_sym),
            })
        })
        .as_ref()
    }

    pub(in crate::store::antigravity_daemon) fn is_available() -> bool {
        libz_api().is_some()
    }

    struct InflateGuard {
        api: &'static LibzApi,
        // Heap-allocated so `ZStream` never moves after `inflateInit2_` initializes
        // libz internal state (which may hold back-pointers to the stream address).
        stream: Box<ZStream>,
    }

    impl InflateGuard {
        fn new_gzip() -> Option<Self> {
            let api = libz_api()?;
            // SAFETY: ZStream is a C POD struct; zeroing instructs libz to use default allocators.
            let mut stream: Box<ZStream> = Box::new(unsafe { std::mem::zeroed() });
            let rc = unsafe {
                (api.inflate_init2)(
                    &mut *stream,
                    GZIP_WINDOW_BITS,
                    ZLIB_VERSION.as_ptr().cast::<c_char>(),
                    std::mem::size_of::<ZStream>() as c_int,
                )
            };
            if rc != Z_OK {
                return None;
            }
            Some(Self { api, stream })
        }
    }

    impl Drop for InflateGuard {
        fn drop(&mut self) {
            // SAFETY: InflateGuard is only constructed after inflateInit2_ returns Z_OK,
            // and `self.stream` has remained at a fixed heap address since init.
            unsafe {
                let _ = (self.api.inflate_end)(&mut *self.stream);
            }
        }
    }

    pub(super) fn gunzip_with_limit(input: &[u8], max_bytes: usize) -> Option<Vec<u8>> {
        if input.is_empty() {
            return None;
        }
        let mut guard = InflateGuard::new_gzip()?;
        let initial_cap = input
            .len()
            .saturating_mul(4)
            .clamp(4096, 256 * 1024)
            .min(max_bytes);
        let mut out = Vec::with_capacity(initial_cap);
        let mut chunk = [0u8; INFLATE_CHUNK_BYTES];
        let mut in_offset = 0usize;

        loop {
            if guard.stream.avail_in == 0 && in_offset < input.len() {
                let next_len = (input.len() - in_offset).min(c_uint::MAX as usize);
                guard.stream.next_in = input[in_offset..].as_ptr();
                guard.stream.avail_in = next_len as c_uint;
                in_offset += next_len;
            }
            let remaining_cap = max_bytes.saturating_sub(out.len());
            // When remaining_cap == 0, supply a 1-byte probe so libz can finish reading
            // the gzip CRC32/ISIZE trailer for an exact-size payload while immediately
            // rejecting any payload that emits even 1 byte past max_bytes.
            let avail_out = if remaining_cap == 0 {
                1
            } else {
                remaining_cap.min(chunk.len())
            };
            let prev_avail_in = guard.stream.avail_in;
            guard.stream.next_out = chunk.as_mut_ptr();
            guard.stream.avail_out = avail_out as c_uint;
            // SAFETY: next_in points into immutable `input` for avail_in bytes and next_out
            // points into `chunk` for avail_out bytes.
            let rc = unsafe { (guard.api.inflate)(&mut *guard.stream, Z_NO_FLUSH) };
            let produced = avail_out - (guard.stream.avail_out as usize);
            if produced > remaining_cap {
                return None;
            }
            if produced > 0 {
                let needed = out.len() + produced;
                if out.capacity() < needed {
                    let target_cap = needed.saturating_mul(2).min(max_bytes);
                    out.reserve_exact(target_cap - out.len());
                }
                out.extend_from_slice(&chunk[..produced]);
            }
            match rc {
                Z_OK => {
                    if produced == 0
                        && guard.stream.avail_in == prev_avail_in
                        && in_offset == input.len()
                    {
                        return None;
                    }
                }
                Z_STREAM_END => {
                    if guard.stream.avail_in == 0 && in_offset == input.len() {
                        return Some(out);
                    }
                    // Continue only for valid concatenated RFC 1952 gzip members;
                    // trailing garbage immediately fails with Z_DATA_ERROR.
                    if unsafe { (guard.api.inflate_reset)(&mut *guard.stream) } != Z_OK {
                        return None;
                    }
                }
                Z_BUF_ERROR => {
                    if guard.stream.avail_in == 0 && in_offset < input.len() {
                        continue;
                    }
                    return None;
                }
                _ => return None,
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(super) mod system_gzip {
    pub(in crate::store::antigravity_daemon) fn is_available() -> bool {
        false
    }

    pub(super) fn gunzip_with_limit(_input: &[u8], _max_bytes: usize) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
pub(in crate::store) fn parse_antigravity_http_200_body(raw_resp: &[u8]) -> Option<&[u8]> {
    split_antigravity_http_200(raw_resp).map(|(_, body)| body)
}

pub(in crate::store) fn decode_antigravity_http_200_body(
    raw_resp: &[u8],
) -> Option<std::borrow::Cow<'_, [u8]>> {
    decode_antigravity_http_200_body_with_max_bytes(raw_resp, MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES)
}

pub(super) fn decode_antigravity_http_200_body_with_max_bytes(
    raw_resp: &[u8],
    max_bytes: usize,
) -> Option<std::borrow::Cow<'_, [u8]>> {
    let (headers, body) = split_antigravity_http_200(raw_resp)?;
    match parse_http_content_encoding(headers)? {
        HttpContentEncoding::Identity => {
            if body.len() > max_bytes {
                return None;
            }
            Some(std::borrow::Cow::Borrowed(body))
        }
        HttpContentEncoding::Gzip => {
            system_gzip::gunzip_with_limit(body, max_bytes).map(std::borrow::Cow::Owned)
        }
    }
}
