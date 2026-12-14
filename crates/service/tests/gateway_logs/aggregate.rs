use super::*;
use codexmanager_core::storage::AggregateApi;

/// 函数 `insert_aggregate_platform_key`
///
/// 作者: gaohongshun
///
/// 时间: 2026-10-13
///
/// # 参数
/// - storage: 参数 storage
/// - key_id: 参数 key_id
/// - platform_key: 参数 platform_key
///
/// # 返回
/// 无
fn insert_aggregate_platform_key(storage: &Storage, key_id: &str, platform_key: &str) {
    storage
        .insert_api_key(&ApiKey {
            id: key_id.to_string(),
            name: Some(key_id.to_string()),
            group_name: None,
            model_slug: None,
            reasoning_effort: None,
            service_tier: None,
            rotation_strategy: "aggregate_api_rotation".to_string(),
            aggregate_api_id: None,
            aggregate_api_url: None,
            client_type: "codex".to_string(),
            protocol_type: "openai_compat".to_string(),
            auth_scheme: "authorization_bearer".to_string(),
            upstream_base_url: None,
            static_headers_json: None,
            allowed_models: vec!["deepseek-flash".to_string()],
            key_hash: hash_platform_key_for_test(platform_key),
            status: "active".to_string(),
            created_at: now_ts(),
            last_used_at: None,
        })
        .expect("insert api key");
}

/// 函数 `aggregate_upstream_request_forces_identity_accept_encoding`
///
/// 作者: gaohongshun
///
/// 时间: 2026-10-13
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn aggregate_upstream_round_robins_multiple_secrets() {
    let _lock = test_env_guard();
    let dir = new_test_dir("codexmanager-aggregate-multi-secret-rotation");
    let db_path: PathBuf = dir.join("codexmanager.db");
    let _guard = EnvGuard::set("CODEXMANAGER_DB_PATH", db_path.to_string_lossy().as_ref());

    let ok_body = chat_completion_response();
    let (upstream_addr, captured_rx, upstream_join) =
        start_mock_upstream_sequence(vec![(200, ok_body.clone()), (200, ok_body)]);

    let storage = Storage::open(&db_path).expect("open db");
    storage.init().expect("init schema");
    insert_aggregate_platform_key(&storage, "gk_aggregate_rotation", "pk_aggregate_rotation");
    storage
        .insert_aggregate_api(&AggregateApi {
            id: "agg-rotation".to_string(),
            provider_type: "codex".to_string(),
            supported_models: vec!["deepseek-flash".to_string()],
            model_mapping: Default::default(),
            supplier_name: Some("rotation-test".to_string()),
            sort: 0,
            url: format!("http://{upstream_addr}"),
            auth_type: "apikey".to_string(),
            auth_params_json: None,
            request_compression: None,
            action: None,
            status: "active".to_string(),
            created_at: now_ts(),
            updated_at: now_ts(),
            last_test_at: None,
            last_test_status: None,
            last_test_error: None,
            sub2api_account_id: None,
            active_time_start: None,
            active_time_end: None,
            allowed_api_key_ids: Vec::new(),
        })
        .expect("insert aggregate api");
    storage
        .replace_aggregate_api_secrets(
            "agg-rotation",
            &["sk-key-1".to_string(), "sk-key-2".to_string()],
        )
        .expect("insert aggregate api secrets");

    let server = TestServer::start();
    let req_body =
        r#"{"model":"deepseek-flash","stream":false,"messages":[{"role":"user","content":"hi"}]}"#;
    for _ in 0..2 {
        let (status, body) = post_http_raw(
            &server.addr,
            "/v1/chat/completions",
            req_body,
            &[
                ("Content-Type", "application/json"),
                ("Authorization", "Bearer pk_aggregate_rotation"),
            ],
        );
        assert_eq!(status, 200, "response body: {body}");
    }

    let first = captured_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("first upstream request");
    let second = captured_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("second upstream request");
    let _ = upstream_join.join();

    assert_eq!(
        first.headers.get("authorization").map(String::as_str),
        Some("Bearer sk-key-1"),
        "first headers: {:?}",
        first.headers
    );
    assert_eq!(
        second.headers.get("authorization").map(String::as_str),
        Some("Bearer sk-key-2"),
        "second headers: {:?}",
        second.headers
    );
}

#[test]
fn aggregate_upstream_request_forces_identity_accept_encoding() {
    // 中文注释：客户端声明的 accept-encoding 若透传到聚合上游，上游（如 DeepSeek
    // 官方 API）会压缩 SSE；压缩字节流会让按 UTF-8 逐行解析的转发泵报
    // "stream did not contain valid UTF-8"，这里回归验证上游只收到 identity。
    let _lock = test_env_guard();
    let dir = new_test_dir("codexmanager-aggregate-accept-encoding");
    let db_path: PathBuf = dir.join("codexmanager.db");
    let _guard = EnvGuard::set("CODEXMANAGER_DB_PATH", db_path.to_string_lossy().as_ref());

    let sse_body = concat!(
        "data: {\"id\":\"chatcmpl-test\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"deepseek-flash\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"hi\"},\"finish_reason\":null}]}\n\n",
        "data: [DONE]\n\n"
    );
    let (upstream_addr, captured_rx, upstream_join) =
        start_mock_upstream_once_with_content_type(sse_body, "text/event-stream");

    let storage = Storage::open(&db_path).expect("open db");
    storage.init().expect("init schema");
    insert_aggregate_platform_key(&storage, "gk_aggregate_encoding", "pk_aggregate_encoding");
    storage
        .insert_aggregate_api(&AggregateApi {
            id: "agg-encoding".to_string(),
            provider_type: "codex".to_string(),
            supported_models: vec!["deepseek-flash".to_string()],
            model_mapping: Default::default(),
            supplier_name: Some("encoding-test".to_string()),
            sort: 0,
            url: format!("http://{upstream_addr}"),
            auth_type: "apikey".to_string(),
            auth_params_json: None,
            request_compression: None,
            action: None,
            status: "active".to_string(),
            created_at: now_ts(),
            updated_at: now_ts(),
            last_test_at: None,
            last_test_status: None,
            last_test_error: None,
            sub2api_account_id: None,
            active_time_start: None,
            active_time_end: None,
            allowed_api_key_ids: Vec::new(),
        })
        .expect("insert aggregate api");
    storage
        .upsert_aggregate_api_secret("agg-encoding", "sk-test")
        .expect("insert aggregate api secret");

    let server = TestServer::start();
    let req_body =
        r#"{"model":"deepseek-flash","stream":true,"messages":[{"role":"user","content":"hi"}]}"#;
    let (status, body) = post_http_raw(
        &server.addr,
        "/v1/chat/completions",
        req_body,
        &[
            ("Content-Type", "application/json"),
            ("Authorization", "Bearer pk_aggregate_encoding"),
            ("Accept-Encoding", "gzip, deflate, br, zstd"),
        ],
    );

    let captured = captured_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("captured upstream request");
    let _ = upstream_join.join();

    assert_eq!(status, 200, "response body: {body}");
    assert!(body.contains("[DONE]"), "relayed body: {body}");
    assert_eq!(
        captured.headers.get("accept-encoding").map(String::as_str),
        Some("identity"),
        "captured headers: {:?}",
        captured.headers
    );
}

fn insert_compression_aggregate_api(
    storage: &Storage,
    api_id: &str,
    upstream_addr: &str,
    request_compression: Option<&str>,
) {
    storage
        .insert_aggregate_api(&AggregateApi {
            id: api_id.to_string(),
            provider_type: "codex".to_string(),
            supported_models: vec!["deepseek-flash".to_string()],
            model_mapping: Default::default(),
            supplier_name: Some("compression-test".to_string()),
            sort: 0,
            url: format!("http://{upstream_addr}"),
            auth_type: "apikey".to_string(),
            auth_params_json: None,
            request_compression: request_compression.map(str::to_string),
            action: None,
            status: "active".to_string(),
            created_at: now_ts(),
            updated_at: now_ts(),
            last_test_at: None,
            last_test_status: None,
            last_test_error: None,
            sub2api_account_id: None,
            active_time_start: None,
            active_time_end: None,
            allowed_api_key_ids: Vec::new(),
        })
        .expect("insert aggregate api");
    storage
        .upsert_aggregate_api_secret(api_id, "sk-compression-test")
        .expect("insert aggregate api secret");
}

fn large_json_request_body() -> String {
    let content = "x".repeat(70 * 1024);
    format!(
        r#"{{"model":"deepseek-flash","stream":false,"messages":[{{"role":"user","content":"{content}"}}]}}"#
    )
}

fn chat_completion_response() -> String {
    serde_json::json!({
        "id": "chatcmpl-compression",
        "object": "chat.completion",
        "created": 0,
        "model": "deepseek-flash",
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": "ok"},
            "finish_reason": "stop"
        }],
        "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
    })
    .to_string()
}

#[test]
fn aggregate_upstream_request_compresses_large_body_with_gzip() {
    let _lock = test_env_guard();
    let dir = new_test_dir("codexmanager-aggregate-request-compression");
    let db_path: PathBuf = dir.join("codexmanager.db");
    let _guard = EnvGuard::set("CODEXMANAGER_DB_PATH", db_path.to_string_lossy().as_ref());

    let ok_body = chat_completion_response();
    let (upstream_addr, captured_rx, upstream_join) =
        start_mock_upstream_once_with_content_type(&ok_body, "application/json");

    let storage = Storage::open(&db_path).expect("open db");
    storage.init().expect("init schema");
    insert_aggregate_platform_key(&storage, "gk_aggregate_compression", "pk_aggregate_compression");
    insert_compression_aggregate_api(&storage, "agg-compression", &upstream_addr, Some("gzip"));

    let server = TestServer::start();
    let req_body = large_json_request_body();
    let (status, body) = post_http_raw(
        &server.addr,
        "/v1/chat/completions",
        &req_body,
        &[
            ("Content-Type", "application/json"),
            ("Authorization", "Bearer pk_aggregate_compression"),
        ],
    );

    let captured = captured_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("captured upstream request");
    let _ = upstream_join.join();

    assert_eq!(status, 200, "response body: {body}");
    assert_eq!(
        captured.headers.get("content-encoding").map(String::as_str),
        Some("gzip"),
        "captured headers: {:?}",
        captured.headers
    );
    let decompressed = decode_upstream_request_body(&captured);
    assert_eq!(
        String::from_utf8(decompressed).expect("decompressed utf8"),
        req_body
    );
}

#[test]
fn aggregate_upstream_request_falls_back_to_plain_on_compression_rejection() {
    let _lock = test_env_guard();
    let dir = new_test_dir("codexmanager-aggregate-compression-fallback");
    let db_path: PathBuf = dir.join("codexmanager.db");
    let _guard = EnvGuard::set("CODEXMANAGER_DB_PATH", db_path.to_string_lossy().as_ref());

    let rejected_body = serde_json::json!({
        "error": {
            "message": "unsupported content encoding",
            "type": "invalid_request_error"
        }
    })
    .to_string();
    let (upstream_addr, captured_rx, upstream_join) = start_mock_upstream_sequence(vec![
        (400, rejected_body),
        (200, chat_completion_response()),
    ]);

    let storage = Storage::open(&db_path).expect("open db");
    storage.init().expect("init schema");
    insert_aggregate_platform_key(
        &storage,
        "gk_aggregate_compression_fallback",
        "pk_aggregate_compression_fallback",
    );
    insert_compression_aggregate_api(
        &storage,
        "agg-compression-fallback",
        &upstream_addr,
        Some("gzip"),
    );

    let server = TestServer::start();
    let req_body = large_json_request_body();
    let (status, body) = post_http_raw(
        &server.addr,
        "/v1/chat/completions",
        &req_body,
        &[
            ("Content-Type", "application/json"),
            ("Authorization", "Bearer pk_aggregate_compression_fallback"),
        ],
    );

    let first = captured_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("first upstream request");
    let second = captured_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("second upstream request");
    let _ = upstream_join.join();

    assert_eq!(status, 200, "response body: {body}");
    assert_eq!(
        first.headers.get("content-encoding").map(String::as_str),
        Some("gzip"),
        "first headers: {:?}",
        first.headers
    );
    assert!(
        !second.headers.contains_key("content-encoding"),
        "fallback must be plain, headers: {:?}",
        second.headers
    );
    assert_eq!(
        String::from_utf8(decode_upstream_request_body(&first)).expect("first utf8"),
        req_body
    );
    assert_eq!(
        String::from_utf8(decode_upstream_request_body(&second)).expect("second utf8"),
        req_body
    );
}
