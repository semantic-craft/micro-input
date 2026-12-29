use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::{self, DirBuilder, File},
    io::{self, Read},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        io::{AsRawFd, RawFd},
        net::UnixDatagram,
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const MAX_DATAGRAM: usize = 256;
const MAX_PENDING: usize = 32;
const MAX_AGE: Duration = Duration::from_secs(2);

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

const POLLIN: i16 = 0x0001;
const F_GETFD: i32 = 1;
const F_SETFD: i32 = 2;
const FD_CLOEXEC: i32 = 1;
const F_GETFL: i32 = 3;
const F_SETFL: i32 = 4;
#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x0004;
#[cfg(not(target_os = "macos"))]
const O_NONBLOCK: i32 = 0x0800;

extern "C" {
    fn pipe(fds: *mut i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn poll(fds: *mut PollFd, nfds: u32, timeout: i32) -> i32;
    fn read(fd: i32, buf: *mut std::ffi::c_void, count: usize) -> isize;
    fn write(fd: i32, buf: *const std::ffi::c_void, count: usize) -> isize;
    fn close(fd: i32) -> i32;
}

struct WakePipe {
    read_fd: RawFd,
    write_fd: RawFd,
}

impl WakePipe {
    fn new() -> io::Result<Self> {
        let mut fds = [-1i32; 2];
        if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        for &fd in &fds {
            let flags = unsafe { fcntl(fd, F_GETFD) };
            if flags >= 0 {
                let _ = unsafe { fcntl(fd, F_SETFD, flags | FD_CLOEXEC) };
            }
            let status = unsafe { fcntl(fd, F_GETFL) };
            if status >= 0 {
                let _ = unsafe { fcntl(fd, F_SETFL, status | O_NONBLOCK) };
            }
        }
        Ok(Self {
            read_fd: fds[0],
            write_fd: fds[1],
        })
    }

    fn read_fd(&self) -> RawFd {
        self.read_fd
    }

    fn signal(&self) {
        let byte = 1u8;
        let _ = unsafe { write(self.write_fd, (&byte as *const u8).cast(), 1) };
    }

    fn drain(&self) {
        let mut buf = [0u8; 64];
        while unsafe { read(self.read_fd, buf.as_mut_ptr().cast(), buf.len()) } > 0 {}
    }
}

impl Drop for WakePipe {
    fn drop(&mut self) {
        unsafe {
            let _ = close(self.read_fd);
            let _ = close(self.write_fd);
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ActivationPayload {
    pub version: u8,
    pub generation: String,
    pub control: u8,
    pub action: ActivationKind,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub released: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum ActivationKind {
    Activate,
}

impl ActivationPayload {
    pub fn new(generation: &str, control: u8) -> Self {
        Self {
            version: 1,
            generation: generation.into(),
            control,
            action: ActivationKind::Activate,
            released: false,
        }
    }

    pub fn new_release(generation: &str, control: u8) -> Self {
        Self {
            version: 1,
            generation: generation.into(),
            control,
            action: ActivationKind::Activate,
            released: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Activation {
    pub control: u8,
    pub layer_override: Option<u8>,
    pub released: bool,
    pub generation: String,
    pub received_sequence: u64,
    pub received_at: Instant,
}

impl Activation {
    pub fn is_expired_at(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.received_at) > MAX_AGE
    }
}

#[derive(Default)]
struct Queue {
    armed: bool,
    failure: Option<String>,
    sequence: u64,
    wake_epoch: u64,
    events: VecDeque<Activation>,
}

pub struct UserCommandReceiver {
    generation: String,
    path: PathBuf,
    queue: Arc<Mutex<Queue>>,
    wake: Arc<Condvar>,
    stop: Arc<AtomicBool>,
    wake_pipe: Arc<WakePipe>,
    worker: Option<JoinHandle<()>>,
    arm_requests: std::sync::mpsc::Sender<std::sync::mpsc::SyncSender<Result<(), String>>>,
    #[cfg(any(test, feature = "test-util"))]
    sync_requests: std::sync::mpsc::Sender<std::sync::mpsc::SyncSender<()>>,
}

impl UserCommandReceiver {
    pub fn bind_default() -> io::Result<Self> {
        let receiver = Self::bind()?;
        sweep_empty_socket_dirs_in(
            Path::new("/tmp"),
            receiver.path.parent(),
            Duration::from_secs(5),
        );
        Ok(receiver)
    }

    pub fn bind() -> io::Result<Self> {
        let mut random = [0_u8; 16];
        File::open("/dev/urandom")?.read_exact(&mut random)?;
        let generation: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let directory = Path::new("/tmp").join(format!("micro-input-{generation}"));
        DirBuilder::new().mode(0o700).create(&directory)?;
        let path = directory.join("in");
        let socket = match UnixDatagram::bind(&path) {
            Ok(socket) => socket,
            Err(error) => {
                let _ = fs::remove_dir(&directory);
                return Err(error);
            }
        };
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        socket.set_nonblocking(true)?;
        let wake_pipe = match WakePipe::new() {
            Ok(pipe) => Arc::new(pipe),
            Err(error) => {
                let _ = fs::remove_file(&path);
                let _ = fs::remove_dir(&directory);
                return Err(error);
            }
        };
        let queue = Arc::new(Mutex::new(Queue::default()));
        let wake = Arc::new(Condvar::new());
        let stop = Arc::new(AtomicBool::new(false));
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(0);
        let (arm_requests, arm_rx) =
            std::sync::mpsc::channel::<std::sync::mpsc::SyncSender<Result<(), String>>>();
        #[cfg(any(test, feature = "test-util"))]
        let (sync_requests, sync_rx) =
            std::sync::mpsc::channel::<std::sync::mpsc::SyncSender<()>>();
        let worker = {
            let generation = generation.clone();
            let queue = Arc::clone(&queue);
            let wake = Arc::clone(&wake);
            let stop = Arc::clone(&stop);
            let wake_pipe = Arc::clone(&wake_pipe);
            thread::spawn(move || {
                let _ = started_tx.send(());
                let mut bytes = [0; MAX_DATAGRAM + 1];
                while !stop.load(Ordering::Acquire) {
                    while let Ok(reply) = arm_rx.try_recv() {
                        let result = (|| {
                            while socket.recv(&mut bytes).is_ok() {}
                            let mut pending = queue.lock().unwrap();
                            if let Some(error) = &pending.failure {
                                return Err(error.clone());
                            }
                            pending.events.clear();
                            pending.armed = true;
                            Ok(())
                        })();
                        let _ = reply.send(result);
                    }
                    let mut fds = [
                        PollFd {
                            fd: socket.as_raw_fd(),
                            events: POLLIN,
                            revents: 0,
                        },
                        PollFd {
                            fd: wake_pipe.read_fd(),
                            events: POLLIN,
                            revents: 0,
                        },
                    ];
                    let rc = unsafe { poll(fds.as_mut_ptr(), fds.len() as u32, -1) };
                    if rc < 0 {
                        let err = io::Error::last_os_error();
                        if err.kind() == io::ErrorKind::Interrupted {
                            continue;
                        }
                        invalidate(&queue, &wake, "输入接收器已断开");
                        break;
                    }
                    #[cfg(any(test, feature = "test-util"))]
                    let mut sync_replies = Vec::new();
                    if (fds[1].revents & POLLIN) != 0 {
                        wake_pipe.drain();
                        #[cfg(not(any(test, feature = "test-util")))]
                        continue;
                        #[cfg(any(test, feature = "test-util"))]
                        {
                            // A request arriving after WouldBlock needs its own drain.
                            sync_replies.extend(sync_rx.try_iter());
                            if sync_replies.is_empty() {
                                continue;
                            }
                        }
                    } else if (fds[0].revents & POLLIN) == 0 {
                        continue;
                    }
                    loop {
                        let size = match socket.recv(&mut bytes) {
                            Ok(size) => size,
                            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                            Err(error)
                                if matches!(
                                    error.kind(),
                                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                                ) =>
                            {
                                break
                            }
                            Err(_) => {
                                invalidate(&queue, &wake, "输入接收器已断开");
                                return;
                            }
                        };
                        if size > MAX_DATAGRAM {
                            continue;
                        }
                        let Ok(payload) =
                            serde_json::from_slice::<ActivationPayload>(&bytes[..size])
                        else {
                            continue;
                        };
                        if payload.version != 1
                            || payload.generation != generation
                            || payload.control >= 60
                        {
                            continue;
                        }
                        let mut pending = queue.lock().unwrap();
                        if !pending.armed || pending.failure.is_some() {
                            continue;
                        }
                        if pending.events.len() == MAX_PENDING {
                            pending.events.clear();
                            pending.armed = false;
                            pending.failure = Some("输入积压，已暂停；请重新连接".into());
                            wake.notify_all();
                            continue;
                        }
                        pending.sequence += 1;
                        let received_sequence = pending.sequence;
                        pending.events.push_back(Activation {
                            control: payload.control,
                            layer_override: None,
                            released: payload.released,
                            generation: generation.clone(),
                            received_sequence,
                            received_at: Instant::now(),
                        });
                        wake.notify_one();
                    }
                    #[cfg(any(test, feature = "test-util"))]
                    for reply in sync_replies {
                        let _ = reply.send(());
                    }
                }
            })
        };
        started_rx
            .recv()
            .map_err(|_| io::Error::other("receiver did not start"))?;
        Ok(Self {
            generation,
            path,
            queue,
            wake,
            stop,
            wake_pipe,
            worker: Some(worker),
            arm_requests,
            #[cfg(any(test, feature = "test-util"))]
            sync_requests,
        })
    }

    pub fn generation(&self) -> &str {
        &self.generation
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn arm(&self) -> Result<(), String> {
        let (tx, rx) = std::sync::mpsc::sync_channel(0);
        self.arm_requests.send(tx).map_err(|_| "输入线程已退出")?;
        self.wake_pipe.signal();
        rx.recv_timeout(Duration::from_secs(1))
            .map_err(|_| "输入启动屏障超时")?
    }

    /// Wait until the worker has processed all datagrams sent before this call.
    #[cfg(any(test, feature = "test-util"))]
    pub fn sync_worker(&self) {
        let (tx, rx) = std::sync::mpsc::sync_channel(0);
        self.sync_requests.send(tx).expect("receiver worker exited");
        self.wake_pipe.signal();
        rx.recv_timeout(Duration::from_secs(2))
            .expect("receiver did not drain datagrams");
    }

    pub fn invalidate(&self, reason: &str) {
        invalidate(&self.queue, &self.wake, reason);
    }

    pub fn wake_waiters(&self) {
        let mut queue = self.queue.lock().unwrap();
        queue.wake_epoch = queue.wake_epoch.wrapping_add(1);
        self.wake.notify_all();
    }

    pub fn wake_epoch(&self) -> u64 {
        self.queue.lock().unwrap().wake_epoch
    }

    pub fn is_retired(&self) -> bool {
        self.stop.load(Ordering::Acquire) || self.queue.lock().unwrap().failure.is_some()
    }

    pub fn push_vendor_activation(&self, control: u8) -> bool {
        if control >= 60 {
            return false;
        }
        self.push_activation(control, None, false)
    }

    pub fn push_vendor_release(&self, control: u8) -> bool {
        if control >= 60 {
            return false;
        }
        self.push_activation(control, None, true)
    }

    pub fn push_layer1_vendor_activation(&self, slot: u8) -> bool {
        if slot >= 20 {
            return false;
        }
        self.push_activation(slot, Some(1), false)
    }

    pub fn push_layer1_vendor_release(&self, slot: u8) -> bool {
        if slot >= 20 {
            return false;
        }
        self.push_activation(slot, Some(1), true)
    }

    fn push_activation(&self, control: u8, layer_override: Option<u8>, released: bool) -> bool {
        if self.stop.load(Ordering::Acquire) {
            return false;
        }
        let mut pending = self.queue.lock().unwrap();
        if !pending.armed || pending.failure.is_some() || pending.events.len() >= MAX_PENDING {
            return false;
        }
        pending.sequence += 1;
        let received_sequence = pending.sequence;
        pending.events.push_back(Activation {
            control,
            layer_override,
            released,
            generation: self.generation.clone(),
            received_sequence,
            received_at: Instant::now(),
        });
        self.wake.notify_one();
        true
    }

    pub fn failure(&self) -> Option<String> {
        self.queue.lock().unwrap().failure.clone()
    }

    pub fn take(&self) -> Result<Vec<Activation>, String> {
        self.take_at(Instant::now())
    }

    pub fn next(&self) -> Result<Option<Activation>, String> {
        let mut queue = self.queue.lock().unwrap();
        Self::pop_next_locked(&mut queue)
    }

    pub fn next_timeout(&self, timeout: Duration) -> Result<Option<Activation>, String> {
        self.next_wait(Some(timeout))
    }

    pub fn next_wait(&self, timeout: Option<Duration>) -> Result<Option<Activation>, String> {
        self.next_wait_inner(None, timeout)
    }

    pub fn next_wait_since(
        &self,
        seen_wake_epoch: u64,
        timeout: Option<Duration>,
    ) -> Result<Option<Activation>, String> {
        self.next_wait_inner(Some(seen_wake_epoch), timeout)
    }

    fn next_wait_inner(
        &self,
        seen_wake_epoch: Option<u64>,
        timeout: Option<Duration>,
    ) -> Result<Option<Activation>, String> {
        let mut queue = self.queue.lock().unwrap();
        if let Some(event) = Self::pop_next_locked(&mut queue)? {
            return Ok(Some(event));
        }
        if self.stop.load(Ordering::Acquire) {
            return Ok(None);
        }
        if seen_wake_epoch.is_some_and(|seen| queue.wake_epoch != seen) {
            return Ok(None);
        }
        match timeout {
            Some(duration) => {
                if duration.is_zero() {
                    return Ok(None);
                }
                let (mut queue, _) = self.wake.wait_timeout(queue, duration).unwrap();
                Self::pop_next_locked(&mut queue)
            }
            None => {
                let mut queue = self.wake.wait(queue).unwrap();
                Self::pop_next_locked(&mut queue)
            }
        }
    }

    fn pop_next_locked(queue: &mut Queue) -> Result<Option<Activation>, String> {
        if let Some(error) = &queue.failure {
            return Err(error.clone());
        }
        let now = Instant::now();
        while queue
            .events
            .front()
            .is_some_and(|event| event.is_expired_at(now))
        {
            queue.events.pop_front();
        }
        Ok(queue.events.pop_front())
    }

    fn take_at(&self, now: Instant) -> Result<Vec<Activation>, String> {
        let mut queue = self.queue.lock().unwrap();
        if let Some(failure) = &queue.failure {
            return Err(failure.clone());
        }
        while queue
            .events
            .front()
            .is_some_and(|event| event.is_expired_at(now))
        {
            queue.events.pop_front();
        }
        Ok(queue.events.drain(..).collect())
    }
}

fn current_euid() -> u32 {
    extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: POSIX `geteuid` takes no arguments and is always safe to call.
    unsafe { geteuid() }
}

fn sweep_empty_socket_dirs_in(root: &Path, skip: Option<&Path>, min_age: Duration) {
    let uid = current_euid();
    let now = std::time::SystemTime::now();
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if skip.is_some_and(|s| s == path.as_path()) {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("micro-input-") {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_dir() || meta.uid() != uid {
            continue;
        }
        if !min_age.is_zero() {
            let old_enough = meta
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age >= min_age);
            if !old_enough {
                continue;
            }
        }
        let _ = fs::remove_dir(&path);
    }
}

fn invalidate(queue: &Mutex<Queue>, wake: &Condvar, reason: &str) {
    let mut queue = queue.lock().unwrap();
    queue.events.clear();
    queue.armed = false;
    queue.failure = Some(reason.into());
    queue.wake_epoch = queue.wake_epoch.wrapping_add(1);
    wake.notify_all();
}

impl Drop for UserCommandReceiver {
    fn drop(&mut self) {
        self.invalidate("接收器已关闭");
        self.stop.store(true, Ordering::Release);
        self.wake_pipe.signal();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = fs::remove_file(&self.path);
        if let Some(parent) = self.path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(receiver: &UserCommandReceiver, value: serde_json::Value) {
        UnixDatagram::unbound()
            .unwrap()
            .send_to(&serde_json::to_vec(&value).unwrap(), receiver.path())
            .unwrap();
    }
    fn wait_for_queue(receiver: &UserCommandReceiver, count: usize) {
        let (q, timeout) = receiver
            .wake
            .wait_timeout_while(
                receiver.queue.lock().unwrap(),
                Duration::from_secs(2),
                |q| q.failure.is_none() && q.events.len() < count,
            )
            .unwrap();
        assert!(!timeout.timed_out(), "queue length {}", q.events.len());
    }

    #[test]
    fn receiver_is_private_strict_and_generation_bound() {
        let receiver = UserCommandReceiver::bind().unwrap();
        let next = UserCommandReceiver::bind().unwrap();
        assert_ne!(receiver.generation(), next.generation());
        assert!(receiver.path().as_os_str().len() < 104);
        assert_eq!(
            fs::metadata(receiver.path()).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(receiver.path().parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        let valid =
            serde_json::to_value(ActivationPayload::new(receiver.generation(), 13)).unwrap();
        send(&receiver, valid.clone());
        receiver.sync_worker();
        assert!(receiver.take().unwrap().is_empty());
        receiver.arm().unwrap();
        for invalid in [
            serde_json::json!({"version":1,"generation":next.generation(),"control":12,"action":"Activate"}),
            serde_json::json!({"version":1,"generation":receiver.generation(),"control":60,"action":"Activate"}),
            serde_json::json!({"version":1,"generation":receiver.generation(),"control":12,"action":"Activate","command":"anything"}),
        ] {
            send(&receiver, invalid);
        }
        send(&receiver, valid.clone());
        receiver.sync_worker();
        let events = receiver.take().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].control, 13);
        assert_eq!(events[0].received_sequence, 1);
        receiver.invalidate("test generation ended");
        send(&receiver, valid);
        receiver.sync_worker();
        assert!(receiver.take().is_err());
        assert!(receiver.arm().is_err());
    }

    #[test]
    fn receiver_drops_overflow_without_replay() {
        let receiver = UserCommandReceiver::bind().unwrap();
        receiver.arm().unwrap();
        let payload =
            serde_json::to_value(ActivationPayload::new(receiver.generation(), 0)).unwrap();
        // Fill the application queue without overflowing the kernel datagram buffer.
        for _ in 0..MAX_PENDING {
            send(&receiver, payload.clone());
            receiver.sync_worker();
        }
        assert!(receiver.failure().is_none());
        send(&receiver, payload);
        receiver.sync_worker();
        assert!(receiver.take().unwrap_err().contains("积压"));
        assert!(receiver.arm().is_err());
    }

    #[test]
    fn expired_clicks_do_not_disable_new_clicks() {
        let receiver = UserCommandReceiver::bind().unwrap();
        receiver.arm().unwrap();
        send(
            &receiver,
            serde_json::to_value(ActivationPayload::new(receiver.generation(), 0)).unwrap(),
        );
        wait_for_queue(&receiver, 1);
        let expired_at = receiver.queue.lock().unwrap().events[0].received_at
            + MAX_AGE
            + Duration::from_nanos(1);
        assert!(receiver.take_at(expired_at).unwrap().is_empty());
        assert!(receiver.failure().is_none());
        send(
            &receiver,
            serde_json::to_value(ActivationPayload::new(receiver.generation(), 1)).unwrap(),
        );
        wait_for_queue(&receiver, 1);
        assert_eq!(receiver.next().unwrap().unwrap().control, 1);
    }

    #[test]
    fn reads_preserve_fresh_clicks_after_an_expired_prefix() {
        for take_all in [false, true] {
            let receiver = UserCommandReceiver::bind().unwrap();
            receiver.arm().unwrap();
            for control in [0, 1, 2] {
                send(
                    &receiver,
                    serde_json::to_value(ActivationPayload::new(receiver.generation(), control))
                        .unwrap(),
                );
            }
            wait_for_queue(&receiver, 3);
            {
                let mut queue = receiver.queue.lock().unwrap();
                for event in queue.events.iter_mut().take(2) {
                    event.received_at -= MAX_AGE + Duration::from_secs(1);
                }
            }
            let events = if take_all {
                receiver.take().unwrap()
            } else {
                vec![receiver.next().unwrap().unwrap()]
            };
            assert_eq!(
                events.iter().map(|event| event.control).collect::<Vec<_>>(),
                vec![2]
            );
            assert!(receiver.next().unwrap().is_none());
            assert!(receiver.failure().is_none());
        }
    }

    #[test]
    fn drop_and_bind_sweep_remove_empty_socket_dirs_without_touching_live_receivers() {
        let root =
            std::env::temp_dir().join(format!("mi-socket-sweep-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let empty_stale = root.join("micro-input-stale-empty");
        let non_empty_live = root.join("micro-input-live");
        let unrelated_empty = root.join("other-empty");
        fs::create_dir_all(&empty_stale).unwrap();
        fs::create_dir_all(&non_empty_live).unwrap();
        fs::write(non_empty_live.join("in"), b"live").unwrap();
        fs::create_dir_all(&unrelated_empty).unwrap();

        sweep_empty_socket_dirs_in(&root, None, Duration::from_secs(60));
        assert!(empty_stale.exists());

        sweep_empty_socket_dirs_in(&root, None, Duration::ZERO);
        assert!(!empty_stale.exists());
        assert!(non_empty_live.exists());
        assert!(unrelated_empty.exists());
        let _ = fs::remove_dir_all(&root);

        let receiver = UserCommandReceiver::bind_default().unwrap();
        let parent = receiver.path().parent().unwrap().to_path_buf();
        assert!(parent.exists());
        drop(receiver);
        assert!(!parent.exists());
    }

    #[test]
    fn release_payload_roundtrips_and_press_payload_omits_released_field() {
        let receiver = UserCommandReceiver::bind().unwrap();
        receiver.arm().unwrap();
        let press =
            serde_json::to_value(ActivationPayload::new(receiver.generation(), 15)).unwrap();
        assert!(press.get("released").is_none());
        let release =
            serde_json::to_value(ActivationPayload::new_release(receiver.generation(), 15))
                .unwrap();
        assert_eq!(
            release.get("released"),
            Some(&serde_json::Value::Bool(true))
        );

        send(&receiver, press);
        send(&receiver, release);
        wait_for_queue(&receiver, 2);

        let events = receiver.take().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!((events[0].control, events[0].released), (15, false));
        assert_eq!((events[1].control, events[1].released), (15, true));

        assert!(receiver.push_layer1_vendor_activation(15));
        assert!(receiver.push_layer1_vendor_release(15));
        let l1_events = receiver.take().unwrap();
        assert_eq!(l1_events.len(), 2);
        assert_eq!(
            (
                l1_events[0].control,
                l1_events[0].layer_override,
                l1_events[0].released
            ),
            (15, Some(1), false)
        );
        assert_eq!(
            (
                l1_events[1].control,
                l1_events[1].layer_override,
                l1_events[1].released
            ),
            (15, Some(1), true)
        );
    }

    #[test]
    fn wake_waiters_before_next_wait_since_never_loses_wakeup() {
        let receiver = UserCommandReceiver::bind().unwrap();
        receiver.arm().unwrap();

        let captured_epoch = receiver.wake_epoch();
        receiver.wake_waiters();
        assert_ne!(receiver.wake_epoch(), captured_epoch);

        let started = mi_test_support::Latency::start();
        let waited = receiver
            .next_wait_since(captured_epoch, Some(Duration::from_secs(120)))
            .unwrap();
        assert!(waited.is_none());
        assert!(
            started.elapsed() < Duration::from_millis(50),
            "stale wake epoch must return immediately without sleeping, elapsed={:?}",
            started.elapsed()
        );

        let current_epoch = receiver.wake_epoch();
        let sleep_started = mi_test_support::Latency::start();
        let timed_out = receiver
            .next_wait_since(current_epoch, Some(Duration::from_millis(25)))
            .unwrap();
        assert!(timed_out.is_none());
        assert!(
            sleep_started.elapsed() >= Duration::from_millis(15),
            "matching wake epoch must wait until timeout, elapsed={:?}",
            sleep_started.elapsed()
        );
    }
}
