use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::{self, DirBuilder, File},
    io::{self, Read},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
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
    events: VecDeque<Activation>,
}

pub struct UserCommandReceiver {
    generation: String,
    path: PathBuf,
    queue: Arc<Mutex<Queue>>,
    wake: Arc<Condvar>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    arm_requests: std::sync::mpsc::Sender<std::sync::mpsc::SyncSender<Result<(), String>>>,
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
        socket.set_read_timeout(Some(Duration::from_secs(5)))?;
        let queue = Arc::new(Mutex::new(Queue::default()));
        let wake = Arc::new(Condvar::new());
        let stop = Arc::new(AtomicBool::new(false));
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(0);
        let (arm_requests, arm_rx) =
            std::sync::mpsc::channel::<std::sync::mpsc::SyncSender<Result<(), String>>>();
        let worker = {
            let generation = generation.clone();
            let queue = Arc::clone(&queue);
            let wake = Arc::clone(&wake);
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                let _ = started_tx.send(());
                let mut bytes = [0; MAX_DATAGRAM + 1];
                while !stop.load(Ordering::Acquire) {
                    if let Ok(reply) = arm_rx.try_recv() {
                        let result = (|| {
                            socket.set_nonblocking(true).map_err(|e| e.to_string())?;
                            while socket.recv(&mut bytes).is_ok() {}
                            socket.set_nonblocking(false).map_err(|e| e.to_string())?;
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
                    let size = match socket.recv(&mut bytes) {
                        Ok(size) => size,
                        Err(error)
                            if matches!(
                                error.kind(),
                                io::ErrorKind::WouldBlock
                                    | io::ErrorKind::TimedOut
                                    | io::ErrorKind::Interrupted
                            ) =>
                        {
                            continue
                        }
                        Err(_) => {
                            invalidate(&queue, &wake, "输入接收器已断开");
                            break;
                        }
                    };
                    if size > MAX_DATAGRAM {
                        continue;
                    }
                    let Ok(payload) = serde_json::from_slice::<ActivationPayload>(&bytes[..size])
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
            worker: Some(worker),
            arm_requests,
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
        let _ = UnixDatagram::unbound().and_then(|socket| socket.send_to(&[], &self.path));
        rx.recv_timeout(Duration::from_secs(1))
            .map_err(|_| "输入启动屏障超时")?
    }

    pub fn invalidate(&self, reason: &str) {
        invalidate(&self.queue, &self.wake, reason);
    }

    pub fn wake_waiters(&self) {
        let _guard = self.queue.lock().unwrap();
        self.wake.notify_all();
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
        let mut queue = self.queue.lock().unwrap();
        if let Some(event) = Self::pop_next_locked(&mut queue)? {
            return Ok(Some(event));
        }
        if timeout.is_zero() || self.stop.load(Ordering::Acquire) {
            return Ok(None);
        }
        let (mut queue, _) = self.wake.wait_timeout(queue, timeout).unwrap();
        Self::pop_next_locked(&mut queue)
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
    wake.notify_all();
}

impl Drop for UserCommandReceiver {
    fn drop(&mut self) {
        self.invalidate("接收器已关闭");
        self.stop.store(true, Ordering::Release);
        let _ = UnixDatagram::unbound().and_then(|socket| socket.send_to(&[], &self.path));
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
    fn settle() {
        thread::sleep(Duration::from_millis(30));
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
            serde_json::to_value(ActivationPayload::new(receiver.generation(), 12)).unwrap();
        send(&receiver, valid.clone());
        settle();
        assert!(receiver.take().unwrap().is_empty());
        receiver.arm().unwrap();
        for invalid in [
            serde_json::json!({"version":1,"generation":next.generation(),"control":12,"action":"Activate"}),
            serde_json::json!({"version":1,"generation":receiver.generation(),"control":60,"action":"Activate"}),
            serde_json::json!({"version":1,"generation":receiver.generation(),"control":12,"action":"Activate","command":"anything"}),
        ] {
            send(&receiver, invalid);
        }
        send(&receiver, valid);
        settle();
        let events = receiver.take().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].control, 12);
        assert_eq!(events[0].received_sequence, 1);
        receiver.invalidate("test generation ended");
        send(
            &receiver,
            serde_json::to_value(ActivationPayload::new(receiver.generation(), 12)).unwrap(),
        );
        settle();
        assert!(receiver.take().is_err());
        assert!(receiver.arm().is_err());
    }

    #[test]
    fn receiver_drops_overflow_without_replay() {
        let receiver = UserCommandReceiver::bind().unwrap();
        receiver.arm().unwrap();
        for _ in 0..=MAX_PENDING {
            send(
                &receiver,
                serde_json::to_value(ActivationPayload::new(receiver.generation(), 0)).unwrap(),
            );
        }
        settle();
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
        settle();
        assert!(receiver
            .take_at(Instant::now() + MAX_AGE)
            .unwrap()
            .is_empty());
        assert!(receiver.failure().is_none());
        send(
            &receiver,
            serde_json::to_value(ActivationPayload::new(receiver.generation(), 1)).unwrap(),
        );
        settle();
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
            settle();
            {
                let mut queue = receiver.queue.lock().unwrap();
                for event in queue.events.iter_mut().take(2) {
                    event.received_at = Instant::now() - MAX_AGE - Duration::from_secs(1);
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
        settle();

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
}
