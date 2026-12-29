use super::*;
#[cfg(target_os = "macos")]
fn gzip_compress_for_test(input: &[u8], window_bits: std::ffi::c_int) -> Vec<u8> {
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};

    const Z_DEFLATED: c_int = 8;
    const Z_DEFAULT_STRATEGY: c_int = 0;
    const Z_FINISH: c_int = 4;
    const Z_OK: c_int = 0;
    const Z_STREAM_END: c_int = 1;
    const ZLIB_VERSION: &[u8] = b"1.2.12\0";

    #[repr(C)]
    struct TestZStream {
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

    #[link(name = "z")]
    unsafe extern "C" {
        fn deflateInit2_(
            strm: *mut TestZStream,
            level: c_int,
            method: c_int,
            window_bits: c_int,
            mem_level: c_int,
            strategy: c_int,
            version: *const c_char,
            stream_size: c_int,
        ) -> c_int;
        fn deflate(strm: *mut TestZStream, flush: c_int) -> c_int;
        fn deflateEnd(strm: *mut TestZStream) -> c_int;
    }

    struct DeflateGuard(Box<TestZStream>);
    impl Drop for DeflateGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = deflateEnd(&mut *self.0);
            }
        }
    }

    let mut strm: Box<TestZStream> = Box::new(unsafe { std::mem::zeroed() });
    let rc = unsafe {
        deflateInit2_(
            &mut *strm,
            6,
            Z_DEFLATED,
            window_bits,
            8,
            Z_DEFAULT_STRATEGY,
            ZLIB_VERSION.as_ptr().cast::<c_char>(),
            std::mem::size_of::<TestZStream>() as c_int,
        )
    };
    assert_eq!(rc, Z_OK, "deflateInit2_ failed");
    let mut guard = DeflateGuard(strm);
    guard.0.next_in = input.as_ptr();
    guard.0.avail_in = u32::try_from(input.len()).expect("test input fits in u32");

    let mut out = Vec::new();
    let mut chunk = [0u8; 32 * 1024];
    loop {
        guard.0.next_out = chunk.as_mut_ptr();
        guard.0.avail_out = chunk.len() as c_uint;
        let rc = unsafe { deflate(&mut *guard.0, Z_FINISH) };
        let produced = chunk.len() - (guard.0.avail_out as usize);
        out.extend_from_slice(&chunk[..produced]);
        match rc {
            Z_STREAM_END => break,
            Z_OK => continue,
            other => panic!("unexpected deflate status {other}"),
        }
    }
    out
}

fn http_200_response(extra_headers: &str, body: &[u8]) -> Vec<u8> {
    let mut raw = format!("HTTP/1.0 200 OK\r\n{extra_headers}\r\n").into_bytes();
    raw.extend_from_slice(body);
    raw
}

#[test]
fn antigravity_trajectories_request_uses_http_1_0_and_requests_gzip_on_macos() {
    let token = CsrfToken::parse("tok-gzip-1").unwrap();
    let req = build_antigravity_trajectories_request(54294, &token, 15);
    assert!(req.starts_with(
        "POST /exa.language_server_pb.LanguageServerService/GetAllCascadeTrajectories HTTP/1.0\r\n"
    ));
    assert!(req.contains("Connection: close\r\n"));
    assert!(req.contains("Content-Length: 15\r\n\r\n"));
    #[cfg(target_os = "macos")]
    assert!(req.contains("Accept-Encoding: gzip\r\n"));
}

#[test]
fn decode_antigravity_http_200_body_falls_back_to_plain_uncompressed_and_rejects_unsupported_encodings(
) {
    let payload = br#"{"trajectorySummaries":{"c1":{"summary":"Plain Conv","status":"CASCADE_RUN_STATUS_RUNNING","lastModifiedTime":"2026-11-21T14:00:00Z","workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/a"}]}}}"#;

    let plain_resp = http_200_response("Content-Type: application/json\r\n", payload);
    let decoded_plain = decode_antigravity_http_200_body(&plain_resp).unwrap();
    assert!(matches!(decoded_plain, std::borrow::Cow::Borrowed(_)));
    assert_eq!(decoded_plain.as_ref(), payload);

    let identity_resp = http_200_response(
        "Content-Type: application/json\r\ncontent-encoding: Identity\r\n",
        payload,
    );
    let decoded_identity = decode_antigravity_http_200_body(&identity_resp).unwrap();
    assert!(matches!(decoded_identity, std::borrow::Cow::Borrowed(_)));
    assert_eq!(decoded_identity.as_ref(), payload);

    let br_resp = http_200_response("Content-Encoding: br\r\n", payload);
    assert!(decode_antigravity_http_200_body(&br_resp).is_none());

    let deflate_resp = http_200_response("Content-Encoding: deflate\r\n", payload);
    assert!(decode_antigravity_http_200_body(&deflate_resp).is_none());

    let stacked_gzip = http_200_response("Content-Encoding: gzip, gzip\r\n", payload);
    assert!(decode_antigravity_http_200_body(&stacked_gzip).is_none());

    let chunked_resp = http_200_response("Transfer-Encoding: chunked\r\n", payload);
    assert!(decode_antigravity_http_200_body(&chunked_resp).is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn decode_antigravity_http_200_body_inflates_valid_gzip_trajectory_payload() {
    let mut json = String::with_capacity(256 * 1024);
    json.push_str(r#"{"trajectorySummaries":{"#);
    json.push_str(
        r#""parent-gz":{"summary":"Gzip Main","status":"CASCADE_RUN_STATUS_RUNNING","lastModifiedTime":"2026-11-21T14:00:00Z","workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/gz"}],"trajectoryMetadata":{"projectId":"proj-gz"}},"#,
    );
    json.push_str(
        r#""sub-gz-wait":{"summary":"Waiting Sub","status":"CASCADE_RUN_STATUS_IDLE","waitingSteps":[{"id":"s1"}],"trajectoryMetadata":{"parentConversationId":"parent-gz"},"workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/gz"}]}"#,
    );
    let pad = "x".repeat(512);
    for i in 0..400usize {
        use std::fmt::Write;
        let _ = write!(
            json,
            r#","sub-{i}":{{"summary":"Sub {i}","status":"CASCADE_RUN_STATUS_IDLE","annotations":{{"antigravity.isSubagent":"true"}},"trajectoryMetadata":{{"parentConversationId":"parent-gz","subagentSpec":{{"blob":"{pad}"}}}},"workspaces":[{{"workspaceFolderAbsoluteUri":"file:///ws/gz"}}]}}"#
        );
    }
    json.push_str("}}");

    let compressed = gzip_compress_for_test(json.as_bytes(), 16 + 15);
    assert!(
        compressed.len() * 5 < json.len(),
        "expected substantial gzip compression ratio ({} -> {})",
        json.len(),
        compressed.len()
    );

    for header in [
        "Content-Type: application/json\r\nContent-Encoding: gzip\r\n",
        "Content-Type: application/json\r\ncontent-encoding:   GZIP \r\n",
        "Content-Type: application/json\r\nContent-Encoding: x-gzip\r\n",
    ] {
        let raw_resp = http_200_response(header, &compressed);
        let decoded =
            decode_antigravity_http_200_body(&raw_resp).expect("valid gzip HTTP 200 must decode");
        assert_eq!(decoded.as_ref(), json.as_bytes());

        let mut seen = BTreeSet::new();
        let mut wms = BTreeMap::new();
        let (candidates, project_ids, _) = parse_and_classify_antigravity_trajectories(
            decoded.as_ref(),
            None,
            &mut seen,
            &mut wms,
        )
        .expect("decoded gzip JSON must classify");
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].title, "Gzip Main");
        assert_eq!(candidates[0].phase, FourAppSessionKind::NeedsAttention);
        assert_eq!(
            project_ids.get("parent-gz").map(String::as_str),
            Some("proj-gz")
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn decode_antigravity_http_200_body_rejects_gzip_bomb_and_enforces_exact_cap() {
    // Exact boundary check with small cap: 64 bytes succeeds, 65 bytes fails closed.
    let exact_64 = vec![b'a'; 64];
    let gz_64 = gzip_compress_for_test(&exact_64, 16 + 15);
    let resp_64 = http_200_response("Content-Encoding: gzip\r\n", &gz_64);
    assert_eq!(
        decode_antigravity_http_200_body_with_max_bytes(&resp_64, 64)
            .unwrap()
            .as_ref(),
        exact_64.as_slice()
    );
    assert!(
        decode_antigravity_http_200_body_with_max_bytes(&resp_64, 63).is_none(),
        "1 byte over cap must fail closed"
    );

    // Production 32 MiB gzip bomb: 33 MiB of zeros compresses to ~35 KiB on the wire,
    // well below the wire read cap, and must be rejected during inflate.
    let bomb_plain = vec![0u8; MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES + 1024 * 1024];
    let bomb_gz = gzip_compress_for_test(&bomb_plain, 16 + 15);
    assert!(
        bomb_gz.len() < 128 * 1024,
        "compressed bomb should be small on wire, got {}",
        bomb_gz.len()
    );
    let bomb_resp = http_200_response("Content-Encoding: gzip\r\n", &bomb_gz);
    assert!(
        decode_antigravity_http_200_body(&bomb_resp).is_none(),
        "gzip bomb exceeding MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES must fail closed"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn corrupt_or_truncated_gzip_http_response_fails_closed_without_mutating_tracker_state() {
    let valid_json =
        br#"{"trajectorySummaries":{"archived-cid":{"annotations":{"archived":true}}}}"#;
    let valid_gz = gzip_compress_for_test(valid_json, 16 + 15);

    // 1. Truncated mid-stream & truncated 1 byte before trailer end.
    let truncated_mid = &valid_gz[..valid_gz.len() / 2];
    let truncated_trailer = &valid_gz[..valid_gz.len() - 1];
    // 2. Corrupted deflate payload byte.
    let mut corrupt_body = valid_gz.clone();
    corrupt_body[12] ^= 0xff;
    // 3. Corrupted CRC32/ISIZE trailer byte.
    let mut corrupt_crc = valid_gz.clone();
    let crc_idx = corrupt_crc.len() - 6;
    corrupt_crc[crc_idx] ^= 0x01;
    // 4. Trailing non-gzip garbage appended after a valid gzip member.
    let mut trailing_garbage = valid_gz.clone();
    trailing_garbage.extend_from_slice(b"junk");
    // 5. Raw zlib-wrapped stream (window_bits = 15, NOT gzip 16+15).
    let zlib_not_gzip = gzip_compress_for_test(valid_json, 15);

    let mut cache = AntigravityPollCache::default();
    let instance = test_instance();
    let mut seen = BTreeSet::from(["archived-cid".to_string(), "keep-cid".to_string()]);
    let mut watermarks = BTreeMap::from([
        ("archived-cid".to_string(), "wm-archived".to_string()),
        ("keep-cid".to_string(), "wm-keep".to_string()),
    ]);

    for bad_body in [
        b"".as_slice(),
        truncated_mid,
        truncated_trailer,
        corrupt_body.as_slice(),
        corrupt_crc.as_slice(),
        trailing_garbage.as_slice(),
        zlib_not_gzip.as_slice(),
    ] {
        let raw_resp = http_200_response("Content-Encoding: gzip\r\n", bad_body);
        let result = decode_antigravity_http_200_body(&raw_resp).and_then(|decoded| {
            cache.classify_or_reuse(&instance, decoded.as_ref(), &mut seen, &mut watermarks)
        });
        assert!(
            result.is_none(),
            "corrupt/truncated gzip must fail closed (len={})",
            bad_body.len()
        );
        assert!(
            seen.contains("archived-cid"),
            "failed gzip decode must not mutate seen_running_ids"
        );
        assert_eq!(
            watermarks.get("archived-cid").map(String::as_str),
            Some("wm-archived"),
            "failed gzip decode must not mutate completed_transition_watermarks"
        );
        assert!(
            cache.last_classified.is_none(),
            "failed gzip decode must not populate poll cache"
        );
    }

    // Valid gzip response afterwards succeeds and prunes archived-cid cleanly.
    let good_resp = http_200_response("Content-Encoding: gzip\r\n", &valid_gz);
    let decoded = decode_antigravity_http_200_body(&good_resp).unwrap();
    assert!(cache
        .classify_or_reuse(&instance, decoded.as_ref(), &mut seen, &mut watermarks)
        .is_some());
    assert!(!seen.contains("archived-cid"));
    assert!(!watermarks.contains_key("archived-cid"));
    assert!(seen.contains("keep-cid"));
    assert_eq!(
        watermarks.get("keep-cid").map(String::as_str),
        Some("wm-keep")
    );
}
