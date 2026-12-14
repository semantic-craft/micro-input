use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::agent_protocol::{
    AgentErrorCode, AgentRpcResponse, AGENT_REQUEST_LIMIT, AGENT_RESPONSE_LIMIT,
    AGENT_SOCKET_TIMEOUT,
};

pub type JsonRequestHandler = Arc<dyn Fn(&[u8]) -> Vec<u8> + Send + Sync + 'static>;

#[derive(Debug, Clone)]
pub struct UnixServerConfig {
    pub request_limit: usize,
    pub response_limit: usize,
    pub io_timeout: Duration,
    pub max_concurrent_connections: usize,
}

impl Default for UnixServerConfig {
    fn default() -> Self {
        Self {
            request_limit: AGENT_REQUEST_LIMIT,
            response_limit: AGENT_RESPONSE_LIMIT,
            io_timeout: AGENT_SOCKET_TIMEOUT,
            max_concurrent_connections: 32,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UnixServerError {
    #[error("invalid socket parent directory: {0}")]
    InvalidParentDir(String),
    #[error("unsafe existing path at socket location: {0}")]
    UnsafeExistingPath(String),
    #[error("socket path length {0} exceeds Unix sockaddr_un limit")]
    PathTooLong(usize),
    #[error("failed to bind Unix socket: {0}")]
    BindFailed(String),
    #[error("Unix server I/O error: {0}")]
    Io(String),
}

struct ConnectionPermit {
    active: Arc<AtomicUsize>,
}

impl ConnectionPermit {
    fn try_acquire(active: &Arc<AtomicUsize>, limit: usize) -> Option<Self> {
        let mut current = active.load(Ordering::Acquire);
        loop {
            if current >= limit {
                return None;
            }
            match active.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(Self {
                        active: Arc::clone(active),
                    });
                }
                Err(observed) => current = observed,
            }
        }
    }
}

impl Drop for ConnectionPermit {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
    }
}

pub struct UnixJsonServer {
    path: PathBuf,
    bound_dev: u64,
    bound_ino: u64,
    shutdown: Arc<AtomicBool>,
    shutdown_write_fd: Option<OwnedFd>,
    accept_thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for UnixJsonServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnixJsonServer")
            .field("path", &self.path)
            .field("bound_dev", &self.bound_dev)
            .field("bound_ino", &self.bound_ino)
            .finish()
    }
}

impl UnixJsonServer {
    pub fn bind<F>(
        path: PathBuf,
        config: UnixServerConfig,
        handler: F,
    ) -> Result<Self, UnixServerError>
    where
        F: Fn(&[u8]) -> Vec<u8> + Send + Sync + 'static,
    {
        let uid = unsafe { libc::getuid() };
        validate_and_prepare_bind_path(&path, uid)?;

        let listener =
            UnixListener::bind(&path).map_err(|e| UnixServerError::BindFailed(e.to_string()))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| UnixServerError::Io(e.to_string()))?;

        let meta =
            std::fs::symlink_metadata(&path).map_err(|e| UnixServerError::Io(e.to_string()))?;
        if meta.file_type().is_symlink()
            || !meta.file_type().is_socket()
            || meta.uid() != uid
            || meta.mode() & 0o077 != 0
        {
            return Err(UnixServerError::UnsafeExistingPath(
                "bound socket failed post-bind security verification".into(),
            ));
        }
        let bound_dev = meta.dev();
        let bound_ino = meta.ino();

        listener
            .set_nonblocking(true)
            .map_err(|e| UnixServerError::Io(e.to_string()))?;

        let (shutdown_read_fd, shutdown_write_fd) = create_wakeup_pipe()?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_clone = Arc::clone(&shutdown);
        let handler: JsonRequestHandler = Arc::new(handler);

        let accept_thread = thread::Builder::new()
            .name("mi-agent-ipc".into())
            .spawn(move || {
                run_accept_loop(
                    listener,
                    shutdown_read_fd,
                    shutdown_clone,
                    uid,
                    config,
                    handler,
                );
            })
            .map_err(|e| UnixServerError::Io(e.to_string()))?;

        Ok(Self {
            path,
            bound_dev,
            bound_ino,
            shutdown,
            shutdown_write_fd: Some(shutdown_write_fd),
            accept_thread: Some(accept_thread),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn shutdown(&mut self) {
        if self.shutdown.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(write_fd) = self.shutdown_write_fd.take() {
            let byte: u8 = 1;
            let _ = unsafe { libc::write(write_fd.as_raw_fd(), (&byte as *const u8).cast(), 1) };
            drop(write_fd);
        }
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        unlink_if_same_inode(&self.path, self.bound_dev, self.bound_ino);
    }
}

impl Drop for UnixJsonServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn max_sun_path_bytes() -> usize {
    let sample: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    sample.sun_path.len().saturating_sub(1)
}

fn validate_and_prepare_bind_path(path: &Path, uid: libc::uid_t) -> Result<(), UnixServerError> {
    let path_len = path.as_os_str().as_encoded_bytes().len();
    if path_len > max_sun_path_bytes() {
        return Err(UnixServerError::PathTooLong(path_len));
    }

    let parent = path
        .parent()
        .ok_or_else(|| UnixServerError::InvalidParentDir("missing parent directory".into()))?;
    let parent_meta = std::fs::symlink_metadata(parent)
        .map_err(|e| UnixServerError::InvalidParentDir(e.to_string()))?;
    if parent_meta.file_type().is_symlink() {
        return Err(UnixServerError::InvalidParentDir(
            "parent directory must not be a symlink".into(),
        ));
    }
    if !parent_meta.is_dir() {
        return Err(UnixServerError::InvalidParentDir(
            "parent path is not a directory".into(),
        ));
    }
    if parent_meta.uid() != uid {
        return Err(UnixServerError::InvalidParentDir(
            "parent directory is not owned by current user".into(),
        ));
    }
    if parent_meta.mode() & 0o077 != 0 {
        return Err(UnixServerError::InvalidParentDir(
            "parent directory permissions must restrict group and other access (0700)".into(),
        ));
    }

    match std::fs::symlink_metadata(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(UnixServerError::Io(err.to_string())),
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(UnixServerError::UnsafeExistingPath(
                    "refusing symlink at socket path".into(),
                ));
            }
            if !meta.file_type().is_socket() {
                return Err(UnixServerError::UnsafeExistingPath(
                    "refusing non-socket entry at socket path".into(),
                ));
            }
            if meta.uid() != uid {
                return Err(UnixServerError::UnsafeExistingPath(
                    "existing socket is not owned by current user".into(),
                ));
            }
            std::fs::remove_file(path).map_err(|e| UnixServerError::Io(e.to_string()))
        }
    }
}

fn create_wakeup_pipe() -> Result<(OwnedFd, OwnedFd), UnixServerError> {
    let mut fds = [0 as libc::c_int; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(UnixServerError::Io(io::Error::last_os_error().to_string()));
    }
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    let write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    for fd in [read_fd.as_raw_fd(), write_fd.as_raw_fd()] {
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0 {
            return Err(UnixServerError::Io(io::Error::last_os_error().to_string()));
        }
        let status = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if status < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, status | libc::O_NONBLOCK) } < 0 {
            return Err(UnixServerError::Io(io::Error::last_os_error().to_string()));
        }
    }
    Ok((read_fd, write_fd))
}

fn unlink_if_same_inode(path: &Path, expected_dev: u64, expected_ino: u64) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if !meta.file_type().is_symlink()
        && meta.file_type().is_socket()
        && meta.dev() == expected_dev
        && meta.ino() == expected_ino
    {
        let _ = std::fs::remove_file(path);
    }
}

fn verify_peer_uid(stream: &UnixStream, expected_uid: libc::uid_t) -> bool {
    let mut peer_uid: libc::uid_t = 0;
    let mut peer_gid: libc::gid_t = 0;
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut peer_uid, &mut peer_gid) };
    rc == 0 && peer_uid == expected_uid
}

fn run_accept_loop(
    listener: UnixListener,
    shutdown_read_fd: OwnedFd,
    shutdown: Arc<AtomicBool>,
    expected_uid: libc::uid_t,
    config: UnixServerConfig,
    handler: JsonRequestHandler,
) {
    let active_connections = Arc::new(AtomicUsize::new(0));
    let mut fds = [
        libc::pollfd {
            fd: listener.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: shutdown_read_fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];

    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        fds[0].revents = 0;
        fds[1].revents = 0;

        let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if shutdown.load(Ordering::Acquire)
            || (fds[1].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR)) != 0
        {
            break;
        }
        if (fds[0].revents & (libc::POLLERR | libc::POLLNVAL)) != 0 {
            break;
        }
        if (fds[0].revents & libc::POLLIN) == 0 {
            continue;
        }

        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    if !verify_peer_uid(&stream, expected_uid) {
                        drop(stream);
                        continue;
                    }
                    let Some(permit) = ConnectionPermit::try_acquire(
                        &active_connections,
                        config.max_concurrent_connections,
                    ) else {
                        let _ = write_error_and_close(
                            stream,
                            Duration::from_millis(200),
                            AgentErrorCode::Busy,
                            "agent gateway connection limit reached",
                        );
                        continue;
                    };
                    let conn_cfg = config.clone();
                    let conn_handler = Arc::clone(&handler);
                    let spawn_res =
                        thread::Builder::new()
                            .name("mi-agent-conn".into())
                            .spawn(move || {
                                let _permit = permit;
                                handle_connection(stream, &conn_cfg, &conn_handler);
                            });
                    if spawn_res.is_err() {
                        break;
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return,
            }
        }
    }
}

fn handle_connection(
    mut stream: UnixStream,
    config: &UnixServerConfig,
    handler: &JsonRequestHandler,
) {
    if stream.set_nonblocking(false).is_err()
        || stream.set_read_timeout(Some(config.io_timeout)).is_err()
        || stream.set_write_timeout(Some(config.io_timeout)).is_err()
    {
        return;
    }

    let request = match read_framed_request(&mut stream, config.request_limit) {
        Ok(bytes) => bytes,
        Err(FrameReadError::Oversized) => {
            let _ = write_error_response(
                &mut stream,
                AgentErrorCode::InvalidRequest,
                "request exceeds frame size limit",
            );
            return;
        }
        Err(FrameReadError::EmbeddedNewline) => {
            let _ = write_error_response(
                &mut stream,
                AgentErrorCode::InvalidRequest,
                "embedded newline or trailing data after request frame",
            );
            return;
        }
        Err(FrameReadError::ClosedOrIo) => return,
    };

    let mut reply = handler(&request);
    if reply.len() > config.response_limit || reply.contains(&b'\n') {
        reply = encode_error_bytes(
            AgentErrorCode::RuntimeError,
            "response exceeded frame limit or contained newline",
        );
    }
    let mut frame = Vec::with_capacity(reply.len() + 1);
    frame.extend_from_slice(&reply);
    frame.push(b'\n');
    let _ = stream.write_all(&frame);
    let _ = stream.flush();
}

enum FrameReadError {
    Oversized,
    EmbeddedNewline,
    ClosedOrIo,
}

fn read_framed_request(stream: &mut UnixStream, limit: usize) -> Result<Vec<u8>, FrameReadError> {
    let mut request = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = match stream.read(&mut buf) {
            Ok(0) => return Err(FrameReadError::ClosedOrIo),
            Ok(n) => n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(FrameReadError::ClosedOrIo),
        };
        let chunk = &buf[..n];
        if let Some(newline) = chunk.iter().position(|&b| b == b'\n') {
            if request.len() + newline > limit {
                return Err(FrameReadError::Oversized);
            }
            if newline + 1 != n {
                return Err(FrameReadError::EmbeddedNewline);
            }
            request.extend_from_slice(&chunk[..newline]);
            return Ok(request);
        }
        if request.len() + n > limit {
            return Err(FrameReadError::Oversized);
        }
        request.extend_from_slice(chunk);
    }
}

fn encode_error_bytes(code: AgentErrorCode, message: &str) -> Vec<u8> {
    serde_json::to_vec(&AgentRpcResponse::err(code, message, None)).unwrap_or_default()
}

fn write_error_response(
    stream: &mut UnixStream,
    code: AgentErrorCode,
    message: &str,
) -> io::Result<()> {
    let mut frame = encode_error_bytes(code, message);
    frame.push(b'\n');
    stream.write_all(&frame)?;
    stream.flush()
}

fn write_error_and_close(
    mut stream: UnixStream,
    timeout: Duration,
    code: AgentErrorCode,
    message: &str,
) -> io::Result<()> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(timeout));
    write_error_response(&mut stream, code, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_protocol::{agent_client_transport, agent_socket_path};
    use std::os::unix::fs::symlink;

    fn private_tempdir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    #[test]
    fn rejects_non_private_parent_symlink_parent_regular_file_and_symlink_socket() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let sock = agent_socket_path(dir.path());
        assert!(matches!(
            UnixJsonServer::bind(sock.clone(), UnixServerConfig::default(), |b| b.to_vec()),
            Err(UnixServerError::InvalidParentDir(_))
        ));

        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let real_parent = dir.path().join("real");
        std::fs::create_dir(&real_parent).unwrap();
        std::fs::set_permissions(&real_parent, std::fs::Permissions::from_mode(0o700)).unwrap();
        let link_parent = dir.path().join("link");
        symlink(&real_parent, &link_parent).unwrap();
        assert!(matches!(
            UnixJsonServer::bind(
                agent_socket_path(&link_parent),
                UnixServerConfig::default(),
                |b| b.to_vec()
            ),
            Err(UnixServerError::InvalidParentDir(_))
        ));

        let regular = agent_socket_path(dir.path());
        std::fs::write(&regular, b"do not delete").unwrap();
        assert!(matches!(
            UnixJsonServer::bind(regular.clone(), UnixServerConfig::default(), |b| b.to_vec()),
            Err(UnixServerError::UnsafeExistingPath(_))
        ));
        assert_eq!(std::fs::read(&regular).unwrap(), b"do not delete");
        std::fs::remove_file(&regular).unwrap();

        let victim = dir.path().join("victim.txt");
        std::fs::write(&victim, b"keep").unwrap();
        symlink(&victim, &regular).unwrap();
        assert!(matches!(
            UnixJsonServer::bind(regular.clone(), UnixServerConfig::default(), |b| b.to_vec()),
            Err(UnixServerError::UnsafeExistingPath(_))
        ));
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
    }

    #[test]
    fn binds_0600_replaces_stale_socket_handles_roundtrip_and_unlinks_inode_safely() {
        let dir = private_tempdir();
        let sock = agent_socket_path(dir.path());

        let stale = UnixListener::bind(&sock).unwrap();
        drop(stale);
        assert!(sock.exists());

        let server = UnixJsonServer::bind(sock.clone(), UnixServerConfig::default(), |req| {
            let mut out = b"{\"echo\":".to_vec();
            out.extend_from_slice(req);
            out.push(b'}');
            out
        })
        .unwrap();

        let meta = std::fs::symlink_metadata(&sock).unwrap();
        assert!(meta.file_type().is_socket());
        assert_eq!(meta.mode() & 0o777, 0o600);

        let transport = agent_client_transport(dir.path());
        let reply = transport.exchange_concurrent(br#"{"ok":true}"#).unwrap();
        assert_eq!(reply, br#"{"echo":{"ok":true}}"#);

        drop(server);
        assert!(
            !sock.exists(),
            "clean shutdown must unlink its own bound socket"
        );
    }

    #[test]
    fn drop_does_not_unlink_replacement_socket_with_different_inode() {
        let dir = private_tempdir();
        let sock = agent_socket_path(dir.path());

        let server_one = UnixJsonServer::bind(sock.clone(), UnixServerConfig::default(), |_| {
            b"{}".to_vec()
        })
        .unwrap();
        let server_two = UnixJsonServer::bind(sock.clone(), UnixServerConfig::default(), |_| {
            b"{\"v\":2}".to_vec()
        })
        .unwrap();

        drop(server_one);
        assert!(
            sock.exists(),
            "dropping superseded server must not remove replacement socket"
        );
        let reply = agent_client_transport(dir.path())
            .exchange_concurrent(b"{}")
            .unwrap();
        assert_eq!(reply, br#"{"v":2}"#);

        drop(server_two);
        assert!(!sock.exists());
    }

    #[test]
    fn rejects_oversized_and_embedded_newline_frames_without_crashing_server() {
        let dir = private_tempdir();
        let sock = agent_socket_path(dir.path());
        let cfg = UnixServerConfig {
            request_limit: 32,
            response_limit: 1024,
            io_timeout: Duration::from_secs(1),
            max_concurrent_connections: 8,
        };
        let _server = UnixJsonServer::bind(sock.clone(), cfg, |_| {
            b"{\"api_version\":2,\"ok\":true}".to_vec()
        })
        .unwrap();

        {
            let mut raw = UnixStream::connect(&sock).unwrap();
            raw.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
            raw.write_all(&[b'a'; 64]).unwrap();
            raw.write_all(b"\n").unwrap();
            let mut resp = String::new();
            raw.read_to_string(&mut resp).unwrap();
            let parsed: AgentRpcResponse = serde_json::from_str(resp.trim()).unwrap();
            assert!(!parsed.ok);
            assert_eq!(
                parsed.error.as_ref().unwrap().code,
                AgentErrorCode::InvalidRequest
            );
        }

        {
            let mut raw = UnixStream::connect(&sock).unwrap();
            raw.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
            raw.write_all(b"{}\n{}\n").unwrap();
            let mut resp = String::new();
            raw.read_to_string(&mut resp).unwrap();
            let parsed: AgentRpcResponse = serde_json::from_str(resp.trim()).unwrap();
            assert!(!parsed.ok);
            assert_eq!(
                parsed.error.as_ref().unwrap().code,
                AgentErrorCode::InvalidRequest
            );
        }

        let healthy = agent_client_transport(dir.path())
            .exchange_concurrent(b"{}")
            .unwrap();
        assert_eq!(healthy, br#"{"api_version":2,"ok":true}"#);
    }
}
