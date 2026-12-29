use super::*;
use crate::store::antigravity_daemon::poll_antigravity_daemon_candidates;

fn candidate(id: &str, watermark: &str) -> FourAppLiveCandidate {
    FourAppLiveCandidate {
        place: NavigationPlace::antigravity(id, "/workspace"),
        title: id.into(),
        phase: FourAppSessionKind::BlueDotCompleted,
        watermark: watermark.into(),
        last_modified_ms: 5000,
        last_user_view_ms: 0,
        updated_at_ms: 5000,
        status_detail: None,
    }
}
fn catalog(candidates: Vec<FourAppLiveCandidate>, hub: &str) -> NavigationCatalog {
    NavigationCatalog {
        instance: CatalogInstance::Antigravity(AntigravityInstance {
            hub: hub.into(),
            pid: 1,
            ui_port: 12,
            http_port: 13,
        }),
        observed_at: mi_test_support::epoch(),
        candidates,
        project_ids: BTreeMap::new(),
        frontmost_acknowledged: None,
    }
}
fn store() -> (tempfile::TempDir, WorkbenchStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    (dir, store)
}
// Each successful send leaves one signal. Only the store drains the intent channel.
fn wait_for_intent(store: &WorkbenchStore) {
    store
        .session_navigation
        .sent_intents
        .recv_timeout(Duration::from_secs(2))
        .expect("physical navigation intent");
}

fn worker(
    store: &mut WorkbenchStore,
) -> mpsc::Receiver<(
    NavigationPlace,
    mpsc::SyncSender<Result<NavigationPlace, String>>,
)> {
    let (tx, rx) = mpsc::channel();
    store.session_navigation.test_worker = Some(Box::new(move |place, reply| {
        tx.send((place, reply)).unwrap();
    }));
    rx
}

mod catalog;
fn codex_obs(
    thread_id: &str,
    host_id: &str,
    title: &str,
    status: mi_macos::CodexObservedStatus,
    updated_at_ms: u64,
    watermark: &str,
) -> mi_macos::CodexThreadObservation {
    mi_macos::CodexThreadObservation {
        thread_id: thread_id.to_string(),
        host_id: host_id.to_string(),
        display_title: title.to_string(),
        workspace_path: "/work/codex-repo".to_string(),
        status,
        updated_at_ms,
        watermark: watermark.to_string(),
    }
}

mod board_routing;
mod codex;
mod source_switch;
