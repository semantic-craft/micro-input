pub mod agent_protocol;
pub mod sanitize;
pub mod server;
mod ws;

use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub use agent_protocol::{
    classify_intent, parse_query_target, parse_section, AgentQueryTarget, AgentSection, AllowTier,
    IntentPolicy, CONFIRM_REQUIRED_INTENTS, DENIED_INTENTS, SAFE_INTENTS,
};
pub use sanitize::{
    is_prompt_or_paste_command, redact_user_paths, redact_user_paths_with_home,
    sanitize_external_text, strip_ansi_sequences, UntrustedExternalText, EXTERNAL_TEXT_MAX_CHARS,
    TRUST_UNTRUSTED_EXTERNAL,
};
pub use ws::{UnixWebSocketConfig, UnixWebSocketStream};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UnixTransportError {
    #[error("Unix JSON socket unavailable")]
    Unavailable,
    #[error("Unix JSON peer failed security check")]
    InvalidPeer,
    #[error("Unix JSON reply invalid or exceeded limits")]
    InvalidReply,
}

#[derive(Debug)]
struct PathLockGuard {
    slot: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
}

impl Drop for PathLockGuard {
    fn drop(&mut self) {
        let mut busy = self.slot.0.lock().unwrap_or_else(|e| e.into_inner());
        *busy = false;
        self.slot.1.notify_one();
    }
}

pub(crate) enum SocketPolicy {
    Private,
    OwnerWritable,
}

pub(crate) fn validate_socket_path(
    path: &Path,
    policy: SocketPolicy,
) -> Result<libc::uid_t, UnixTransportError> {
    let uid = unsafe { libc::getuid() };
    let metadata = std::fs::symlink_metadata(path).map_err(|error| {
        if matches!(policy, SocketPolicy::OwnerWritable)
            && error.kind() == std::io::ErrorKind::NotFound
        {
            UnixTransportError::Unavailable
        } else {
            UnixTransportError::InvalidPeer
        }
    })?;
    if metadata.uid() != uid || !metadata.file_type().is_socket() {
        return Err(UnixTransportError::InvalidPeer);
    }
    match policy {
        SocketPolicy::Private if metadata.mode() & 0o077 != 0 => {
            return Err(UnixTransportError::InvalidPeer);
        }
        SocketPolicy::OwnerWritable => {
            let parent = path.parent().ok_or(UnixTransportError::InvalidPeer)?;
            let parent =
                std::fs::symlink_metadata(parent).map_err(|_| UnixTransportError::InvalidPeer)?;
            if metadata.mode() & 0o022 != 0
                || !parent.is_dir()
                || parent.uid() != uid
                || parent.mode() & 0o022 != 0
            {
                return Err(UnixTransportError::InvalidPeer);
            }
        }
        SocketPolicy::Private => {}
    }
    Ok(uid)
}

pub(crate) fn validate_private_socket_for_client(
    path: &Path,
) -> Result<libc::uid_t, UnixTransportError> {
    let uid = unsafe { libc::getuid() };
    let metadata = std::fs::symlink_metadata(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            UnixTransportError::Unavailable
        } else {
            UnixTransportError::InvalidPeer
        }
    })?;
    if metadata.file_type().is_symlink()
        || !metadata.file_type().is_socket()
        || metadata.uid() != uid
        || metadata.mode() & 0o077 != 0
    {
        return Err(UnixTransportError::InvalidPeer);
    }
    let parent = path.parent().ok_or(UnixTransportError::InvalidPeer)?;
    let parent_meta =
        std::fs::symlink_metadata(parent).map_err(|_| UnixTransportError::InvalidPeer)?;
    if parent_meta.file_type().is_symlink()
        || !parent_meta.is_dir()
        || parent_meta.uid() != uid
        || parent_meta.mode() & 0o077 != 0
    {
        return Err(UnixTransportError::InvalidPeer);
    }
    Ok(uid)
}

pub(crate) fn is_unix_socket_live(path: &Path) -> bool {
    match UnixStream::connect(path) {
        Ok(stream) => {
            drop(stream);
            true
        }
        Err(err) => !matches!(
            err.kind(),
            std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
        ),
    }
}

pub(crate) fn connect_unix_with_peer_uid(
    path: &Path,
    timeout: Duration,
    expected_uid: libc::uid_t,
) -> Result<UnixStream, UnixTransportError> {
    let stream = UnixStream::connect(path).map_err(|_| UnixTransportError::Unavailable)?;
    if let Err(err) = stream.set_read_timeout(Some(timeout)) {
        if err.raw_os_error() != Some(libc::EINVAL) {
            return Err(UnixTransportError::Unavailable);
        }
    }
    if let Err(err) = stream.set_write_timeout(Some(timeout)) {
        if err.raw_os_error() != Some(libc::EINVAL) {
            return Err(UnixTransportError::Unavailable);
        }
    }
    let mut peer_uid: libc::uid_t = 0;
    let mut peer_gid: libc::gid_t = 0;
    let peer_rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut peer_uid, &mut peer_gid) };
    if peer_rc != 0 || peer_uid != expected_uid {
        return Err(UnixTransportError::InvalidPeer);
    }
    Ok(stream)
}

pub(crate) fn connect_owner_writable_unix_stream(
    path: &Path,
    timeout: Duration,
) -> Result<UnixStream, UnixTransportError> {
    let uid = validate_socket_path(path, SocketPolicy::OwnerWritable)?;
    connect_unix_with_peer_uid(path, timeout, uid)
}

#[derive(Debug, Clone)]
pub struct UnixJsonTransport {
    pub path: PathBuf,
    pub request_limit: usize,
    pub response_limit: usize,
    pub timeout: Duration,
}

impl UnixJsonTransport {
    fn lock_path(&self) -> PathLockGuard {
        type PathLockEntry = Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>;
        type PathLockMap = std::sync::OnceLock<
            std::sync::Mutex<std::collections::BTreeMap<PathBuf, PathLockEntry>>,
        >;
        static PATH_LOCKS: PathLockMap = std::sync::OnceLock::new();
        let slot = {
            let mut map = PATH_LOCKS
                .get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            map.entry(self.path.clone())
                .or_insert_with(|| {
                    Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()))
                })
                .clone()
        };
        let mut busy = slot.0.lock().unwrap_or_else(|e| e.into_inner());
        while *busy {
            busy = slot.1.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        *busy = true;
        drop(busy);
        PathLockGuard { slot }
    }

    pub fn exchange_blocking(&self, request_bytes: &[u8]) -> Result<Vec<u8>, UnixTransportError> {
        self.exchange(request_bytes, SocketPolicy::Private)
    }

    pub fn exchange_concurrent(&self, request_bytes: &[u8]) -> Result<Vec<u8>, UnixTransportError> {
        let uid = validate_private_socket_for_client(&self.path)?;
        self.exchange_connected(request_bytes, uid)
    }

    pub fn exchange_owner_writable_socket(
        &self,
        request_bytes: &[u8],
    ) -> Result<Vec<u8>, UnixTransportError> {
        self.exchange(request_bytes, SocketPolicy::OwnerWritable)
    }

    fn exchange(
        &self,
        request_bytes: &[u8],
        policy: SocketPolicy,
    ) -> Result<Vec<u8>, UnixTransportError> {
        let _guard = self.lock_path();
        let uid = validate_socket_path(&self.path, policy)?;
        self.exchange_connected(request_bytes, uid)
    }

    fn exchange_connected(
        &self,
        request_bytes: &[u8],
        uid: libc::uid_t,
    ) -> Result<Vec<u8>, UnixTransportError> {
        if request_bytes.len() > self.request_limit || request_bytes.contains(&b'\n') {
            return Err(UnixTransportError::InvalidReply);
        }
        let mut stream = connect_unix_with_peer_uid(&self.path, self.timeout, uid)?;
        let mut frame = Vec::with_capacity(request_bytes.len() + 1);
        frame.extend_from_slice(request_bytes);
        frame.push(b'\n');
        if let Err(err) = stream.write_all(&frame) {
            if !matches!(
                err.kind(),
                std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
            ) {
                return Err(UnixTransportError::Unavailable);
            }
        }
        let mut response = Vec::new();
        let mut buf = [0u8; 1024];
        while response.len() <= self.response_limit {
            let n = stream
                .read(&mut buf)
                .map_err(|_| UnixTransportError::Unavailable)?;
            if n == 0 {
                return Err(UnixTransportError::Unavailable);
            }
            let chunk = &buf[..n];
            if let Some(newline) = chunk.iter().position(|&byte| byte == b'\n') {
                if response.len() + newline > self.response_limit || newline + 1 != n {
                    return Err(UnixTransportError::InvalidReply);
                }
                response.extend_from_slice(&chunk[..newline]);
                return Ok(response);
            }
            response.extend_from_slice(chunk);
        }
        Err(UnixTransportError::InvalidReply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};

    fn transport(path: PathBuf) -> UnixJsonTransport {
        UnixJsonTransport {
            path,
            request_limit: 8,
            response_limit: 8,
            timeout: Duration::from_millis(20),
        }
    }

    #[test]
    fn rejects_public_socket_regular_file_and_oversized_request_before_connecting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rpc.sock");
        std::fs::write(&path, b"{}").unwrap();
        assert_eq!(
            transport(path.clone()).exchange_blocking(b"{}"),
            Err(UnixTransportError::InvalidPeer)
        );
        std::fs::remove_file(&path).unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(
            transport(path.clone()).exchange_blocking(b"{}"),
            Err(UnixTransportError::InvalidPeer)
        );
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            transport(path.clone()).exchange_blocking(b"123456789"),
            Err(UnixTransportError::InvalidReply)
        );
        assert_eq!(
            transport(path).exchange_blocking(b"{}\n{}"),
            Err(UnixTransportError::InvalidReply)
        );
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn owner_writable_socket_requires_an_owner_writable_directory() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("app");
        std::fs::create_dir(&parent).unwrap();
        let path = parent.join("rpc.sock");
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let transport = transport(path.clone());
        let set_mode = |path, mode| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap()
        };
        for (parent_mode, socket_mode) in [(0o775, 0o755), (0o755, 0o775)] {
            set_mode(&parent, parent_mode);
            set_mode(&path, socket_mode);
            assert_eq!(
                transport.exchange_owner_writable_socket(b"{}"),
                Err(UnixTransportError::InvalidPeer)
            );
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }
        set_mode(&path, 0o755);
        assert_eq!(
            transport.exchange_blocking(b"{}"),
            Err(UnixTransportError::InvalidPeer)
        );
        listener.set_nonblocking(false).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 3];
                stream.read_exact(&mut request).unwrap();
                assert_eq!(&request, b"{}\n");
                stream.write_all(b"{}\n").unwrap();
            });
            assert_eq!(
                transport.exchange_owner_writable_socket(b"{}"),
                Ok(b"{}".to_vec())
            );
        });
    }

    #[test]
    fn bounds_reply_frame_and_timeout_and_accepts_private_peer() {
        for (reply, expected) in [
            (Some(b"{}\n".as_slice()), Ok(b"{}".to_vec())),
            (
                Some(b"123456789\n".as_slice()),
                Err(UnixTransportError::InvalidReply),
            ),
            (
                Some(b"{}\n{}\n".as_slice()),
                Err(UnixTransportError::InvalidReply),
            ),
            (None, Err(UnixTransportError::Unavailable)),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("rpc.sock");
            let listener = UnixListener::bind(&path).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            std::thread::scope(|scope| {
                scope.spawn(move || {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut request = [0; 3];
                    stream.read_exact(&mut request).unwrap();
                    assert_eq!(&request, b"{}\n");
                    if let Some(reply) = reply {
                        stream.write_all(reply).unwrap();
                    } else {
                        // Hold the reply until the timed-out client releases the connection.
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .unwrap();
                        assert_eq!(stream.read(&mut request).unwrap(), 0);
                    }
                });
                assert_eq!(transport(path).exchange_blocking(b"{}"), expected);
            });
        }
    }
}
