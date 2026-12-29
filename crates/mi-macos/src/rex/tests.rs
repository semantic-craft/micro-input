use super::*;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

struct StaticWindowGuard {
    observation: Mutex<WindowObservation>,
}

impl StaticWindowGuard {
    fn new(observation: WindowObservation) -> Self {
        Self {
            observation: Mutex::new(observation),
        }
    }

    fn set(&self, observation: WindowObservation) {
        *self.observation.lock().unwrap() = observation;
    }
}

impl RexWindowGuard for StaticWindowGuard {
    fn observe(&self, _pid: Option<i32>) -> WindowObservation {
        self.observation.lock().unwrap().clone()
    }
}

#[derive(Clone)]
struct MockBlockState {
    records: Vec<Value>,
    foreground_pid: Option<u32>,
    last_exit: Option<Value>,
}

#[derive(Clone)]
enum StopBehavior {
    TransitionToIdle,
    ChangeForegroundPid(u32),
    StayWorking,
}

#[derive(Clone)]
struct MockSessionState {
    session_id: String,
    label: String,
    active_window_id: String,
    windows: Vec<(String, String, String, Vec<String>)>,
}

struct MockRexState {
    instance_id: String,
    api_revision: u32,
    remote_control_enabled: bool,
    app_attached_sessions: Vec<String>,
    inspect_actions: Vec<Value>,
    keymap_actions: Vec<Value>,
    unsolicited_events_before_response: usize,
    sessions: Vec<MockSessionState>,
    blocks: HashMap<(String, String), MockBlockState>,
    stop_behavior: StopBehavior,
    recorded_requests: Vec<(String, Value)>,
}

impl Default for MockRexState {
    fn default() -> Self {
        Self {
            instance_id: "inst-1".into(),
            api_revision: 24,
            remote_control_enabled: true,
            app_attached_sessions: vec!["session:1".into()],
            inspect_actions: vec![
                json!({"name": "client.tab.new", "kind": "client"}),
                json!({"name": "client.navigate.back", "kind": "client"}),
                json!({"name": "session.select", "kind": "client"}),
            ],
            keymap_actions: Vec::new(),
            unsolicited_events_before_response: 0,
            sessions: vec![MockSessionState {
                session_id: "session:1".into(),
                label: "alpha".into(),
                active_window_id: "window:1".into(),
                windows: vec![(
                    "window:1".into(),
                    "main".into(),
                    "block:1".into(),
                    vec!["block:1".into()],
                )],
            }],
            blocks: HashMap::from([(
                ("session:1".into(), "block:1".into()),
                MockBlockState {
                    records: vec![json!({
                        "state": "idle",
                        "effective_app": "claude",
                        "updated_at": "2026-12-01T10:00:00Z"
                    })],
                    foreground_pid: Some(4242),
                    last_exit: None,
                },
            )]),
            stop_behavior: StopBehavior::TransitionToIdle,
            recorded_requests: Vec::new(),
        }
    }
}

struct MockRexServer {
    _dir: tempfile::TempDir,
    path: PathBuf,
    state: Arc<Mutex<MockRexState>>,
    stop: UnixStream,
    handle: Option<JoinHandle<()>>,
}

impl MockRexServer {
    fn start(initial: MockRexState) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server.sock");
        let listener = UnixListener::bind(&path).unwrap();

        let state = Arc::new(Mutex::new(initial));
        let (stop, shutdown) = UnixStream::pair().unwrap();
        let thread_state = Arc::clone(&state);
        let handle = std::thread::spawn(move || {
            let readable = |fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let mut sources = [
                readable(listener.as_raw_fd()),
                readable(shutdown.as_raw_fd()),
            ];
            loop {
                // SAFETY: both descriptors are owned by this thread until the loop exits.
                let rc = unsafe { libc::poll(sources.as_mut_ptr(), sources.len() as _, -1) };
                if rc < 0
                    && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
                {
                    continue;
                }
                if rc < 0 || sources[1].revents != 0 {
                    break;
                }
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                handle_mock_connection(&mut stream, &thread_state);
            }
        });
        Self {
            _dir: dir,
            path,
            state,
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for MockRexServer {
    fn drop(&mut self) {
        let _ = self.stop.shutdown(std::net::Shutdown::Write);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn sha1_accept_for_test(sec_key: &str) -> String {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;
    let mut input = sec_key.as_bytes().to_vec();
    input.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let bit_len = (input.len() as u64) * 8;
    input.push(0x80);
    while input.len() % 64 != 56 {
        input.push(0);
    }
    input.extend_from_slice(&bit_len.to_be_bytes());
    let mut w = [0u32; 80];
    for chunk in input.chunks_exact(64) {
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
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
    let mut digest = [0u8; 20];
    digest[0..4].copy_from_slice(&h0.to_be_bytes());
    digest[4..8].copy_from_slice(&h1.to_be_bytes());
    digest[8..12].copy_from_slice(&h2.to_be_bytes());
    digest[12..16].copy_from_slice(&h3.to_be_bytes());
    digest[16..20].copy_from_slice(&h4.to_be_bytes());
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in digest.chunks(3) {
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

fn ws_read_text(stream: &mut UnixStream) -> Option<String> {
    let mut header = [0u8; 2];
    stream.read_exact(&mut header).ok()?;
    let opcode = header[0] & 0x0F;
    if opcode == 0x8 {
        return None;
    }
    let len_code = header[1] & 0x7F;
    let len = match len_code {
        0..=125 => len_code as usize,
        126 => {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).ok()?;
            u16::from_be_bytes(ext) as usize
        }
        127 => {
            let mut ext = [0u8; 8];
            stream.read_exact(&mut ext).ok()?;
            u64::from_be_bytes(ext) as usize
        }
        _ => return None,
    };
    let mut mask = [0u8; 4];
    stream.read_exact(&mut mask).ok()?;
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).ok()?;
    for (i, byte) in payload.iter_mut().enumerate() {
        *byte ^= mask[i & 3];
    }
    String::from_utf8(payload).ok()
}

fn ws_write_text(stream: &mut UnixStream, text: &str) {
    let bytes = text.as_bytes();
    let mut frame = Vec::with_capacity(10 + bytes.len());
    frame.push(0x81);
    if bytes.len() <= 125 {
        frame.push(bytes.len() as u8);
    } else if bytes.len() <= u16::MAX as usize {
        frame.push(126);
        frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(bytes);
    let _ = stream.write_all(&frame);
    let _ = stream.flush();
}

fn handle_mock_connection(stream: &mut UnixStream, state: &Arc<Mutex<MockRexState>>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        let Ok(n) = stream.read(&mut chunk) else {
            return;
        };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let req = String::from_utf8_lossy(&buf[..header_end]);
    let key = req
        .split("\r\n")
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            k.eq_ignore_ascii_case("sec-websocket-key")
                .then(|| v.trim().to_owned())
        })
        .unwrap();
    let accept = sha1_accept_for_test(&key);
    let upgrade = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: rex.control.v1\r\n\r\n"
    );
    if stream.write_all(upgrade.as_bytes()).is_err() {
        return;
    }
    let Some(hello_raw) = ws_read_text(stream) else {
        return;
    };
    let hello: Value = serde_json::from_str(&hello_raw).unwrap();
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["api_revision"], 24);
    assert_eq!(hello["api_min_revision"], 24);

    let rev = state.lock().unwrap().api_revision;
    let welcome = json!({
        "type": "welcome",
        "protocol": "rex.control.v1",
        "api_revision": rev,
        "limits": {"max_message_bytes": 1_048_576},
    });
    ws_write_text(stream, &welcome.to_string());

    let mut seq = 0u64;
    while let Some(msg_raw) = ws_read_text(stream) {
        let msg: Value = serde_json::from_str(&msg_raw).unwrap();
        let id = msg["id"].as_str().unwrap().to_owned();
        let method = msg["method"].as_str().unwrap().to_owned();
        let payload = msg.get("payload").cloned().unwrap_or(Value::Null);

        let (events_to_emit, response_body) = {
            let mut guard = state.lock().unwrap();
            guard
                .recorded_requests
                .push((method.clone(), payload.clone()));
            let emit = guard.unsolicited_events_before_response;
            let reply = dispatch_mock_rpc(&mut guard, &method, &payload);
            (emit, reply)
        };

        for _ in 0..events_to_emit {
            seq += 1;
            let event = json!({
                "type": "event",
                "seq": seq,
                "payload": {"type": "session_view_changed", "payload": {"revision": seq}},
            });
            ws_write_text(stream, &event.to_string());
        }

        let resp = match response_body {
            Ok(result) => json!({
                "type": "response",
                "id": id,
                "seq": seq,
                "payload": result,
            }),
            Err((code, status, message)) => json!({
                "type": "response",
                "id": id,
                "seq": seq,
                "error": {
                    "code": code,
                    "status": status,
                    "message": message,
                },
            }),
        };
        ws_write_text(stream, &resp.to_string());
    }
}

fn dispatch_mock_rpc(
    state: &mut MockRexState,
    method: &str,
    payload: &Value,
) -> Result<Value, (&'static str, u16, &'static str)> {
    let uid = current_uid();
    match method {
        "server.status" => Ok(json!({
            "pid": 999,
            "instance_id": state.instance_id,
            "started_at": "2026-12-01T09:00:00Z",
            "exit_empty": false,
            "session_count": state.sessions.len(),
            "config": {"generation": 1, "hash": ""},
        })),
        "client.list" => Ok(json!({
            "clients": [
                {
                    "client_id": "client:rex-app",
                    "info": {
                        "kind": "app",
                        "platform": "macos",
                        "name": "Rex.app",
                        "version": "0.1.0",
                    },
                    "principal": {
                        "kind": "peer",
                        "transport": "unix",
                        "display": format!("uid {uid}"),
                        "uid": uid,
                        "pid": 12345,
                    },
                    "connected_at": "2026-12-01T09:00:00Z",
                    "connection_state": "connected",
                    "session_ids": state.app_attached_sessions,
                }
            ]
        })),
        "client.inspect" => Ok(json!({
            "client": {"client_id": "client:rex-app"},
            "actions": state.inspect_actions,
        })),
        "client.keymap" => Ok(json!({
            "bindings": [],
            "diagnostics": [],
            "actions": state.keymap_actions,
            "config": {"path": "/tmp/init.lua", "exists": false, "generation": 1, "instance_id": state.instance_id, "hash": ""},
        })),
        "client.action" => Ok(json!({
            "result": {},
            "client_actions": [],
        })),
        "client.perform" => {
            if !state.remote_control_enabled {
                return Err((
                    "refused",
                    403,
                    "Rex.app is not accepting actions. Turn on Remote Control in its Settings under General.",
                ));
            }
            Ok(json!({"performed_by": "client:rex-app"}))
        }
        "session.attach_all" => {
            let sessions: Vec<Value> = state
                .sessions
                .iter()
                .map(|s| json!({"session_id": s.session_id, "label": s.label}))
                .collect();
            Ok(json!({"sessions": sessions}))
        }
        "session.view" => {
            let sid = payload["session_id"].as_str().unwrap_or("");
            let Some(session) = state.sessions.iter().find(|s| s.session_id == sid) else {
                return Err(("session_not_found", 404, "session not found"));
            };
            let windows: Vec<Value> = session
                .windows
                .iter()
                .map(|(wid, label, focused, block_ids)| {
                    let blocks: Vec<Value> = block_ids
                        .iter()
                        .map(|bid| {
                            json!({
                                "block_id": bid,
                                "creator_name": "com.superlogical.terminal",
                            })
                        })
                        .collect();
                    json!({
                        "window_id": wid,
                        "label": label,
                        "focused_block_id": focused,
                        "layers": [{
                            "layer_id": format!("layer:{wid}"),
                            "kind": "tiled",
                            "bounds": [0, 0, 1, 1],
                            "layout": null,
                            "blocks": blocks,
                        }],
                    })
                })
                .collect();
            Ok(json!({
                "revision": 1,
                "session_id": session.session_id,
                "label": session.label,
                "active_window_id": session.active_window_id,
                "windows": windows,
            }))
        }
        "session.focus_block" => {
            let sid = payload["session_id"].as_str().unwrap_or("");
            let bid = payload["block_id"].as_str().unwrap_or("");
            let Some(session) = state.sessions.iter_mut().find(|s| s.session_id == sid) else {
                return Err(("session_not_found", 404, "session not found"));
            };
            for (wid, _, focused, block_ids) in &mut session.windows {
                if block_ids.iter().any(|candidate| candidate == bid) {
                    *focused = bid.to_owned();
                    session.active_window_id = wid.clone();
                    return Ok(json!({"revision": 2}));
                }
            }
            Err(("not_found", 404, "block not found"))
        }
        "com.superlogical.terminal.program_status" => {
            let sid = payload["session_id"].as_str().unwrap_or("").to_owned();
            let bid = payload["block_id"].as_str().unwrap_or("").to_owned();
            let Some(block) = state.blocks.get(&(sid, bid)) else {
                return Err(("not_found", 404, "block not found"));
            };
            Ok(json!({"records": block.records}))
        }
        "com.superlogical.terminal.process" => {
            let sid = payload["session_id"].as_str().unwrap_or("").to_owned();
            let bid = payload["block_id"].as_str().unwrap_or("").to_owned();
            let Some(block) = state.blocks.get(&(sid, bid)) else {
                return Err(("not_found", 404, "block not found"));
            };
            Ok(json!({
                "last_exit": block.last_exit,
                "foreground": block.foreground_pid.map(|pid| json!({"pid": pid, "user_id": uid, "name": "claude"})),
            }))
        }
        "block.event" => {
            let sid = payload["session_id"].as_str().unwrap_or("").to_owned();
            let bid = payload["block_id"].as_str().unwrap_or("").to_owned();
            let ev_type = payload["event"]["type"].as_str().unwrap_or("");
            if ev_type == "key"
                && payload["event"]["payload"]["key"] == "key_c"
                && payload["event"]["payload"]["mods"] == "ctrl"
                && payload["event"]["payload"]["action"] == "release"
            {
                match state.stop_behavior {
                    StopBehavior::TransitionToIdle => {
                        if let Some(block) = state.blocks.get_mut(&(sid, bid)) {
                            block.records = vec![json!({
                                "state": "idle",
                                "effective_app": "claude",
                                "updated_at": "2026-12-01T10:05:00Z"
                            })];
                        }
                    }
                    StopBehavior::ChangeForegroundPid(new_pid) => {
                        if let Some(block) = state.blocks.get_mut(&(sid, bid)) {
                            block.foreground_pid = Some(new_pid);
                        }
                    }
                    StopBehavior::StayWorking => {}
                }
            }
            Ok(json!({}))
        }
        _ => Err(("method_not_found", 404, "unknown method")),
    }
}

#[test]
fn socket_path_resolution_honors_unix_scheme_and_rejects_remote_schemes() {
    let home = Some(PathBuf::from("/tmp/fake-home"));
    assert_eq!(
        resolve_rex_socket_path_from(None, home.clone()).unwrap(),
        PathBuf::from("/tmp/fake-home/Library/Application Support/rex/server.sock")
    );
    assert_eq!(
        resolve_rex_socket_path_from(
            Some("unix:///tmp/Application%20Support/rex/server.sock"),
            home.clone()
        )
        .unwrap(),
        PathBuf::from("/tmp/Application Support/rex/server.sock")
    );
    assert_eq!(
        resolve_rex_socket_path_from(Some("/tmp/custom-rex.sock"), home.clone()).unwrap(),
        PathBuf::from("/tmp/custom-rex.sock")
    );
    for bad in [
        "http://127.0.0.1:7297",
        "https://rex.tailnet.ts.net",
        "ssh://host/rex",
        "unix://relative/path.sock",
        "unix:///tmp/bad%ZZ.sock",
        "relative/server.sock",
    ] {
        assert_eq!(
            resolve_rex_socket_path_from(Some(bad), home.clone()).unwrap_err(),
            "blocked:rex_connection_unavailable"
        );
    }
}

#[test]
fn ax_window_classification_flags_overlays_and_settings() {
    assert_eq!(classify_ax_window(None), WindowObservation::Unavailable);
    assert_eq!(
        classify_ax_window(Some(PidFocusedWindow {
            role: Some("AXWindow".into()),
            subrole: Some("AXStandardWindow".into()),
            title: Some("alpha".into()),
            has_sheet: false,
        })),
        WindowObservation::StandardWindow {
            title: Some("alpha".into())
        }
    );
    for overlay in [
        PidFocusedWindow {
            role: Some("AXWindow".into()),
            subrole: Some("AXFloatingWindow".into()),
            title: Some("Command Palette".into()),
            has_sheet: false,
        },
        PidFocusedWindow {
            role: Some("AXWindow".into()),
            subrole: Some("AXDialog".into()),
            title: Some("Confirm".into()),
            has_sheet: false,
        },
        PidFocusedWindow {
            role: Some("AXWindow".into()),
            subrole: Some("AXStandardWindow".into()),
            title: Some("alpha".into()),
            has_sheet: true,
        },
        PidFocusedWindow {
            role: Some("AXWindow".into()),
            subrole: Some("AXStandardWindow".into()),
            title: Some("Settings".into()),
            has_sheet: false,
        },
    ] {
        assert_eq!(
            classify_ax_window(Some(overlay)),
            WindowObservation::OverlayActive
        );
    }
}

#[test]
fn handshake_revision_check_unsolicited_events_and_refused_remote_control() {
    let mut wrong_rev = MockRexState::default();
    wrong_rev.api_revision = 23;
    let bad_server = MockRexServer::start(wrong_rev);
    let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
        title: Some("alpha".into()),
    });
    let mut controls = RexControls::default();
    assert_eq!(
        controls
            .execute_on(&bad_server.path, &guard, "history-back", &|| true)
            .unwrap_err(),
        "blocked:rex_protocol_unsupported"
    );

    let mut refused_state = MockRexState::default();
    refused_state.remote_control_enabled = false;
    refused_state.unsolicited_events_before_response = 2;
    let refused_server = MockRexServer::start(refused_state);
    assert_eq!(
        controls
            .execute_on(&refused_server.path, &guard, "history-back", &|| true)
            .unwrap_err(),
        "blocked:rex_remote_control_disabled"
    );

    refused_server.state.lock().unwrap().remote_control_enabled = true;
    controls
        .execute_on(&refused_server.path, &guard, "scroll-up", &|| true)
        .unwrap();
    let reqs = refused_server
        .state
        .lock()
        .unwrap()
        .recorded_requests
        .clone();
    assert!(reqs.iter().any(|(method, payload)| {
        method == "client.perform"
            && payload["action"] == "client.scroll.lines"
            && payload["args"]["count"] == -3
    }));
}

#[test]
fn new_agent_uses_lua_action_when_declared_and_falls_back_to_new_tab() {
    let server = MockRexServer::start(MockRexState::default());
    let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
        title: Some("alpha".into()),
    });
    let mut controls = RexControls::default();

    controls
        .execute_on(&server.path, &guard, "new-agent", &|| true)
        .unwrap();
    {
        let reqs = &server.state.lock().unwrap().recorded_requests;
        assert!(reqs.iter().any(|(method, payload)| {
            method == "client.perform" && payload["action"] == "client.tab.new"
        }));
        assert!(!reqs.iter().any(|(method, _)| method == "client.action"));
    }

    {
        let mut st = server.state.lock().unwrap();
        st.recorded_requests.clear();
        st.inspect_actions
            .push(json!({"name": "new_agent", "kind": "lua"}));
    }
    controls
        .execute_on(&server.path, &guard, "new-agent", &|| true)
        .unwrap();
    {
        let reqs = &server.state.lock().unwrap().recorded_requests;
        assert!(reqs.iter().any(|(method, payload)| {
            method == "client.action"
                && payload["action"] == "new_agent"
                && payload["session_id"] == "session:1"
        }));
        assert!(!reqs.iter().any(|(method, payload)| {
            method == "client.perform" && payload["action"] == "client.tab.new"
        }));
    }

    {
        let mut st = server.state.lock().unwrap();
        st.recorded_requests.clear();
        st.inspect_actions
            .retain(|item| item["name"] != "new_agent");
        st.keymap_actions
            .push(json!({"name": "new_agent", "kind": "lua"}));
    }
    controls
        .execute_on(&server.path, &guard, "new-agent", &|| true)
        .unwrap();
    {
        let reqs = &server.state.lock().unwrap().recorded_requests;
        assert!(reqs.iter().any(|(method, payload)| {
            method == "client.action"
                && payload["action"] == "new_agent"
                && payload["session_id"] == "session:1"
        }));
    }
}

#[test]
fn next_attention_rotates_oldest_first_skips_plain_shells_and_handles_empty() {
    let mut initial = MockRexState::default();
    initial.sessions = vec![MockSessionState {
        session_id: "session:1".into(),
        label: "alpha".into(),
        active_window_id: "window:1".into(),
        windows: vec![
            (
                "window:1".into(),
                "shell".into(),
                "block:shell".into(),
                vec!["block:shell".into()],
            ),
            (
                "window:2".into(),
                "agent-done".into(),
                "block:done".into(),
                vec!["block:done".into()],
            ),
            (
                "window:3".into(),
                "agent-blocked".into(),
                "block:blocked".into(),
                vec!["block:blocked".into()],
            ),
            (
                "window:4".into(),
                "agent-error".into(),
                "block:error".into(),
                vec!["block:error".into()],
            ),
        ],
    }];
    initial.blocks = HashMap::from([
        (
            ("session:1".into(), "block:shell".into()),
            MockBlockState {
                records: vec![json!({
                    "state": "blocked",
                    "updated_at": "2026-12-01T09:00:00Z"
                })],
                foreground_pid: Some(1001),
                last_exit: None,
            },
        ),
        (
            ("session:1".into(), "block:done".into()),
            MockBlockState {
                records: vec![json!({
                    "state": "done",
                    "effective_app": "claude",
                    "updated_at": "2026-12-01T09:01:00Z"
                })],
                foreground_pid: Some(1002),
                last_exit: None,
            },
        ),
        (
            ("session:1".into(), "block:blocked".into()),
            MockBlockState {
                records: vec![json!({
                    "state": "blocked",
                    "effective_app": "codex",
                    "updated_at": "2026-12-01T09:02:00Z"
                })],
                foreground_pid: Some(1003),
                last_exit: None,
            },
        ),
        (
            ("session:1".into(), "block:error".into()),
            MockBlockState {
                records: vec![json!({
                    "state": "error",
                    "app": "opencode",
                    "updated_at": "2026-12-01T09:03:00Z"
                })],
                foreground_pid: Some(1004),
                last_exit: None,
            },
        ),
    ]);
    initial.remote_control_enabled = false;
    let server = MockRexServer::start(initial);
    let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
        title: Some("alpha".into()),
    });
    let mut controls = RexControls::default();

    for expected_window in ["window:2", "window:3", "window:4", "window:3", "window:4"] {
        controls
            .execute_on(&server.path, &guard, "next-attention", &|| true)
            .unwrap();
        assert_eq!(
            server.state.lock().unwrap().sessions[0].active_window_id,
            expected_window
        );
    }

    {
        let mut st = server.state.lock().unwrap();
        for block in st.blocks.values_mut() {
            block.records = vec![json!({
                "state": "idle",
                "effective_app": "claude",
                "updated_at": "2026-12-01T09:10:00Z"
            })];
        }
    }
    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "next-attention", &|| true)
            .unwrap_err(),
        "blocked:rex_attention_empty"
    );
}

#[test]
fn multi_session_ax_title_disambiguation_and_overlay_guard() {
    let mut initial = MockRexState::default();
    initial.app_attached_sessions = vec!["session:1".into(), "session:2".into()];
    initial.sessions = vec![
        MockSessionState {
            session_id: "session:1".into(),
            label: "alpha".into(),
            active_window_id: "window:1".into(),
            windows: vec![(
                "window:1".into(),
                "editor".into(),
                "block:1".into(),
                vec!["block:1".into()],
            )],
        },
        MockSessionState {
            session_id: "session:2".into(),
            label: "beta".into(),
            active_window_id: "window:2".into(),
            windows: vec![(
                "window:2".into(),
                "runner".into(),
                "block:2".into(),
                vec!["block:2".into()],
            )],
        },
    ];
    initial.blocks.insert(
        ("session:2".into(), "block:2".into()),
        MockBlockState {
            records: vec![json!({
                "state": "idle",
                "effective_app": "codex",
                "updated_at": "2026-12-01T10:00:00Z"
            })],
            foreground_pid: Some(5252),
            last_exit: None,
        },
    );
    let server = MockRexServer::start(initial);
    let guard = StaticWindowGuard::new(WindowObservation::Unavailable);
    let mut controls = RexControls::default();

    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "prompt:Continue", &|| true)
            .unwrap_err(),
        "blocked:rex_focus_ambiguous"
    );

    guard.set(WindowObservation::OverlayActive);
    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "prompt:Continue", &|| true)
            .unwrap_err(),
        "blocked:rex_overlay_active"
    );

    guard.set(WindowObservation::StandardWindow {
        title: Some("beta — runner".into()),
    });
    controls
        .execute_on(&server.path, &guard, "prompt:Continue", &|| true)
        .unwrap();
    let reqs = server.state.lock().unwrap().recorded_requests.clone();
    assert!(reqs.iter().any(|(method, payload)| {
        method == "block.event"
            && payload["session_id"] == "session:2"
            && payload["block_id"] == "block:2"
            && payload["event"]["type"] == "paste"
            && payload["event"]["payload"]["text"] == "Continue"
    }));
}

#[test]
fn draft_validation_single_use_submit_and_changed_focus_or_pid_rejection() {
    let server = MockRexServer::start(MockRexState::default());
    let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
        title: Some("alpha".into()),
    });
    let mut controls = RexControls::default();

    for unsafe_prompt in [
        "prompt:",
        "prompt:Continue\n",
        "prompt:Continue\r",
        "prompt:Continue\t",
        "prompt:Continue\x1b",
    ] {
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, unsafe_prompt, &|| true)
                .unwrap_err(),
            "blocked:rex_draft_unsupported"
        );
    }

    controls
        .execute_on(&server.path, &guard, "prompt:Review changes", &|| true)
        .unwrap();
    guard.set(WindowObservation::OverlayActive);
    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "submit", &|| true)
            .unwrap_err(),
        "blocked:rex_overlay_active"
    );
    guard.set(WindowObservation::StandardWindow {
        title: Some("alpha".into()),
    });
    controls
        .execute_on(&server.path, &guard, "submit", &|| true)
        .unwrap();
    {
        let reqs = &server.state.lock().unwrap().recorded_requests;
        let enter_actions: Vec<&str> = reqs
            .iter()
            .filter(|(method, payload)| {
                method == "block.event"
                    && payload["event"]["type"] == "key"
                    && payload["event"]["payload"]["key"] == "enter"
            })
            .filter_map(|(_, payload)| payload["event"]["payload"]["action"].as_str())
            .collect();
        assert_eq!(enter_actions, vec!["press", "release"]);
    }

    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "submit", &|| true)
            .unwrap_err(),
        "blocked:rex_input_unavailable"
    );

    controls
        .execute_on(&server.path, &guard, "prompt:Commit", &|| true)
        .unwrap();
    server
        .state
        .lock()
        .unwrap()
        .blocks
        .get_mut(&("session:1".into(), "block:1".into()))
        .unwrap()
        .foreground_pid = Some(9999);
    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "submit", &|| true)
            .unwrap_err(),
        "blocked:rex_block_changed"
    );

    controls
        .execute_on(&server.path, &guard, "prompt:Test", &|| true)
        .unwrap();
    {
        let mut st = server.state.lock().unwrap();
        st.sessions[0].windows[0].2 = "block:other".into();
        st.sessions[0].windows[0].3.push("block:other".into());
        st.blocks.insert(
            ("session:1".into(), "block:other".into()),
            MockBlockState {
                records: vec![json!({
                    "state": "idle",
                    "effective_app": "claude",
                    "updated_at": "2026-12-01T10:00:00Z"
                })],
                foreground_pid: Some(9999),
                last_exit: None,
            },
        );
    }
    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "submit", &|| true)
            .unwrap_err(),
        "blocked:rex_block_changed"
    );
}

#[test]
fn stop_target_capture_and_ctrl_c_confirmation_vs_timeout() {
    let mut initial = MockRexState::default();
    initial
        .blocks
        .get_mut(&("session:1".into(), "block:1".into()))
        .unwrap()
        .records = vec![json!({
        "state": "working",
        "effective_app": "claude",
        "updated_at": "2026-12-01T10:01:00Z"
    })];
    let server = MockRexServer::start(initial);
    let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
        title: Some("alpha".into()),
    });
    let mut controls = RexControls::default();

    guard.set(WindowObservation::OverlayActive);
    assert!(RexControls::stop_target_on(&server.path, &guard).is_none());

    guard.set(WindowObservation::StandardWindow {
        title: Some("alpha".into()),
    });
    let encoded_target = RexControls::stop_target_on(&server.path, &guard).unwrap();
    controls
        .execute_on(
            &server.path,
            &guard,
            &format!("stop:{encoded_target}"),
            &|| true,
        )
        .unwrap();
    {
        let reqs = &server.state.lock().unwrap().recorded_requests;
        let ctrl_c_actions: Vec<&str> = reqs
            .iter()
            .filter(|(method, payload)| {
                method == "block.event"
                    && payload["event"]["type"] == "key"
                    && payload["event"]["payload"]["key"] == "key_c"
                    && payload["event"]["payload"]["mods"] == "ctrl"
            })
            .filter_map(|(_, payload)| payload["event"]["payload"]["action"].as_str())
            .collect();
        assert_eq!(ctrl_c_actions, vec!["press", "release"]);
    }

    {
        let mut st = server.state.lock().unwrap();
        st.stop_behavior = StopBehavior::ChangeForegroundPid(8888);
        st.blocks
            .get_mut(&("session:1".into(), "block:1".into()))
            .unwrap()
            .records = vec![json!({
            "state": "working",
            "effective_app": "claude",
            "updated_at": "2026-12-01T10:01:30Z"
        })];
    }
    let encoded_pid_change = RexControls::stop_target_on(&server.path, &guard).unwrap();
    controls
        .execute_on(
            &server.path,
            &guard,
            &format!("stop:{encoded_pid_change}"),
            &|| true,
        )
        .unwrap();

    {
        let mut st = server.state.lock().unwrap();
        st.stop_behavior = StopBehavior::StayWorking;
        st.blocks
            .get_mut(&("session:1".into(), "block:1".into()))
            .unwrap()
            .records = vec![json!({
            "state": "working",
            "effective_app": "claude",
            "updated_at": "2026-12-01T10:02:00Z"
        })];
    }
    let encoded_stuck = RexControls::stop_target_on(&server.path, &guard).unwrap();
    assert_eq!(
        controls
            .execute_on(
                &server.path,
                &guard,
                &format!("stop:{encoded_stuck}"),
                &|| true,
            )
            .unwrap_err(),
        "unconfirmed:rex_stop_unconfirmed"
    );
}

#[test]
fn reserved_actions_and_cross_session_refused_attention_fail_closed() {
    let mut initial = MockRexState::default();
    initial.remote_control_enabled = false;
    initial.app_attached_sessions = vec!["session:1".into(), "session:2".into()];
    initial.sessions = vec![
        MockSessionState {
            session_id: "session:1".into(),
            label: "alpha".into(),
            active_window_id: "window:1".into(),
            windows: vec![(
                "window:1".into(),
                "main".into(),
                "block:1".into(),
                vec!["block:1".into()],
            )],
        },
        MockSessionState {
            session_id: "session:2".into(),
            label: "beta".into(),
            active_window_id: "window:2".into(),
            windows: vec![(
                "window:2".into(),
                "agent".into(),
                "block:2".into(),
                vec!["block:2".into()],
            )],
        },
    ];
    initial.blocks.insert(
        ("session:2".into(), "block:2".into()),
        MockBlockState {
            records: vec![json!({
                "state": "blocked",
                "effective_app": "codex",
                "updated_at": "2026-12-01T09:05:00Z"
            })],
            foreground_pid: Some(7777),
            last_exit: None,
        },
    );
    let server = MockRexServer::start(initial);
    let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
        title: Some("alpha".into()),
    });
    let mut controls = RexControls::default();

    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "approve-reserved", &|| true)
            .unwrap_err(),
        "blocked:rex_permission_unavailable"
    );
    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "deny-reserved", &|| true)
            .unwrap_err(),
        "blocked:rex_permission_unavailable"
    );
    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "dictation-reserved", &|| true)
            .unwrap_err(),
        "blocked:bound_dictation_unavailable"
    );
    assert_eq!(
        controls
            .execute_on(&server.path, &guard, "next-attention", &|| true)
            .unwrap_err(),
        "blocked:rex_remote_control_disabled"
    );
}

#[test]
fn pure_command_parsing_rpc_error_classification_and_rfc3339_ordering() {
    assert_eq!(
        RexCommand::parse("history-back").unwrap(),
        RexCommand::NavigateBack
    );
    assert_eq!(
        RexCommand::parse("scroll-down").unwrap(),
        RexCommand::ScrollLines(3)
    );
    assert_eq!(
        RexCommand::parse("unknown-action").unwrap_err(),
        "blocked:rex_command_unsupported"
    );
    assert_eq!(
        classify_rex_rpc_error("refused", 403, true),
        "blocked:rex_remote_control_disabled"
    );
    assert_eq!(
        classify_rex_rpc_error("client_unavailable", 409, true),
        "blocked:rex_client_unavailable"
    );
    assert_eq!(
        classify_rex_rpc_error("timeout", 504, true),
        "unconfirmed:rex_request_unconfirmed"
    );
    assert_eq!(
        classify_rex_rpc_error("timeout", 504, false),
        "blocked:rex_read_unavailable"
    );

    let candidates = vec![
        AttentionCandidate {
            session_id: "s".into(),
            window_id: "w1".into(),
            block_id: "b-frac".into(),
            state: "blocked".into(),
            updated_at: "2026-12-01T10:00:00.5Z".into(),
        },
        AttentionCandidate {
            session_id: "s".into(),
            window_id: "w2".into(),
            block_id: "b-whole".into(),
            state: "blocked".into(),
            updated_at: "2026-12-01T10:00:00Z".into(),
        },
        AttentionCandidate {
            session_id: "s".into(),
            window_id: "w3".into(),
            block_id: "b-offset".into(),
            state: "blocked".into(),
            updated_at: "2026-12-01T17:59:59+08:00".into(),
        },
    ];
    let picked = select_next_attention(&candidates, None, &HashMap::new(), &HashSet::new());
    assert_eq!(picked.unwrap().block_id, "b-offset");
}
