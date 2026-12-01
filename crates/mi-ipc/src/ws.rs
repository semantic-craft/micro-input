use crate::{connect_owner_writable_unix_stream, UnixTransportError};
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_HANDSHAKE_HEADER_BYTES: usize = 16 * 1024;
const MAX_CONTROL_PAYLOAD_BYTES: usize = 125;

const OPCODE_CONTINUATION: u8 = 0x0;
const OPCODE_TEXT: u8 = 0x1;
const OPCODE_CLOSE: u8 = 0x8;
const OPCODE_PING: u8 = 0x9;
const OPCODE_PONG: u8 = 0xA;

#[derive(Debug, Clone)]
pub struct UnixWebSocketConfig {
    pub path: PathBuf,
    pub request_path: &'static str,
    pub subprotocol: &'static str,
    pub max_message_bytes: usize,
    pub timeout: Duration,
}

#[derive(Debug)]
pub struct UnixWebSocketStream {
    stream: UnixStream,
    read_buf: Vec<u8>,
    read_pos: usize,
    max_message_bytes: usize,
    timeout: Duration,
    closed: bool,
}

impl UnixWebSocketStream {
    pub fn connect_owner_writable(cfg: &UnixWebSocketConfig) -> Result<Self, UnixTransportError> {
        if cfg.max_message_bytes == 0
            || !is_valid_request_path(cfg.request_path)
            || !is_valid_subprotocol(cfg.subprotocol)
        {
            return Err(UnixTransportError::InvalidReply);
        }
        let mut stream = connect_owner_writable_unix_stream(&cfg.path, cfg.timeout)?;
        let mut nonce = [0u8; 16];
        fill_random(&mut nonce)?;
        let sec_key = base64_encode(&nonce);
        let expected_accept = websocket_accept_key(&sec_key);
        let request = format!(
            "GET {} HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: {}\r\n\r\n",
            cfg.request_path, sec_key, cfg.subprotocol
        );
        stream
            .write_all(request.as_bytes())
            .map_err(|_| UnixTransportError::Unavailable)?;
        stream
            .flush()
            .map_err(|_| UnixTransportError::Unavailable)?;

        let deadline = Instant::now() + cfg.timeout;
        let mut read_buf = Vec::new();
        let header_end = loop {
            if let Some(end) = find_header_end(&read_buf) {
                break end;
            }
            if read_buf.len() >= MAX_HANDSHAKE_HEADER_BYTES {
                return Err(UnixTransportError::InvalidReply);
            }
            let remaining = remaining_until(deadline)?;
            let _ = stream.set_read_timeout(Some(remaining.max(Duration::from_millis(1))));
            let mut chunk = [0u8; 1024];
            match stream.read(&mut chunk) {
                Ok(0) => return Err(UnixTransportError::Unavailable),
                Ok(n) => read_buf.extend_from_slice(&chunk[..n]),
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err(UnixTransportError::Unavailable),
            }
        };
        if header_end > MAX_HANDSHAKE_HEADER_BYTES {
            return Err(UnixTransportError::InvalidReply);
        }
        let raw_headers = std::str::from_utf8(&read_buf[..header_end])
            .map_err(|_| UnixTransportError::InvalidReply)?;
        validate_handshake_response(raw_headers, &expected_accept, cfg.subprotocol)?;
        read_buf.drain(..header_end);
        Ok(Self {
            stream,
            read_buf,
            read_pos: 0,
            max_message_bytes: cfg.max_message_bytes,
            timeout: cfg.timeout,
            closed: false,
        })
    }

    pub fn set_timeout(&mut self, timeout: Duration) -> Result<(), UnixTransportError> {
        self.timeout = timeout;
        self.stream
            .set_read_timeout(Some(timeout))
            .map_err(|_| UnixTransportError::Unavailable)?;
        self.stream
            .set_write_timeout(Some(timeout))
            .map_err(|_| UnixTransportError::Unavailable)?;
        Ok(())
    }

    pub fn send_text(&mut self, text: &str) -> Result<(), UnixTransportError> {
        if self.closed {
            return Err(UnixTransportError::Unavailable);
        }
        if text.len() > self.max_message_bytes {
            return Err(UnixTransportError::InvalidReply);
        }
        self.write_frame(OPCODE_TEXT, text.as_bytes())
    }

    pub fn recv_text(&mut self) -> Result<String, UnixTransportError> {
        if self.closed {
            return Err(UnixTransportError::Unavailable);
        }
        let deadline = Instant::now() + self.timeout;
        let mut message = Vec::new();
        let mut in_fragment = false;
        loop {
            let mut header = [0u8; 2];
            self.read_exact_until(&mut header, deadline)?;
            let fin = (header[0] & 0x80) != 0;
            let rsv = header[0] & 0x70;
            let opcode = header[0] & 0x0F;
            let masked = (header[1] & 0x80) != 0;
            if rsv != 0 || masked {
                return Err(UnixTransportError::InvalidReply);
            }
            let len_code = header[1] & 0x7F;
            let payload_len: u64 = match len_code {
                0..=125 => u64::from(len_code),
                126 => {
                    let mut ext = [0u8; 2];
                    self.read_exact_until(&mut ext, deadline)?;
                    u64::from(u16::from_be_bytes(ext))
                }
                127 => {
                    let mut ext = [0u8; 8];
                    self.read_exact_until(&mut ext, deadline)?;
                    let value = u64::from_be_bytes(ext);
                    if value & (1u64 << 63) != 0 {
                        return Err(UnixTransportError::InvalidReply);
                    }
                    value
                }
                _ => return Err(UnixTransportError::InvalidReply),
            };

            if (opcode & 0x08) != 0 {
                if !fin || payload_len > MAX_CONTROL_PAYLOAD_BYTES as u64 {
                    return Err(UnixTransportError::InvalidReply);
                }
                let mut payload = vec![0u8; payload_len as usize];
                self.read_exact_until(&mut payload, deadline)?;
                match opcode {
                    OPCODE_PING => {
                        self.write_frame(OPCODE_PONG, &payload)?;
                    }
                    OPCODE_PONG => {}
                    OPCODE_CLOSE => {
                        self.closed = true;
                        let _ = self.write_frame(OPCODE_CLOSE, &1000u16.to_be_bytes());
                        return Err(UnixTransportError::Unavailable);
                    }
                    _ => return Err(UnixTransportError::InvalidReply),
                }
                continue;
            }

            let frame_len =
                usize::try_from(payload_len).map_err(|_| UnixTransportError::InvalidReply)?;
            match opcode {
                OPCODE_TEXT => {
                    if in_fragment || frame_len > self.max_message_bytes {
                        return Err(UnixTransportError::InvalidReply);
                    }
                    let start = message.len();
                    message.resize(start + frame_len, 0);
                    self.read_exact_until(&mut message[start..], deadline)?;
                    if fin {
                        return String::from_utf8(message)
                            .map_err(|_| UnixTransportError::InvalidReply);
                    }
                    in_fragment = true;
                }
                OPCODE_CONTINUATION => {
                    if !in_fragment {
                        return Err(UnixTransportError::InvalidReply);
                    }
                    let next_len = message
                        .len()
                        .checked_add(frame_len)
                        .ok_or(UnixTransportError::InvalidReply)?;
                    if next_len > self.max_message_bytes {
                        return Err(UnixTransportError::InvalidReply);
                    }
                    let start = message.len();
                    message.resize(next_len, 0);
                    self.read_exact_until(&mut message[start..], deadline)?;
                    if fin {
                        return String::from_utf8(message)
                            .map_err(|_| UnixTransportError::InvalidReply);
                    }
                }
                _ => return Err(UnixTransportError::InvalidReply),
            }
        }
    }

    pub fn close(&mut self) {
        if !self.closed {
            self.closed = true;
            let _ = self.write_frame(OPCODE_CLOSE, &1000u16.to_be_bytes());
        }
    }

    fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), UnixTransportError> {
        if (opcode & 0x08) != 0 && payload.len() > MAX_CONTROL_PAYLOAD_BYTES {
            return Err(UnixTransportError::InvalidReply);
        }
        let mut mask = [0u8; 4];
        fill_random(&mut mask)?;
        let header_extra = if payload.len() <= 125 {
            0
        } else if payload.len() <= u16::MAX as usize {
            2
        } else {
            8
        };
        let mut frame = Vec::with_capacity(2 + header_extra + 4 + payload.len());
        frame.push(0x80 | (opcode & 0x0F));
        if payload.len() <= 125 {
            frame.push(0x80 | payload.len() as u8);
        } else if payload.len() <= u16::MAX as usize {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (idx, byte) in payload.iter().enumerate() {
            frame.push(byte ^ mask[idx & 3]);
        }
        self.stream
            .write_all(&frame)
            .map_err(|_| UnixTransportError::Unavailable)?;
        self.stream
            .flush()
            .map_err(|_| UnixTransportError::Unavailable)?;
        Ok(())
    }

    fn read_exact_until(
        &mut self,
        dest: &mut [u8],
        deadline: Instant,
    ) -> Result<(), UnixTransportError> {
        let mut filled = 0;
        while filled < dest.len() {
            let buffered = self.read_buf.len() - self.read_pos;
            if buffered > 0 {
                let take = buffered.min(dest.len() - filled);
                dest[filled..filled + take]
                    .copy_from_slice(&self.read_buf[self.read_pos..self.read_pos + take]);
                self.read_pos += take;
                filled += take;
                if self.read_pos == self.read_buf.len() {
                    self.read_buf.clear();
                    self.read_pos = 0;
                }
                continue;
            }
            let remaining = remaining_until(deadline)?;
            let _ = self
                .stream
                .set_read_timeout(Some(remaining.max(Duration::from_millis(1))));
            let mut chunk = [0u8; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(UnixTransportError::Unavailable),
                Ok(n) => {
                    self.read_buf.extend_from_slice(&chunk[..n]);
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err(UnixTransportError::Unavailable),
            }
        }
        Ok(())
    }
}

impl Drop for UnixWebSocketStream {
    fn drop(&mut self) {
        self.close();
    }
}

fn remaining_until(deadline: Instant) -> Result<Duration, UnixTransportError> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|remaining| !remaining.is_zero())
        .ok_or(UnixTransportError::Unavailable)
}

fn is_valid_request_path(path: &str) -> bool {
    path.starts_with('/')
        && !path
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7f || matches!(b, b'\r' | b'\n'))
}

fn is_valid_subprotocol(subprotocol: &str) -> bool {
    !subprotocol.is_empty()
        && !subprotocol
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7f || matches!(b, b'\r' | b'\n' | b','))
}

fn fill_random(buf: &mut [u8]) -> Result<(), UnixTransportError> {
    let mut file = File::open("/dev/urandom").map_err(|_| UnixTransportError::Unavailable)?;
    file.read_exact(buf)
        .map_err(|_| UnixTransportError::Unavailable)
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|idx| idx + 4)
}

fn validate_handshake_response(
    raw_headers: &str,
    expected_accept: &str,
    expected_subprotocol: &str,
) -> Result<(), UnixTransportError> {
    let mut lines = raw_headers.split("\r\n");
    let status_line = lines.next().ok_or(UnixTransportError::InvalidReply)?;
    if !(status_line == "HTTP/1.1 101" || status_line.starts_with("HTTP/1.1 101 ")) {
        return Err(UnixTransportError::InvalidReply);
    }
    let mut upgrade_ok = false;
    let mut connection_ok = false;
    let mut accept_value: Option<&str> = None;
    let mut protocol_value: Option<&str> = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or(UnixTransportError::InvalidReply)?;
        let value = value.trim_matches(|ch: char| ch == ' ' || ch == '\t');
        if name.eq_ignore_ascii_case("upgrade") {
            if !value.eq_ignore_ascii_case("websocket") {
                return Err(UnixTransportError::InvalidReply);
            }
            upgrade_ok = true;
        } else if name.eq_ignore_ascii_case("connection") {
            if value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("upgrade"))
            {
                connection_ok = true;
            }
        } else if name.eq_ignore_ascii_case("sec-websocket-accept") {
            if accept_value.replace(value).is_some() {
                return Err(UnixTransportError::InvalidReply);
            }
        } else if name.eq_ignore_ascii_case("sec-websocket-protocol") {
            if protocol_value.replace(value).is_some() {
                return Err(UnixTransportError::InvalidReply);
            }
        } else if name.eq_ignore_ascii_case("sec-websocket-extensions") && !value.is_empty() {
            return Err(UnixTransportError::InvalidReply);
        }
    }
    if upgrade_ok
        && connection_ok
        && accept_value == Some(expected_accept)
        && protocol_value == Some(expected_subprotocol)
    {
        Ok(())
    } else {
        Err(UnixTransportError::InvalidReply)
    }
}

fn websocket_accept_key(sec_key: &str) -> String {
    let mut input = Vec::with_capacity(sec_key.len() + WS_GUID.len());
    input.extend_from_slice(sec_key.as_bytes());
    input.extend_from_slice(WS_GUID.as_bytes());
    base64_encode(&sha1_digest(&input))
}

fn sha1_digest(message: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (message.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(message.len() + 72);
    padded.extend_from_slice(message);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 80];
    for chunk in padded.chunks_exact(64) {
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let mut a = h0;
        let mut b = h1;
        let mut c = h2;
        let mut d = h3;
        let mut e = h4;

        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        let triple = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};

    fn config(path: PathBuf, max_message_bytes: usize) -> UnixWebSocketConfig {
        UnixWebSocketConfig {
            path,
            request_path: "/api/control",
            subprotocol: "rex.control.v1",
            max_message_bytes,
            timeout: Duration::from_millis(500),
        }
    }

    fn read_http_request(stream: &mut UnixStream) -> String {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            if let Some(end) = find_header_end(&buf) {
                return String::from_utf8(buf[..end].to_vec()).unwrap();
            }
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0);
            buf.extend_from_slice(&chunk[..n]);
        }
    }

    fn extract_header<'a>(request: &'a str, target: &str) -> Option<&'a str> {
        request.split("\r\n").skip(1).find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case(target).then(|| value.trim())
        })
    }

    fn write_server_frame(stream: &mut UnixStream, fin: bool, opcode: u8, payload: &[u8]) {
        let mut frame = Vec::with_capacity(10 + payload.len());
        frame.push((if fin { 0x80 } else { 0x00 }) | (opcode & 0x0F));
        if payload.len() <= 125 {
            frame.push(payload.len() as u8);
        } else if payload.len() <= u16::MAX as usize {
            frame.push(126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(payload);
        stream.write_all(&frame).unwrap();
        stream.flush().unwrap();
    }

    fn read_client_frame(stream: &mut UnixStream) -> (u8, Vec<u8>) {
        let mut header = [0u8; 2];
        stream.read_exact(&mut header).unwrap();
        assert_ne!(header[0] & 0x80, 0);
        assert_ne!(header[1] & 0x80, 0);
        let opcode = header[0] & 0x0F;
        let len_code = header[1] & 0x7F;
        let payload_len = match len_code {
            0..=125 => len_code as usize,
            126 => {
                let mut ext = [0u8; 2];
                stream.read_exact(&mut ext).unwrap();
                u16::from_be_bytes(ext) as usize
            }
            127 => {
                let mut ext = [0u8; 8];
                stream.read_exact(&mut ext).unwrap();
                u64::from_be_bytes(ext) as usize
            }
            _ => unreachable!(),
        };
        let mut mask = [0u8; 4];
        stream.read_exact(&mut mask).unwrap();
        let mut payload = vec![0u8; payload_len];
        stream.read_exact(&mut payload).unwrap();
        for (idx, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[idx & 3];
        }
        (opcode, payload)
    }

    fn accept_and_upgrade(listener: &UnixListener) -> UnixStream {
        let (mut stream, _) = listener.accept().unwrap();
        let req = read_http_request(&mut stream);
        assert!(req.starts_with("GET /api/control HTTP/1.1\r\n"));
        assert_eq!(
            extract_header(&req, "sec-websocket-protocol"),
            Some("rex.control.v1")
        );
        let key = extract_header(&req, "sec-websocket-key").unwrap();
        let accept = websocket_accept_key(key);
        let response = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: rex.control.v1\r\n\r\n"
        );
        stream.write_all(response.as_bytes()).unwrap();
        stream.flush().unwrap();
        stream
    }

    #[test]
    fn rfc6455_accept_key_matches_standard_vector() {
        assert_eq!(
            websocket_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn handshake_and_echo_roundtrip_including_extended_lengths() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rex.sock");
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();

        let small = r#"{"type":"hello","api_revision":24}"#;
        let medium = "m".repeat(512);
        let large = "L".repeat(70_000);

        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut server = accept_and_upgrade(&listener);
                for _ in 0..3 {
                    let (opcode, payload) = read_client_frame(&mut server);
                    assert_eq!(opcode, OPCODE_TEXT);
                    write_server_frame(&mut server, true, OPCODE_TEXT, &payload);
                }
                let (opcode, _) = read_client_frame(&mut server);
                assert_eq!(opcode, OPCODE_CLOSE);
            });

            let mut client =
                UnixWebSocketStream::connect_owner_writable(&config(path, 128 * 1024)).unwrap();
            for expected in [small, medium.as_str(), large.as_str()] {
                client.send_text(expected).unwrap();
                assert_eq!(client.recv_text().unwrap(), expected);
            }
            client.close();
        });
    }

    #[test]
    fn handles_ping_pong_and_fragmented_text_frames() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rex.sock");
        let listener = UnixListener::bind(&path).unwrap();

        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut server = accept_and_upgrade(&listener);
                write_server_frame(&mut server, true, OPCODE_PING, b"keepalive");
                let (pong_opcode, pong_payload) = read_client_frame(&mut server);
                assert_eq!(pong_opcode, OPCODE_PONG);
                assert_eq!(pong_payload, b"keepalive");

                write_server_frame(&mut server, false, OPCODE_TEXT, b"{\"type\":");
                write_server_frame(&mut server, true, OPCODE_PING, b"mid-frag");
                let (mid_opcode, mid_payload) = read_client_frame(&mut server);
                assert_eq!(mid_opcode, OPCODE_PONG);
                assert_eq!(mid_payload, b"mid-frag");

                write_server_frame(&mut server, false, OPCODE_CONTINUATION, b"\"welcome\"");
                write_server_frame(&mut server, true, OPCODE_CONTINUATION, b"}");
                write_server_frame(&mut server, true, OPCODE_CLOSE, &1000u16.to_be_bytes());
            });

            let mut client =
                UnixWebSocketStream::connect_owner_writable(&config(path, 4096)).unwrap();
            assert_eq!(client.recv_text().unwrap(), r#"{"type":"welcome"}"#);
            assert_eq!(client.recv_text(), Err(UnixTransportError::Unavailable));
        });
    }

    #[test]
    fn rejects_bad_accept_key_and_missing_subprotocol() {
        for response_override in [
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: invalid\r\nSec-WebSocket-Protocol: rex.control.v1\r\n\r\n",
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {ACCEPT}\r\n\r\n",
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {ACCEPT}\r\nSec-WebSocket-Protocol: wrong.v1\r\n\r\n",
            "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("rex.sock");
            let listener = UnixListener::bind(&path).unwrap();

            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let (mut server, _) = listener.accept().unwrap();
                    let req = read_http_request(&mut server);
                    let key = extract_header(&req, "sec-websocket-key").unwrap();
                    let accept = websocket_accept_key(key);
                    let reply = response_override.replace("{ACCEPT}", &accept);
                    server.write_all(reply.as_bytes()).unwrap();
                    server.flush().unwrap();
                });

                let err = UnixWebSocketStream::connect_owner_writable(&config(path, 4096))
                    .unwrap_err();
                assert_eq!(err, UnixTransportError::InvalidReply);
            });
        }
    }

    #[test]
    fn rejects_oversized_inbound_and_outbound_messages() {
        for frames in [
            vec![(true, OPCODE_TEXT, b"123456789".as_slice())],
            vec![
                (false, OPCODE_TEXT, b"12345".as_slice()),
                (true, OPCODE_CONTINUATION, b"67890".as_slice()),
            ],
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("rex.sock");
            let listener = UnixListener::bind(&path).unwrap();

            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let mut server = accept_and_upgrade(&listener);
                    for (fin, opcode, payload) in frames {
                        write_server_frame(&mut server, fin, opcode, payload);
                    }
                });

                let mut client =
                    UnixWebSocketStream::connect_owner_writable(&config(path, 8)).unwrap();
                assert_eq!(
                    client.send_text("123456789"),
                    Err(UnixTransportError::InvalidReply)
                );
                assert_eq!(client.recv_text(), Err(UnixTransportError::InvalidReply));
            });
        }
    }

    #[test]
    fn rejects_public_socket_and_world_writable_parent_before_connecting() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("rex");
        std::fs::create_dir(&parent).unwrap();
        let path = parent.join("server.sock");
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();

        for (parent_mode, socket_mode) in [(0o775, 0o755), (0o755, 0o775), (0o755, 0o666)] {
            std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(parent_mode))
                .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(socket_mode)).unwrap();
            assert_eq!(
                UnixWebSocketStream::connect_owner_writable(&config(path.clone(), 4096))
                    .unwrap_err(),
                UnixTransportError::InvalidPeer
            );
            assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
        }
    }
}
