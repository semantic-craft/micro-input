use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Condvar, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};

use mi_core::agent_gateway::{
    handle_request_at, CONFIRM_TOKEN_TTL, DENIED_INTENTS, EXTERNAL_TEXT_MAX_CHARS,
    TRUST_UNTRUSTED_EXTERNAL,
};
use mi_core::{FourAppLiveCandidate, FourAppSessionKind, WorkbenchCommand, WorkbenchStore};
use mi_ipc::agent_protocol::{
    agent_client_transport, agent_socket_path, call_agent_rpc, AgentActRequest, AgentErrorCode,
    AgentQuery, AgentQueryTarget, AgentRpcOp, AgentRpcRequest, AgentRpcResponse, AgentSection,
    AllowTier, AGENT_API_VERSION, AGENT_REQUEST_LIMIT,
};
use mi_model::draft::Action;
use mi_model::navigation_history::NavigationPlace;
use serde_json::{json, Value};

struct LiveStoreHarness {
    _tempdir: tempfile::TempDir,
    doc_dir: PathBuf,
    wake: Arc<(Mutex<bool>, Condvar)>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<WorkbenchStore>>,
}

impl LiveStoreHarness {
    fn start() -> Self {
        Self::start_with_setup(|_| {})
    }

    fn start_with_setup(setup: impl FnOnce(&mut WorkbenchStore) + Send + 'static) -> Self {
        let tempdir = tempfile::tempdir().expect("tempdir");
        let doc_dir = tempdir.path().to_path_buf();
        let wake = Arc::new((Mutex::new(false), Condvar::new()));
        let stop = Arc::new(AtomicBool::new(false));

        let ready = Arc::new((Mutex::new(false), Condvar::new()));
        let ready_worker = Arc::clone(&ready);
        let wake_worker = Arc::clone(&wake);
        let stop_worker = Arc::clone(&stop);
        let dir_worker = doc_dir.clone();

        let handle = thread::spawn(move || {
            let mut store = WorkbenchStore::open_isolated(&dir_worker).expect("open isolated");
            setup(&mut store);
            let wake_cb = Arc::clone(&wake_worker);
            store.set_wake_callback(Some(Arc::new(move || {
                let (lock, cvar) = &*wake_cb;
                *lock.lock().unwrap() = true;
                cvar.notify_one();
            })));
            {
                let (lock, cvar) = &*ready_worker;
                *lock.lock().unwrap() = true;
                cvar.notify_one();
            }
            while !stop_worker.load(Ordering::Acquire) {
                let (lock, cvar) = &*wake_worker;
                let mut signaled = lock.lock().unwrap();
                while !*signaled && !stop_worker.load(Ordering::Acquire) {
                    let (guard, _) = cvar
                        .wait_timeout(signaled, Duration::from_millis(50))
                        .unwrap();
                    signaled = guard;
                }
                *signaled = false;
                drop(signaled);
                if stop_worker.load(Ordering::Acquire) {
                    break;
                }
                store.poll_hardware_events();
            }
            store
        });

        let (lock, cvar) = &*ready;
        let mut is_ready = lock.lock().unwrap();
        while !*is_ready {
            is_ready = cvar.wait(is_ready).unwrap();
        }

        Self {
            _tempdir: tempdir,
            doc_dir,
            wake,
            stop,
            handle: Some(handle),
        }
    }

    fn call(&self, op: AgentRpcOp) -> AgentRpcResponse {
        let transport = agent_client_transport(&self.doc_dir);
        call_agent_rpc(&transport, &AgentRpcRequest::new(op)).expect("agent rpc roundtrip")
    }

    fn into_store(mut self) -> WorkbenchStore {
        self.stop.store(true, Ordering::Release);
        {
            let (lock, cvar) = &*self.wake;
            *lock.lock().unwrap() = true;
            cvar.notify_one();
        }
        self.handle.take().unwrap().join().unwrap()
    }
}

impl Drop for LiveStoreHarness {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        {
            let (lock, cvar) = &*self.wake;
            *lock.lock().unwrap() = true;
            cvar.notify_one();
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn act_req(
    intent: &str,
    args: Value,
    expected_revision: Option<u64>,
    dry_run: bool,
    confirm_token: Option<String>,
) -> AgentRpcOp {
    AgentRpcOp::Act(AgentActRequest {
        intent: intent.into(),
        args,
        expected_revision,
        dry_run,
        confirm_token,
    })
}

mod background;
mod editing;
mod protocol;
