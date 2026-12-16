use codexmanager_core::rpc::types::JsonRpcRequest;
use codexmanager_core::storage::{
    now_ts, Account, AggregateApi, ApiKey, Event, RequestLog, RequestTokenStat, Storage, Token,
    UsageSnapshotRecord,
};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::MutexGuard;
use std::thread;
use std::time::Duration;
use tiny_http::{Header, Response, Server, StatusCode};

mod support;
use support::{test_env_guard, EnvGuard};
static RPC_TEST_DIR_SEQ: AtomicUsize = AtomicUsize::new(0);

/// 函数 `new_test_dir`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - prefix: 参数 prefix
///
/// # 返回
/// 返回函数执行结果
fn new_test_dir(prefix: &str) -> PathBuf {
    // 中文注释：用进程号 + 自增序号构造临时目录，避免 Windows 复用旧目录导致脏数据串用。
    let seq = RPC_TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut dir = std::env::temp_dir();
    dir.push(format!("{prefix}-{}-{seq}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir
}

/// 请求日志落盘资源的日期目录（与服务端一致，使用本地时区）。
fn request_asset_date_dir(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .expect("timestamp")
        .with_timezone(&chrono::Local)
        .format("%Y%m%d")
        .to_string()
}

fn write_gzip_asset(path: &std::path::Path, text: &str) {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(text.as_bytes()).expect("compress asset");
    let compressed = encoder.finish().expect("finish gzip asset");
    fs::write(path, compressed).expect("write compressed asset");
}

struct RpcTestContext {
    _env_lock: MutexGuard<'static, ()>,
    _db_path_guard: EnvGuard,
    dir: PathBuf,
}

impl RpcTestContext {
    /// 函数 `new`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - prefix: 参数 prefix
    ///
    /// # 返回
    /// 返回函数执行结果
    fn new(prefix: &str) -> Self {
        let env_lock = test_env_guard();
        let dir = new_test_dir(prefix);
        let db_path = dir.join("codexmanager.db");
        let db_path_guard =
            EnvGuard::set("CODEXMANAGER_DB_PATH", db_path.to_string_lossy().as_ref());
        Self {
            _env_lock: env_lock,
            _db_path_guard: db_path_guard,
            dir,
        }
    }

    /// 函数 `db_path`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    ///
    /// # 返回
    /// 返回函数执行结果
    fn db_path(&self) -> PathBuf {
        self.dir.join("codexmanager.db")
    }

    /// 函数 `seed_accounts`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - count: 参数 count
    ///
    /// # 返回
    /// 无
    fn seed_accounts(&self, count: usize) {
        let storage = Storage::open(self.db_path()).expect("open db");
        storage.init().expect("init schema");
        let now = now_ts();
        for idx in 0..count {
            let sort = idx as i64;
            storage
                .insert_account(&Account {
                    id: format!("acc-{idx}"),
                    label: format!("Account {idx}"),
                    issuer: "https://auth.openai.com".to_string(),
                    chatgpt_account_id: Some(format!("chatgpt-{idx}")),
                    workspace_id: Some(format!("workspace-{idx}")),
                    group_name: Some(format!("group-{}", idx % 2)),
                    sort,
                    status: "active".to_string(),
                    created_at: now + sort,
                    updated_at: now + sort,
                })
                .expect("insert account");
        }
    }
}

impl Drop for RpcTestContext {
    /// 函数 `drop`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    ///
    /// # 返回
    /// 无
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// 函数 `post_rpc_raw`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - addr: 参数 addr
/// - body: 参数 body
/// - headers: 参数 headers
///
/// # 返回
/// 返回函数执行结果
fn post_rpc_raw(addr: &str, body: &str, headers: &[(&str, &str)]) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect server");
    let mut request = format!("POST /rpc HTTP/1.1\r\nHost: {addr}\r\n");
    for (name, value) in headers {
        request.push_str(name);
        request.push_str(": ");
        request.push_str(value);
        request.push_str("\r\n");
    }
    request.push_str(&format!("Content-Length: {}\r\n\r\n{}", body.len(), body));
    stream.write_all(request.as_bytes()).expect("write");
    stream.shutdown(std::net::Shutdown::Write).ok();

    let mut buf = String::new();
    stream.read_to_string(&mut buf).expect("read");
    let status = buf
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<u16>().ok())
        .expect("status");
    let body = buf.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
}

/// 函数 `post_rpc`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - addr: 参数 addr
/// - body: 参数 body
///
/// # 返回
/// 返回函数执行结果
fn post_rpc(addr: &str, body: &str) -> serde_json::Value {
    let token = codexmanager_service::rpc_auth_token().to_string();
    let (status, body) = post_rpc_raw(
        addr,
        body,
        &[
            ("Content-Type", "application/json"),
            ("X-CodexManager-Rpc-Token", token.as_str()),
        ],
    );
    assert_eq!(status, 200, "unexpected status {status}: {body}");
    serde_json::from_str(&body).expect("parse response")
}

/// 函数 `encode_base64url`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - bytes: 参数 bytes
///
/// # 返回
/// 返回函数执行结果
fn encode_base64url(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let chunk = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | (bytes[index + 2] as u32);
        out.push(TABLE[((chunk >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((chunk >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((chunk >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(chunk & 0x3f) as usize] as char);
        index += 3;
    }
    match bytes.len().saturating_sub(index) {
        1 => {
            let chunk = (bytes[index] as u32) << 16;
            out.push(TABLE[((chunk >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((chunk >> 12) & 0x3f) as usize] as char);
        }
        2 => {
            let chunk = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8);
            out.push(TABLE[((chunk >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((chunk >> 12) & 0x3f) as usize] as char);
            out.push(TABLE[((chunk >> 6) & 0x3f) as usize] as char);
        }
        _ => {}
    }
    out
}

/// 函数 `build_access_token`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - subject: 参数 subject
/// - email: 参数 email
/// - chatgpt_account_id: 参数 chatgpt_account_id
/// - plan_type: 参数 plan_type
///
/// # 返回
/// 返回函数执行结果
fn build_access_token(
    subject: &str,
    email: &str,
    chatgpt_account_id: &str,
    plan_type: &str,
) -> String {
    let header = encode_base64url(br#"{"alg":"none","typ":"JWT"}"#);
    let payload = serde_json::json!({
        "sub": subject,
        "email": email,
        "workspace_id": chatgpt_account_id,
        "https://api.openai.com/auth": {
            "chatgpt_account_id": chatgpt_account_id,
            "chatgpt_plan_type": plan_type
        }
    });
    let payload = encode_base64url(
        serde_json::to_string(&payload)
            .expect("serialize jwt payload")
            .as_bytes(),
    );
    format!("{header}.{payload}.sig")
}

/// 函数 `start_mock_oauth_token_server`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - status: 参数 status
/// - response_body: 参数 response_body
///
/// # 返回
/// 返回函数执行结果
fn start_mock_oauth_token_server(
    status: u16,
    response_body: String,
) -> (
    String,
    std::sync::mpsc::Receiver<String>,
    thread::JoinHandle<()>,
) {
    let server = Server::http("127.0.0.1:0").expect("start mock oauth server");
    let addr = format!("http://{}", server.server_addr());
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = thread::spawn(move || {
        let mut request = server.recv().expect("receive oauth request");
        let mut body = String::new();
        request
            .as_reader()
            .read_to_string(&mut body)
            .expect("read oauth request body");
        tx.send(body).expect("send oauth request body");
        let response = Response::from_string(response_body)
            .with_status_code(StatusCode(status))
            .with_header(
                Header::from_bytes("Content-Type", "application/json")
                    .expect("content-type header"),
            );
        request.respond(response).expect("respond oauth request");
    });
    (addr, rx, handle)
}

#[derive(Debug)]
struct RecordedRequest {
    path: String,
    body: String,
}

/// 函数 `start_mock_device_login_server`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 返回函数执行结果
fn start_mock_device_login_server() -> (
    String,
    std::sync::mpsc::Receiver<RecordedRequest>,
    thread::JoinHandle<()>,
) {
    let server = Server::http("127.0.0.1:0").expect("start mock device server");
    let addr = format!("http://{}", server.server_addr());
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = thread::spawn(move || {
        for _ in 0..4 {
            let mut request = server
                .recv_timeout(Duration::from_secs(5))
                .expect("device login server timeout")
                .expect("receive device request");
            let path = request.url().to_string();
            let mut body = String::new();
            request
                .as_reader()
                .read_to_string(&mut body)
                .expect("read device request body");
            tx.send(RecordedRequest {
                path: path.clone(),
                body: body.clone(),
            })
            .expect("send device request body");

            let response_body = match path.as_str() {
                "/api/accounts/deviceauth/usercode" => serde_json::json!({
                    "device_auth_id": "device-auth-123",
                    "user_code": "ABCD-1234",
                    "interval": 1
                })
                .to_string(),
                "/api/accounts/deviceauth/token" => {
                    assert!(body.contains("\"device_auth_id\":\"device-auth-123\""));
                    assert!(body.contains("\"user_code\":\"ABCD-1234\""));
                    serde_json::json!({
                        "authorization_code": "auth-code-device-123",
                        "code_challenge": "challenge-device-123",
                        "code_verifier": "verifier-device-123"
                    })
                    .to_string()
                }
                "/oauth/token" => {
                    if body.contains("grant_type=authorization_code") {
                        assert!(body.contains("code=auth-code-device-123"));
                        assert!(body.contains("redirect_uri=http%3A%2F%2F127.0.0.1"));
                        serde_json::json!({
                            "id_token": build_access_token(
                                "sub-device",
                                "device@example.com",
                                "org-device",
                                "pro"
                            ),
                            "access_token": build_access_token(
                                "sub-device",
                                "device@example.com",
                                "org-device",
                                "pro"
                            ),
                            "refresh_token": "refresh-device-123"
                        })
                        .to_string()
                    } else {
                        assert!(body.contains(
                            "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Atoken-exchange"
                        ));
                        serde_json::json!({
                            "access_token": "api-access-token-device-123"
                        })
                        .to_string()
                    }
                }
                other => panic!("unexpected device login path: {other}"),
            };
            let response = Response::from_string(response_body)
                .with_status_code(StatusCode(200))
                .with_header(
                    Header::from_bytes("Content-Type", "application/json")
                        .expect("content-type header"),
                );
            request.respond(response).expect("respond device request");
        }
    });
    (addr, rx, handle)
}

/// 函数 `rpc_initialize_roundtrip`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_initialize_roundtrip() {
    let _ctx = RpcTestContext::new("rpc-initialize");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 1.into(),
        method: "initialize".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    assert!(result.get("serverName").is_none());
    assert!(result
        .get("codexHome")
        .and_then(|value| value.as_str())
        .is_some());
    assert!(result
        .get("platformFamily")
        .and_then(|value| value.as_str())
        .is_some());
    assert!(result
        .get("platformOs")
        .and_then(|value| value.as_str())
        .is_some());
    assert!(result
        .get("userAgent")
        .and_then(|value| value.as_str())
        .is_some());
}

/// 函数 `rpc_account_list_empty_uses_default_pagination`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_account_list_empty_uses_default_pagination() {
    let _ctx = RpcTestContext::new("rpc-account-list-empty");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 2.into(),
        method: "account/list".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");

    let items = result
        .get("items")
        .and_then(|value| value.as_array())
        .expect("items array");
    assert!(items.is_empty(), "expected empty items, got: {result}");
    assert_eq!(
        result.get("total").and_then(|value| value.as_i64()),
        Some(0)
    );
    assert_eq!(result.get("page").and_then(|value| value.as_i64()), Some(1));
    assert_eq!(
        result.get("pageSize").and_then(|value| value.as_i64()),
        Some(5)
    );
}

/// 函数 `rpc_account_list_supports_pagination`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_account_list_supports_pagination() {
    let ctx = RpcTestContext::new("rpc-account-list-page");
    ctx.seed_accounts(7);
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 3.into(),
        method: "account/list".to_string(),
        params: Some(serde_json::json!({"page": 2, "pageSize": 3})),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");

    let items = result
        .get("items")
        .and_then(|value| value.as_array())
        .expect("items array");
    assert_eq!(items.len(), 3, "unexpected page size: {result}");
    assert_eq!(
        result.get("total").and_then(|value| value.as_i64()),
        Some(7)
    );
    assert_eq!(result.get("page").and_then(|value| value.as_i64()), Some(2));
    assert_eq!(
        result.get("pageSize").and_then(|value| value.as_i64()),
        Some(3)
    );

    let ids = items
        .iter()
        .map(|value| {
            value
                .get("id")
                .and_then(|value| value.as_str())
                .expect("item id")
        })
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["acc-3", "acc-4", "acc-5"]);
    assert_eq!(
        items[0].get("status").and_then(|value| value.as_str()),
        Some("active")
    );
    assert!(
        items[0].get("planType").is_some(),
        "missing planType field: {result}"
    );
}

/// 函数 `rpc_account_list_includes_account_plan_type`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_account_list_includes_account_plan_type() {
    let ctx = RpcTestContext::new("rpc-account-list-plan-type");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    let now = now_ts();
    storage
        .insert_account(&Account {
            id: "acc-plan-team".to_string(),
            label: "Team Account".to_string(),
            issuer: "https://auth.openai.com".to_string(),
            chatgpt_account_id: Some("org-team".to_string()),
            workspace_id: Some("org-team".to_string()),
            group_name: Some("team".to_string()),
            sort: 0,
            status: "active".to_string(),
            created_at: now,
            updated_at: now,
        })
        .expect("insert account");
    storage
        .insert_token(&Token {
            account_id: "acc-plan-team".to_string(),
            id_token: build_access_token("sub-team", "team@example.com", "org-team", "team"),
            access_token: build_access_token("sub-team", "team@example.com", "org-team", "team"),
            refresh_token: "refresh-team".to_string(),
            api_key_access_token: None,
            last_refresh: now,
        })
        .expect("insert token");
    storage
        .upsert_account_metadata("acc-plan-team", Some("主账号"), Some("高频,团队A"))
        .expect("insert account metadata");

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let req = JsonRpcRequest {
        id: 76.into(),
        method: "account/list".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let item = v
        .get("result")
        .and_then(|value| value.get("items"))
        .and_then(|value| value.as_array())
        .and_then(|items| items.first())
        .expect("account item");

    assert_eq!(
        item.get("planType").and_then(|value| value.as_str()),
        Some("team")
    );
    assert_eq!(
        item.get("note").and_then(|value| value.as_str()),
        Some("主账号")
    );
    assert_eq!(
        item.get("tags").and_then(|value| value.as_str()),
        Some("高频,团队A")
    );
    assert!(
        item.get("planTypeRaw").is_some(),
        "missing planTypeRaw field: {item}"
    );
}

/// 函数 `rpc_account_update_profile_updates_label_note_tags_and_sort`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_account_update_profile_updates_label_note_tags_and_sort() {
    let ctx = RpcTestContext::new("rpc-account-update-profile");
    ctx.seed_accounts(1);

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let req = JsonRpcRequest {
        id: 78.into(),
        method: "account/update".to_string(),
        params: Some(serde_json::json!({
            "accountId": "acc-0",
            "label": "主账号A",
            "note": "团队共享主号",
            "tags": "高频,团队A",
            "sort": 7
        })),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    assert_eq!(
        result.get("ok").and_then(|value| value.as_bool()),
        Some(true)
    );

    let storage = Storage::open(ctx.db_path()).expect("open db");
    let account = storage
        .find_account_by_id("acc-0")
        .expect("find account")
        .expect("account exists");
    assert_eq!(account.label, "主账号A");
    assert_eq!(account.sort, 7);

    let metadata = storage
        .find_account_metadata("acc-0")
        .expect("find account metadata")
        .expect("metadata exists");
    assert_eq!(metadata.note.as_deref(), Some("团队共享主号"));
    assert_eq!(metadata.tags.as_deref(), Some("高频,团队A"));
}

/// 函数 `rpc_app_settings_set_invalid_payload_returns_structured_error`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_app_settings_set_invalid_payload_returns_structured_error() {
    let _ctx = RpcTestContext::new("rpc-app-settings-invalid-payload");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 30.into(),
        method: "appSettings/set".to_string(),
        params: Some(serde_json::json!("invalid-payload")),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");

    let message = result
        .get("error")
        .and_then(|value| value.as_str())
        .expect("error message");
    assert!(
        message.starts_with("invalid app settings payload:"),
        "unexpected message: {message}"
    );
    assert_eq!(
        result.get("errorCode").and_then(|value| value.as_str()),
        Some("invalid_settings_payload")
    );
    let detail = result.get("errorDetail").expect("errorDetail");
    assert_eq!(
        detail.get("code").and_then(|value| value.as_str()),
        Some("invalid_settings_payload")
    );
    assert_eq!(
        detail.get("message").and_then(|value| value.as_str()),
        Some(message)
    );
}

/// 函数 `rpc_app_settings_can_roundtrip_free_account_max_model`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_app_settings_can_roundtrip_free_account_max_model() {
    let _ctx = RpcTestContext::new("rpc-app-settings-free-max-model");
    let set_server = codexmanager_service::start_one_shot_server().expect("start server");

    let set_req = JsonRpcRequest {
        id: 31.into(),
        method: "appSettings/set".to_string(),
        params: Some(serde_json::json!({
            "freeAccountMaxModel": "gpt-5.3-codex"
        })),
        trace: None,
    };
    let set_json = serde_json::to_string(&set_req).expect("serialize");
    let set_resp = post_rpc(&set_server.addr, &set_json);
    let set_result = set_resp.get("result").expect("result");
    assert_eq!(
        set_result
            .get("freeAccountMaxModel")
            .and_then(|value| value.as_str()),
        Some("gpt-5.3-codex")
    );

    let get_server = codexmanager_service::start_one_shot_server().expect("start server");
    let get_req = JsonRpcRequest {
        id: 32.into(),
        method: "appSettings/get".to_string(),
        params: None,
        trace: None,
    };
    let get_json = serde_json::to_string(&get_req).expect("serialize");
    let get_resp = post_rpc(&get_server.addr, &get_json);
    let get_result = get_resp.get("result").expect("result");
    assert_eq!(
        get_result
            .get("freeAccountMaxModel")
            .and_then(|value| value.as_str()),
        Some("gpt-5.3-codex")
    );
}

/// 函数 `rpc_account_list_active_filter_uses_backend_filtered_pagination`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_account_list_active_filter_uses_backend_filtered_pagination() {
    let ctx = RpcTestContext::new("rpc-account-list-active-filter");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    let now = now_ts();
    let accounts = [
        ("acc-active-1", "active", 0_i64, Some(20.0)),
        ("acc-active-2", "healthy", 1_i64, Some(30.0)),
        ("acc-low-1", "active", 2_i64, Some(85.0)),
        ("acc-inactive-1", "inactive", 3_i64, Some(10.0)),
        ("acc-no-snapshot", "active", 4_i64, None),
    ];
    for (id, status, sort, used_percent) in accounts {
        storage
            .insert_account(&Account {
                id: id.to_string(),
                label: id.to_string(),
                issuer: "https://auth.openai.com".to_string(),
                chatgpt_account_id: None,
                workspace_id: None,
                group_name: Some("group-a".to_string()),
                sort,
                status: status.to_string(),
                created_at: now + sort,
                updated_at: now + sort,
            })
            .expect("insert account");
        if let Some(used_percent) = used_percent {
            storage
                .insert_usage_snapshot(&UsageSnapshotRecord {
                    account_id: id.to_string(),
                    used_percent: Some(used_percent),
                    window_minutes: Some(300),
                    resets_at: None,
                    secondary_used_percent: None,
                    secondary_window_minutes: None,
                    secondary_resets_at: None,
                    credits_json: None,
                    captured_at: now + sort,
                })
                .expect("insert usage snapshot");
        }
    }

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let req = JsonRpcRequest {
        id: 30.into(),
        method: "account/list".to_string(),
        params: Some(serde_json::json!({
            "page": 1,
            "pageSize": 2,
            "filter": "active",
            "groupFilter": "group-a"
        })),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    let items = result
        .get("items")
        .and_then(|value| value.as_array())
        .expect("items array");

    assert_eq!(items.len(), 2, "unexpected filtered page size: {result}");
    assert_eq!(
        result.get("total").and_then(|value| value.as_i64()),
        Some(3)
    );
    let ids = items
        .iter()
        .map(|value| {
            value
                .get("id")
                .and_then(|value| value.as_str())
                .expect("item id")
        })
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["acc-active-1", "acc-active-2"]);
}

/// 函数 `rpc_account_delete_many_deletes_requested_accounts`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_account_delete_many_deletes_requested_accounts() {
    let ctx = RpcTestContext::new("rpc-account-delete-many");
    ctx.seed_accounts(4);
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 11.into(),
        method: "account/deleteMany".to_string(),
        params: Some(serde_json::json!({
            "accountIds": ["acc-1", "acc-3", "missing"]
        })),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");

    assert_eq!(
        result.get("requested").and_then(|value| value.as_u64()),
        Some(3)
    );
    assert_eq!(
        result.get("deleted").and_then(|value| value.as_u64()),
        Some(2)
    );
    assert_eq!(
        result.get("failed").and_then(|value| value.as_u64()),
        Some(1)
    );
    let deleted = result
        .get("deletedAccountIds")
        .and_then(|value| value.as_array())
        .expect("deleted ids");
    assert_eq!(deleted.len(), 2);

    let storage = Storage::open(ctx.db_path()).expect("open db");
    let remaining = storage.list_accounts().expect("list remaining");
    let ids = remaining
        .into_iter()
        .map(|item| item.id)
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["acc-0", "acc-2"]);
}

/// 函数 `rpc_account_delete_unavailable_free_removes_refresh_invalid_free_accounts`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_account_delete_unavailable_free_removes_refresh_invalid_free_accounts() {
    let ctx = RpcTestContext::new("rpc-account-delete-unavailable-free");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    let now = now_ts();
    storage
        .insert_account(&Account {
            id: "acc-free-invalid".to_string(),
            label: "Free Invalid".to_string(),
            issuer: "https://auth.openai.com".to_string(),
            chatgpt_account_id: Some("org-free-invalid".to_string()),
            workspace_id: Some("org-free-invalid".to_string()),
            group_name: None,
            sort: 0,
            status: "unavailable".to_string(),
            created_at: now,
            updated_at: now,
        })
        .expect("insert banned free account");
    storage
        .insert_token(&Token {
            account_id: "acc-free-invalid".to_string(),
            id_token: build_access_token(
                "sub-free-invalid",
                "free-invalid@example.com",
                "org-free-invalid",
                "free",
            ),
            access_token: build_access_token(
                "sub-free-invalid",
                "free-invalid@example.com",
                "org-free-invalid",
                "free",
            ),
            refresh_token: "refresh-free-invalid".to_string(),
            api_key_access_token: None,
            last_refresh: now,
        })
        .expect("insert free token");
    storage
        .insert_event(&Event {
            account_id: Some("acc-free-invalid".to_string()),
            event_type: "account_status_update".to_string(),
            message: "status=banned reason=account_deactivated".to_string(),
            created_at: now,
        })
        .expect("insert status reason");

    storage
        .insert_account(&Account {
            id: "acc-free-unavailable".to_string(),
            label: "Free Unavailable".to_string(),
            issuer: "https://auth.openai.com".to_string(),
            chatgpt_account_id: Some("org-free-unavailable".to_string()),
            workspace_id: Some("org-free-unavailable".to_string()),
            group_name: None,
            sort: 1,
            status: "unavailable".to_string(),
            created_at: now + 1,
            updated_at: now + 1,
        })
        .expect("insert unavailable free account");
    storage
        .insert_token(&Token {
            account_id: "acc-free-unavailable".to_string(),
            id_token: build_access_token(
                "sub-free-unavailable",
                "free-unavailable@example.com",
                "org-free-unavailable",
                "free",
            ),
            access_token: build_access_token(
                "sub-free-unavailable",
                "free-unavailable@example.com",
                "org-free-unavailable",
                "free",
            ),
            refresh_token: "refresh-free-unavailable".to_string(),
            api_key_access_token: None,
            last_refresh: now + 1,
        })
        .expect("insert unavailable token");

    storage
        .insert_account(&Account {
            id: "acc-pro-invalid".to_string(),
            label: "Pro Invalid".to_string(),
            issuer: "https://auth.openai.com".to_string(),
            chatgpt_account_id: Some("org-pro-invalid".to_string()),
            workspace_id: Some("org-pro-invalid".to_string()),
            group_name: None,
            sort: 1,
            status: "unavailable".to_string(),
            created_at: now + 1,
            updated_at: now + 1,
        })
        .expect("insert unavailable pro account");
    storage
        .insert_token(&Token {
            account_id: "acc-pro-invalid".to_string(),
            id_token: build_access_token(
                "sub-pro-invalid",
                "pro-invalid@example.com",
                "org-pro-invalid",
                "pro",
            ),
            access_token: build_access_token(
                "sub-pro-invalid",
                "pro-invalid@example.com",
                "org-pro-invalid",
                "pro",
            ),
            refresh_token: "refresh-pro-invalid".to_string(),
            api_key_access_token: None,
            last_refresh: now + 1,
        })
        .expect("insert pro token");

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let req = JsonRpcRequest {
        id: 77.into(),
        method: "account/deleteUnavailableFree".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize delete");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");

    assert_eq!(
        result.get("deleted").and_then(|value| value.as_u64()),
        Some(2)
    );
    let deleted_ids = result
        .get("deletedAccountIds")
        .and_then(|value| value.as_array())
        .expect("deleted ids");
    assert_eq!(deleted_ids.len(), 2);
    assert_eq!(deleted_ids[0].as_str(), Some("acc-free-invalid"));
    assert_eq!(deleted_ids[1].as_str(), Some("acc-free-unavailable"));

    let remaining = storage.list_accounts().expect("list accounts");
    let remaining_ids = remaining
        .into_iter()
        .map(|item| item.id)
        .collect::<Vec<_>>();
    assert_eq!(remaining_ids, vec!["acc-pro-invalid"]);
}

/// 函数 `rpc_account_update_status_toggles_manual_enable_disable`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_account_update_status_toggles_manual_enable_disable() {
    let ctx = RpcTestContext::new("rpc-account-update-status");
    ctx.seed_accounts(1);

    let disable_server = codexmanager_service::start_one_shot_server().expect("start server");
    let disable_req = JsonRpcRequest {
        id: 12.into(),
        method: "account/update".to_string(),
        params: Some(serde_json::json!({
            "accountId": "acc-0",
            "status": "disabled"
        })),
        trace: None,
    };
    let disable_json = serde_json::to_string(&disable_req).expect("serialize");
    let disable_resp = post_rpc(&disable_server.addr, &disable_json);
    let disable_result = disable_resp.get("result").expect("result");
    assert_eq!(
        disable_result.get("ok").and_then(|value| value.as_bool()),
        Some(true)
    );

    let storage = Storage::open(ctx.db_path()).expect("open db");
    let disabled = storage
        .find_account_by_id("acc-0")
        .expect("find account")
        .expect("account exists");
    assert_eq!(disabled.status, "disabled");

    let enable_server = codexmanager_service::start_one_shot_server().expect("start server");
    let enable_req = JsonRpcRequest {
        id: 13.into(),
        method: "account/update".to_string(),
        params: Some(serde_json::json!({
            "accountId": "acc-0",
            "status": "active"
        })),
        trace: None,
    };
    let enable_json = serde_json::to_string(&enable_req).expect("serialize");
    let enable_resp = post_rpc(&enable_server.addr, &enable_json);
    let enable_result = enable_resp.get("result").expect("result");
    assert_eq!(
        enable_result.get("ok").and_then(|value| value.as_bool()),
        Some(true)
    );

    let active = storage
        .find_account_by_id("acc-0")
        .expect("find account")
        .expect("account exists");
    assert_eq!(active.status, "active");
}

/// 函数 `rpc_login_start_returns_url`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_login_start_returns_url() {
    let _ctx = RpcTestContext::new("rpc-login-start");
    let _login_addr_guard = EnvGuard::set("CODEXMANAGER_LOGIN_ADDR", "127.0.0.1:0");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 4.into(),
        method: "account/login/start".to_string(),
        params: Some(serde_json::json!({"type": "chatgpt", "openBrowser": false})),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    assert_eq!(result.get("type").and_then(|v| v.as_str()), Some("chatgpt"));
    let auth_url = result.get("authUrl").and_then(|v| v.as_str()).unwrap();
    let login_id = result.get("loginId").and_then(|v| v.as_str()).unwrap();
    assert!(auth_url.contains("oauth/authorize"));
    assert!(!login_id.is_empty());
}

/// 函数 `rpc_login_start_returns_api_key_variant`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_login_start_returns_api_key_variant() {
    let _ctx = RpcTestContext::new("rpc-login-api-key");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 44.into(),
        method: "account/login/start".to_string(),
        params: Some(serde_json::json!({"type": "apiKey", "openBrowser": false})),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    assert_eq!(
        result.get("type").and_then(|value| value.as_str()),
        Some("apiKey")
    );
}

/// 函数 `rpc_login_start_chatgpt_device_code_returns_user_code`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_login_start_chatgpt_device_code_returns_user_code() {
    let _ctx = RpcTestContext::new("rpc-login-device-code");
    let (issuer, request_rx, request_join) = start_mock_device_login_server();
    let _issuer_guard = EnvGuard::set("CODEXMANAGER_ISSUER", &issuer);

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let req = JsonRpcRequest {
        id: 4.into(),
        method: "account/login/start".to_string(),
        params: Some(serde_json::json!({"type": "chatgptDeviceCode", "openBrowser": false})),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    assert_eq!(
        result.get("type").and_then(|v| v.as_str()),
        Some("chatgptDeviceCode")
    );
    assert!(result
        .get("verificationUrl")
        .and_then(|v| v.as_str())
        .is_some_and(|value| value.contains("/codex/device")));
    assert_eq!(
        result.get("userCode").and_then(|v| v.as_str()),
        Some("ABCD-1234")
    );
    let login_id = result
        .get("loginId")
        .and_then(|v| v.as_str())
        .expect("login id")
        .to_string();

    let mut requests = Vec::new();
    for _ in 0..4 {
        requests.push(
            request_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("receive device request"),
        );
    }
    request_join.join().expect("join mock device server");

    assert_eq!(
        requests[0].path, "/api/accounts/deviceauth/usercode",
        "unexpected first request: {requests:?}"
    );
    assert!(requests[0].body.contains("client_id"));
    assert_eq!(requests[1].path, "/api/accounts/deviceauth/token");
    assert!(requests[1]
        .body
        .contains("\"device_auth_id\":\"device-auth-123\""));
    assert!(requests[1].body.contains("\"user_code\":\"ABCD-1234\""));
    assert_eq!(requests[2].path, "/oauth/token");
    assert!(requests[2].body.contains("grant_type=authorization_code"));
    assert_eq!(requests[3].path, "/oauth/token");
    assert!(requests[3]
        .body
        .contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Atoken-exchange"));

    let status_server = codexmanager_service::start_one_shot_server().expect("start server");
    let status_req = JsonRpcRequest {
        id: 5.into(),
        method: "account/login/status".to_string(),
        params: Some(serde_json::json!({ "loginId": login_id })),
        trace: None,
    };
    let status_json = serde_json::to_string(&status_req).expect("serialize status");
    let status_resp = post_rpc(&status_server.addr, &status_json);
    let status_result = status_resp.get("result").expect("status result");
    assert_eq!(
        status_result.get("status").and_then(|value| value.as_str()),
        Some("success")
    );

    let storage = Storage::open(_ctx.db_path()).expect("open db");
    let accounts = storage.list_accounts().expect("list accounts");
    assert!(
        accounts
            .iter()
            .any(|account| account.id.contains("sub-device")),
        "device login should persist an account: {accounts:?}"
    );
}

/// 函数 `rpc_chatgpt_auth_tokens_login_read_logout_roundtrip`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_chatgpt_auth_tokens_login_read_logout_roundtrip() {
    let ctx = RpcTestContext::new("rpc-chatgpt-auth-tokens-roundtrip");
    let access_token = build_access_token(
        "sub-external",
        "embedded@example.com",
        "org-embedded",
        "pro",
    );

    let login_req = JsonRpcRequest {
        id: 41.into(),
        method: "account/login/start".to_string(),
        params: Some(serde_json::json!({
            "type": "chatgptAuthTokens",
            "accessToken": access_token,
            "chatgptAccountId": "org-embedded",
            "chatgptPlanType": "pro"
        })),
        trace: None,
    };
    let login_json = serde_json::to_string(&login_req).expect("serialize login");
    let login_server = codexmanager_service::start_one_shot_server().expect("start server");
    let login_resp = post_rpc(&login_server.addr, &login_json);
    let login_result = login_resp.get("result").expect("login result");
    assert_eq!(
        login_result.get("type").and_then(|value| value.as_str()),
        Some("chatgptAuthTokens")
    );

    let read_req = JsonRpcRequest {
        id: 42.into(),
        method: "account/read".to_string(),
        params: Some(serde_json::json!({ "refreshToken": false })),
        trace: None,
    };
    let read_json = serde_json::to_string(&read_req).expect("serialize read");
    let read_server = codexmanager_service::start_one_shot_server().expect("start server");
    let read_resp = post_rpc(&read_server.addr, &read_json);
    let read_result = read_resp.get("result").expect("read result");
    let account = read_result.get("account").expect("current account");
    assert!(read_result.get("authMode").is_none());
    assert_eq!(
        account.get("email").and_then(|value| value.as_str()),
        Some("embedded@example.com")
    );
    assert_eq!(
        account.get("planType").and_then(|value| value.as_str()),
        Some("pro")
    );
    assert_eq!(
        account
            .get("chatgptAccountId")
            .and_then(|value| value.as_str()),
        Some("org-embedded")
    );

    let logout_req = JsonRpcRequest {
        id: 43.into(),
        method: "account/logout".to_string(),
        params: None,
        trace: None,
    };
    let logout_json = serde_json::to_string(&logout_req).expect("serialize logout");
    let logout_server = codexmanager_service::start_one_shot_server().expect("start server");
    let logout_resp = post_rpc(&logout_server.addr, &logout_json);
    let logout_result = logout_resp.get("result").expect("logout result");
    assert!(logout_result
        .as_object()
        .is_some_and(|value| value.is_empty()));

    let read_after_logout_server =
        codexmanager_service::start_one_shot_server().expect("start server");
    let read_after_logout = post_rpc(&read_after_logout_server.addr, &read_json);
    let read_after_logout_result = read_after_logout.get("result").expect("read result");
    assert!(read_after_logout_result.get("account").unwrap().is_null());

    let storage = Storage::open(ctx.db_path()).expect("open db");
    let account_id = storage
        .list_accounts()
        .expect("list accounts")
        .into_iter()
        .find(|account| account.chatgpt_account_id.as_deref() == Some("org-embedded"))
        .map(|account| account.id)
        .expect("account id");
    let account = storage
        .find_account_by_id(&account_id)
        .expect("find account")
        .expect("account exists");
    assert_eq!(account.status, "inactive");
}

/// 函数 `rpc_chatgpt_auth_tokens_refresh_updates_access_token`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_chatgpt_auth_tokens_refresh_updates_access_token() {
    let _ctx = RpcTestContext::new("rpc-chatgpt-auth-tokens-refresh");
    let refreshed_access_token =
        build_access_token("sub-refresh", "refreshed@example.com", "org-refresh", "pro");
    let refresh_response = serde_json::json!({
        "access_token": refreshed_access_token,
        "refresh_token": "refresh-token-new"
    });
    let (issuer, refresh_rx, refresh_join) = start_mock_oauth_token_server(
        200,
        serde_json::to_string(&refresh_response).expect("serialize refresh response"),
    );
    let _issuer_guard = EnvGuard::set("CODEXMANAGER_ISSUER", &issuer);
    let _client_id_guard = EnvGuard::set("CODEXMANAGER_CLIENT_ID", "client-test-rpc-refresh");

    let login_req = JsonRpcRequest {
        id: 44.into(),
        method: "account/login/start".to_string(),
        params: Some(serde_json::json!({
            "type": "chatgptAuthTokens",
            "accessToken": build_access_token(
                "sub-refresh",
                "initial@example.com",
                "org-refresh",
                "pro"
            ),
            "refreshToken": "refresh-token-old",
            "chatgptAccountId": "org-refresh"
        })),
        trace: None,
    };
    let login_json = serde_json::to_string(&login_req).expect("serialize login");
    let login_server = codexmanager_service::start_one_shot_server().expect("start server");
    let login_resp = post_rpc(&login_server.addr, &login_json);
    let login_result = login_resp.get("result").expect("login result");
    assert_eq!(
        login_result.get("type").and_then(|value| value.as_str()),
        Some("chatgptAuthTokens")
    );

    let refresh_req = JsonRpcRequest {
        id: 45.into(),
        method: "account/chatgptAuthTokens/refresh".to_string(),
        params: Some(serde_json::json!({
            "reason": "unauthorized",
            "previousAccountId": "org-refresh"
        })),
        trace: None,
    };
    let refresh_json = serde_json::to_string(&refresh_req).expect("serialize refresh");
    let refresh_server = codexmanager_service::start_one_shot_server().expect("start server");
    let refresh_rpc_resp = post_rpc(&refresh_server.addr, &refresh_json);
    let refresh_result = refresh_rpc_resp.get("result").expect("refresh result");
    assert_eq!(
        refresh_result
            .get("chatgptAccountId")
            .and_then(|value| value.as_str()),
        Some("org-refresh")
    );
    assert_eq!(
        refresh_result
            .get("accessToken")
            .and_then(|value| value.as_str()),
        Some(refreshed_access_token.as_str())
    );

    let refresh_body = refresh_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("receive refresh request");
    refresh_join.join().expect("join mock oauth server");
    assert!(refresh_body.contains("grant_type=refresh_token"));
    assert!(refresh_body.contains("refresh_token=refresh-token-old"));

    let storage =
        Storage::open(std::env::var("CODEXMANAGER_DB_PATH").expect("db path")).expect("open db");
    let account_id = storage
        .list_accounts()
        .expect("list accounts")
        .into_iter()
        .find(|account| account.chatgpt_account_id.as_deref() == Some("org-refresh"))
        .map(|account| account.id)
        .expect("account id");
    let token = storage
        .find_token_by_account_id(&account_id)
        .expect("find token")
        .expect("token exists");
    assert_eq!(token.access_token, refreshed_access_token);
    assert_eq!(token.refresh_token, "refresh-token-new");
}

/// 函数 `rpc_usage_read_empty`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_usage_read_empty() {
    let _ctx = RpcTestContext::new("rpc-usage-read");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 5.into(),
        method: "account/usage/read".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    assert!(result.get("snapshot").is_some());
}

/// 函数 `rpc_login_status_pending`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_login_status_pending() {
    let _ctx = RpcTestContext::new("rpc-login-status");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 6.into(),
        method: "account/login/status".to_string(),
        params: Some(serde_json::json!({"loginId": "login-1"})),
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    assert!(result.get("status").is_some());
}

/// 函数 `rpc_usage_list_empty`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_usage_list_empty() {
    let _ctx = RpcTestContext::new("rpc-usage-list");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 7.into(),
        method: "account/usage/list".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");
    let items = result
        .get("items")
        .and_then(|value| value.as_array())
        .expect("items array");
    assert!(
        items.is_empty(),
        "expected empty usage items, got: {result}"
    );
}

/// 函数 `rpc_usage_aggregate_returns_backend_summary`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_usage_aggregate_returns_backend_summary() {
    let ctx = RpcTestContext::new("rpc-usage-aggregate");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    let now = now_ts();

    storage
        .insert_account(&Account {
            id: "acc-pro".to_string(),
            label: "Pro".to_string(),
            issuer: "https://auth.openai.com".to_string(),
            chatgpt_account_id: None,
            workspace_id: None,
            group_name: None,
            sort: 0,
            status: "active".to_string(),
            created_at: now,
            updated_at: now,
        })
        .expect("insert pro account");
    storage
        .insert_account(&Account {
            id: "acc-free".to_string(),
            label: "Free".to_string(),
            issuer: "https://auth.openai.com".to_string(),
            chatgpt_account_id: None,
            workspace_id: None,
            group_name: None,
            sort: 1,
            status: "active".to_string(),
            created_at: now + 1,
            updated_at: now + 1,
        })
        .expect("insert free account");

    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-pro".to_string(),
            used_percent: Some(10.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: Some(40.0),
            secondary_window_minutes: Some(10080),
            secondary_resets_at: None,
            credits_json: None,
            captured_at: now,
        })
        .expect("insert pro usage");
    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-free".to_string(),
            used_percent: Some(20.0),
            window_minutes: Some(10080),
            resets_at: None,
            secondary_used_percent: None,
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: Some(r#"{"planType":"free"}"#.to_string()),
            captured_at: now,
        })
        .expect("insert free usage");

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let req = JsonRpcRequest {
        id: 71.into(),
        method: "account/usage/aggregate".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let v = post_rpc(&server.addr, &json);
    let result = v.get("result").expect("result");

    assert_eq!(
        result
            .get("primaryBucketCount")
            .and_then(|value| value.as_i64()),
        Some(1)
    );
    assert_eq!(
        result
            .get("primaryRemainPercent")
            .and_then(|value| value.as_i64()),
        Some(90)
    );
    assert_eq!(
        result
            .get("secondaryBucketCount")
            .and_then(|value| value.as_i64()),
        Some(2)
    );
    assert_eq!(
        result
            .get("secondaryRemainPercent")
            .and_then(|value| value.as_i64()),
        Some(70)
    );
}

/// 函数 `rpc_requestlog_list_and_summary_support_pagination`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_requestlog_list_and_summary_support_pagination() {
    let ctx = RpcTestContext::new("rpc-requestlog-page");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");

    for index in 0..4_i64 {
        let created_at = now_ts() + index;
        let status_code = if index < 2 { Some(200) } else { Some(502) };
        let request_log_id = storage
            .insert_request_log(&RequestLog {
                trace_id: Some(format!("trc-page-{index}")),
                key_id: Some("gk-page".to_string()),
                account_id: Some("acc-page".to_string()),
                initial_account_id: Some("acc-free".to_string()),
                attempted_account_ids_json: Some(r#"["acc-free","acc-page"]"#.to_string()),
                request_path: "/v1/responses".to_string(),
                original_path: Some("/v1/responses".to_string()),
                adapted_path: Some("/v1/responses".to_string()),
                method: "POST".to_string(),
                model: Some("gpt-5".to_string()),
                reasoning_effort: Some("medium".to_string()),
                response_adapter: Some("Passthrough".to_string()),
                upstream_url: Some("https://chatgpt.com/backend-api/codex/responses".to_string()),
                aggregate_api_supplier_name: None,
                aggregate_api_url: None,
                status_code,
                duration_ms: Some(500 + index),
                input_tokens: None,
                cached_input_tokens: None,
                output_tokens: None,
                total_tokens: None,
                reasoning_output_tokens: None,
                upstream_actual_cost: Some(0.01),
                error: if status_code == Some(502) {
                    Some("stream interrupted".to_string())
                } else {
                    None
                },
                created_at,
                ..Default::default()
            })
            .expect("insert request log");
        storage
            .insert_request_token_stat(&RequestTokenStat {
                request_log_id,
                key_id: Some("gk-page".to_string()),
                account_id: Some("acc-page".to_string()),
                model: Some("gpt-5".to_string()),
                input_tokens: Some(10),
                cached_input_tokens: Some(1),
                output_tokens: Some(2),
                total_tokens: Some(20 + index),
                reasoning_output_tokens: Some(0),
                created_at,
            })
            .expect("insert token stat");
    }

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let list_req = JsonRpcRequest {
        id: 72.into(),
        method: "requestlog/list".to_string(),
        params: Some(serde_json::json!({
            "page": 2,
            "pageSize": 1,
            "statusFilter": "5xx"
        })),
        trace: None,
    };
    let list_json = serde_json::to_string(&list_req).expect("serialize requestlog list");
    let list_resp = post_rpc(&server.addr, &list_json);
    let list_result = list_resp.get("result").expect("requestlog list result");
    assert_eq!(
        list_result.get("total").and_then(|value| value.as_i64()),
        Some(2)
    );
    assert_eq!(
        list_result.get("page").and_then(|value| value.as_i64()),
        Some(2)
    );
    assert_eq!(
        list_result.get("pageSize").and_then(|value| value.as_i64()),
        Some(1)
    );
    let items = list_result
        .get("items")
        .and_then(|value| value.as_array())
        .expect("requestlog items");
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].get("traceId").and_then(|value| value.as_str()),
        Some("trc-page-2")
    );
    assert_eq!(
        items[0]
            .get("initialAccountId")
            .and_then(|value| value.as_str()),
        Some("acc-free")
    );
    assert_eq!(
        items[0]
            .get("attemptedAccountIds")
            .and_then(|value| value.as_array())
            .map(|items| items.len()),
        Some(2)
    );

    let summary_server = codexmanager_service::start_one_shot_server().expect("start server");
    let summary_req = JsonRpcRequest {
        id: 73.into(),
        method: "requestlog/summary".to_string(),
        params: Some(serde_json::json!({
            "statusFilter": "5xx"
        })),
        trace: None,
    };
    let summary_json = serde_json::to_string(&summary_req).expect("serialize requestlog summary");
    let summary_resp = post_rpc(&summary_server.addr, &summary_json);
    let summary_result = summary_resp
        .get("result")
        .expect("requestlog summary result");
    assert_eq!(
        summary_result
            .get("totalCount")
            .and_then(|value| value.as_i64()),
        Some(4)
    );
    assert_eq!(
        summary_result
            .get("filteredCount")
            .and_then(|value| value.as_i64()),
        Some(2)
    );
    assert_eq!(
        summary_result
            .get("errorCount")
            .and_then(|value| value.as_i64()),
        Some(2)
    );
    assert_eq!(
        summary_result
            .get("totalTokens")
            .and_then(|value| value.as_i64()),
        Some(45)
    );
}

/// 函数 `rpc_requestlog_model_usage_groups_today_tokens_by_model`
///
/// 作者: gaohongshun
///
/// 时间: 2026-09-17
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_requestlog_model_usage_groups_today_tokens_by_model() {
    let ctx = RpcTestContext::new("rpc-requestlog-model-usage");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");

    let created_at = now_ts();
    for (model, input_tokens, cached_input_tokens, output_tokens) in [
        ("gpt-5", 100_i64, 80_i64, 20_i64),
        ("gpt-5", 50, 0, 10),
        ("deepseek-chat", 10, 5, 1),
    ] {
        let request_log_id = storage
            .insert_request_log(&RequestLog {
                key_id: Some("gk-model".to_string()),
                request_path: "/v1/responses".to_string(),
                method: "POST".to_string(),
                model: Some(model.to_string()),
                created_at,
                ..Default::default()
            })
            .expect("insert request log");
        storage
            .insert_request_token_stat(&RequestTokenStat {
                request_log_id,
                key_id: Some("gk-model".to_string()),
                account_id: None,
                model: Some(model.to_string()),
                input_tokens: Some(input_tokens),
                cached_input_tokens: Some(cached_input_tokens),
                output_tokens: Some(output_tokens),
                total_tokens: None,
                reasoning_output_tokens: None,
                created_at,
            })
            .expect("insert token stat");
    }

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let req = JsonRpcRequest {
        id: 73.into(),
        method: "requestlog/model_usage".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize model usage request");
    let v = post_rpc(&server.addr, &json);
    let items = v
        .get("result")
        .and_then(|value| value.get("items"))
        .and_then(|value| value.as_array())
        .expect("model usage items");

    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0].get("model").and_then(|value| value.as_str()),
        Some("gpt-5")
    );
    assert_eq!(
        items[0].get("requestCount").and_then(|value| value.as_i64()),
        Some(2)
    );
    assert_eq!(
        items[0].get("inputTokens").and_then(|value| value.as_i64()),
        Some(150)
    );
    assert_eq!(
        items[0]
            .get("cachedInputTokens")
            .and_then(|value| value.as_i64()),
        Some(80)
    );
    assert_eq!(
        items[0].get("totalTokens").and_then(|value| value.as_i64()),
        Some(100)
    );
    assert_eq!(
        items[1].get("model").and_then(|value| value.as_str()),
        Some("deepseek-chat")
    );
    assert_eq!(
        items[1].get("totalTokens").and_then(|value| value.as_i64()),
        Some(6)
    );
}

#[test]
fn rpc_requestlog_images_read_and_clear_remove_cached_assets() {
    let ctx = RpcTestContext::new("rpc-requestlog-images");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    let created_at = now_ts();
    let date = request_asset_date_dir(created_at);
    let image_key = format!("{date}/trc-image-0.png");
    let image_path = ctx.dir.join("request-log-images").join(&image_key);
    fs::create_dir_all(image_path.parent().expect("image parent")).expect("create image directory");
    fs::write(&image_path, b"\x89PNG\r\n\x1a\n").expect("write cached image");
    let image_results_json =
        format!(r#"[{{"storageKey":"{image_key}","mimeType":"image/png","byteLength":8}}]"#);
    let request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-image".to_string()),
            request_path: "/v1/images/generations".to_string(),
            method: "POST".to_string(),
            model_type: Some("image".to_string()),
            image_results_json: Some(image_results_json),
            status_code: Some(200),
            created_at,
            ..Default::default()
        })
        .expect("insert image request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id,
            input_tokens: Some(100),
            total_tokens: Some(100),
            created_at,
            ..Default::default()
        })
        .expect("insert token stat");

    let list_server = codexmanager_service::start_one_shot_server().expect("start list server");
    let list_request = JsonRpcRequest {
        id: 801.into(),
        method: "requestlog/list".to_string(),
        params: Some(serde_json::json!({ "modelType": "image" })),
        trace: None,
    };
    let list_response = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_request).expect("serialize list request"),
    );
    let list_item = &list_response["result"]["items"][0];
    assert_eq!(
        list_item["imageResults"][0]["storageKey"].as_str(),
        Some(image_key.as_str())
    );
    assert!(list_item.get("dataUrl").is_none());

    let read_server = codexmanager_service::start_one_shot_server().expect("start read server");
    let read_request = JsonRpcRequest {
        id: 802.into(),
        method: "requestlog/images/read".to_string(),
        params: Some(serde_json::json!({ "traceId": "trc-image" })),
        trace: None,
    };
    let read_response = post_rpc(
        &read_server.addr,
        &serde_json::to_string(&read_request).expect("serialize read request"),
    );
    assert!(read_response["result"][0]["dataUrl"]
        .as_str()
        .is_some_and(|value| value.starts_with("data:image/png;base64,")));

    let clear_server = codexmanager_service::start_one_shot_server().expect("start clear server");
    let clear_request = JsonRpcRequest {
        id: 803.into(),
        method: "requestlog/clear".to_string(),
        params: None,
        trace: None,
    };
    let clear_response = post_rpc(
        &clear_server.addr,
        &serde_json::to_string(&clear_request).expect("serialize clear request"),
    );
    assert_eq!(clear_response["result"]["ok"], true);
    assert!(!image_path.exists());
    assert!(storage
        .list_request_logs(None, 20)
        .expect("list cleared request logs")
        .is_empty());
    let token_summary = storage
        .summarize_request_logs_between(0, now_ts() + 1)
        .expect("summarize preserved token stats");
    assert_eq!(token_summary.input_tokens, 100);
}

#[test]
fn rpc_requestlog_body_read_returns_captured_text() {
    let ctx = RpcTestContext::new("rpc-requestlog-bodies");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    let created_at = now_ts();
    storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-body".to_string()),
            request_path: "/v1/responses".to_string(),
            method: "POST".to_string(),
            model: Some("gpt-5".to_string()),
            status_code: Some(200),
            created_at,
            ..Default::default()
        })
        .expect("insert request log");
    let body_dir = ctx
        .dir
        .join("request-log-bodies")
        .join(request_asset_date_dir(created_at));
    fs::create_dir_all(&body_dir).expect("create request-log body directory");
    write_gzip_asset(&body_dir.join("trc-body-request.gz"), r#"{"input":"你好"}"#);
    write_gzip_asset(
        &body_dir.join("trc-body-response.gz"),
        "你好，有什么可以帮你？",
    );

    let list_server = codexmanager_service::start_one_shot_server().expect("start list server");
    let list_request = JsonRpcRequest {
        id: 811.into(),
        method: "requestlog/list".to_string(),
        params: Some(serde_json::json!({})),
        trace: None,
    };
    let list_response = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_request).expect("serialize list request"),
    );
    let list_item = &list_response["result"]["items"][0];
    assert_eq!(list_item["hasRequestBody"], true);
    assert_eq!(list_item["hasResponseBody"], true);
    assert!(list_item.get("requestBody").is_none());

    let read_server = codexmanager_service::start_one_shot_server().expect("start read server");
    let read_request = JsonRpcRequest {
        id: 812.into(),
        method: "requestlog/body/read".to_string(),
        params: Some(serde_json::json!({ "traceId": "trc-body" })),
        trace: None,
    };
    let read_response = post_rpc(
        &read_server.addr,
        &serde_json::to_string(&read_request).expect("serialize read request"),
    );
    assert_eq!(
        read_response["result"]["requestBody"].as_str(),
        Some(r#"{"input":"你好"}"#)
    );
    assert_eq!(
        read_response["result"]["responseBody"].as_str(),
        Some("你好，有什么可以帮你？")
    );

    let missing_server =
        codexmanager_service::start_one_shot_server().expect("start missing server");
    let missing_request = JsonRpcRequest {
        id: 813.into(),
        method: "requestlog/body/read".to_string(),
        params: Some(serde_json::json!({ "traceId": "trc-missing" })),
        trace: None,
    };
    let missing_response = post_rpc(
        &missing_server.addr,
        &serde_json::to_string(&missing_request).expect("serialize missing request"),
    );
    assert!(missing_response["result"]["requestBody"].is_null());
    assert!(missing_response["result"]["responseBody"].is_null());
}

/// 函数 `rpc_apikey_update_model_updates_name_with_chinese`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_apikey_update_model_updates_name_with_chinese() {
    let ctx = RpcTestContext::new("rpc-apikey-update-name");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    storage
        .insert_api_key(&codexmanager_core::storage::ApiKey {
            id: "gk-update-name".to_string(),
            name: Some("old-name".to_string()),
            group_name: Some("旧分组".to_string()),
            model_slug: Some("gpt-5.4".to_string()),
            reasoning_effort: Some("medium".to_string()),
            service_tier: None,
            rotation_strategy: "account_rotation".to_string(),
            aggregate_api_id: None,
            aggregate_api_url: None,
            client_type: "codex".to_string(),
            protocol_type: "openai_compat".to_string(),
            auth_scheme: "authorization_bearer".to_string(),
            upstream_base_url: None,
            static_headers_json: None,
            key_hash: "hash-update-name".to_string(),
            allowed_models: Vec::new(),
            status: "active".to_string(),
            created_at: now_ts(),
            last_used_at: None,
        })
        .expect("insert api key");

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let update_req = JsonRpcRequest {
        id: 74.into(),
        method: "apikey/updateModel".to_string(),
        params: Some(serde_json::json!({
            "id": "gk-update-name",
            "name": "中文名称",
            "groupName": "生产组",
            "modelSlug": "gpt-5.4",
            "reasoningEffort": "medium"
        })),
        trace: None,
    };
    let update_json = serde_json::to_string(&update_req).expect("serialize apikey update");
    let update_resp = post_rpc(&server.addr, &update_json);
    assert_eq!(
        update_resp
            .get("result")
            .and_then(|value| value.get("ok"))
            .and_then(|value| value.as_bool()),
        Some(true)
    );

    let list_server = codexmanager_service::start_one_shot_server().expect("start server");
    let list_req = JsonRpcRequest {
        id: 75.into(),
        method: "apikey/list".to_string(),
        params: None,
        trace: None,
    };
    let list_json = serde_json::to_string(&list_req).expect("serialize apikey list");
    let list_resp = post_rpc(&list_server.addr, &list_json);
    let items = list_resp
        .get("result")
        .and_then(|value| value.get("items"))
        .and_then(|value| value.as_array())
        .expect("apikey items");
    let updated = items
        .iter()
        .find(|value| {
            value
                .get("id")
                .and_then(|item| item.as_str())
                .map(|id| id == "gk-update-name")
                .unwrap_or(false)
        })
        .expect("updated api key");
    assert_eq!(
        updated.get("name").and_then(|value| value.as_str()),
        Some("中文名称")
    );
    assert_eq!(
        updated.get("groupName").and_then(|value| value.as_str()),
        Some("生产组")
    );
}

/// 函数 `rpc_apikey_allowed_models_create_and_update`
///
/// 作者: gaohongshun
///
/// 时间: 2026-09-17
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_apikey_allowed_models_create_and_update() {
    let ctx = RpcTestContext::new("rpc-apikey-allowed-models");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");

    let create_server = codexmanager_service::start_one_shot_server().expect("start server");
    let create_req = JsonRpcRequest {
        id: 78.into(),
        method: "apikey/create".to_string(),
        params: Some(serde_json::json!({
            "protocolType": "openai_compat",
            "allowedModels": ["gpt-5", " GPT-5 ", "gpt-5-mini"]
        })),
        trace: None,
    };
    let create_resp = post_rpc(
        &create_server.addr,
        &serde_json::to_string(&create_req).expect("serialize apikey create"),
    );
    let key_id = create_resp
        .get("result")
        .and_then(|value| value.get("id"))
        .and_then(|value| value.as_str())
        .expect("created api key id")
        .to_string();

    let list_server = codexmanager_service::start_one_shot_server().expect("start server");
    let list_req = JsonRpcRequest {
        id: 79.into(),
        method: "apikey/list".to_string(),
        params: None,
        trace: None,
    };
    let list_resp = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_req).expect("serialize apikey list"),
    );
    let created = list_resp["result"]["items"]
        .as_array()
        .expect("apikey items")
        .iter()
        .find(|value| value["id"] == key_id.as_str())
        .expect("created api key");
    assert_eq!(
        created["allowedModels"],
        serde_json::json!(["gpt-5", "GPT-5", "gpt-5-mini"])
    );

    let update_server = codexmanager_service::start_one_shot_server().expect("start server");
    let update_req = JsonRpcRequest {
        id: 80.into(),
        method: "apikey/updateModel".to_string(),
        params: Some(serde_json::json!({
            "id": key_id,
            "allowedModels": null
        })),
        trace: None,
    };
    let update_resp = post_rpc(
        &update_server.addr,
        &serde_json::to_string(&update_req).expect("serialize apikey update"),
    );
    assert_eq!(update_resp["result"]["ok"].as_bool(), Some(true));

    let list_server = codexmanager_service::start_one_shot_server().expect("start server");
    let list_resp = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_req).expect("serialize apikey list"),
    );
    let updated = list_resp["result"]["items"]
        .as_array()
        .expect("apikey items")
        .iter()
        .find(|value| value["id"] == key_id.as_str())
        .expect("updated api key");
    assert_eq!(updated["allowedModels"], serde_json::json!([]));
}

/// 函数 `rpc_apikey_excluded_aggregate_apis_create_and_update`
///
/// 作者: gaohongshun
///
/// 时间: 2026-10-08
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_apikey_excluded_aggregate_apis_create_and_update() {
    let ctx = RpcTestContext::new("rpc-apikey-excluded-aggregate-apis");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");

    let create_server = codexmanager_service::start_one_shot_server().expect("start server");
    let create_req = JsonRpcRequest {
        id: 81.into(),
        method: "apikey/create".to_string(),
        params: Some(serde_json::json!({
            "protocolType": "openai_compat",
            "rotationStrategy": "aggregate_api_rotation",
            "excludedAggregateApiIds": ["agg-b", " agg-a ", "agg-a"]
        })),
        trace: None,
    };
    let create_resp = post_rpc(
        &create_server.addr,
        &serde_json::to_string(&create_req).expect("serialize apikey create"),
    );
    let key_id = create_resp
        .get("result")
        .and_then(|value| value.get("id"))
        .and_then(|value| value.as_str())
        .expect("created api key id")
        .to_string();

    let list_server = codexmanager_service::start_one_shot_server().expect("start server");
    let list_req = JsonRpcRequest {
        id: 82.into(),
        method: "apikey/list".to_string(),
        params: None,
        trace: None,
    };
    let list_resp = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_req).expect("serialize apikey list"),
    );
    let created = list_resp["result"]["items"]
        .as_array()
        .expect("apikey items")
        .iter()
        .find(|value| value["id"] == key_id.as_str())
        .expect("created api key");
    assert_eq!(
        created["excludedAggregateApiIds"],
        serde_json::json!(["agg-b", "agg-a"])
    );

    let update_server = codexmanager_service::start_one_shot_server().expect("start server");
    let update_req = JsonRpcRequest {
        id: 83.into(),
        method: "apikey/updateModel".to_string(),
        params: Some(serde_json::json!({
            "id": key_id,
            "excludedAggregateApiIds": []
        })),
        trace: None,
    };
    let update_resp = post_rpc(
        &update_server.addr,
        &serde_json::to_string(&update_req).expect("serialize apikey update"),
    );
    assert_eq!(update_resp["result"]["ok"].as_bool(), Some(true));

    let list_server = codexmanager_service::start_one_shot_server().expect("start server");
    let list_resp = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_req).expect("serialize apikey list"),
    );
    let updated = list_resp["result"]["items"]
        .as_array()
        .expect("apikey items")
        .iter()
        .find(|value| value["id"] == key_id.as_str())
        .expect("updated api key");
    assert_eq!(updated["excludedAggregateApiIds"], serde_json::json!([]));
}

/// 函数 `rpc_apikey_models_include_aggregate_api_models`
///
/// 作者: gaohongshun
///
/// 时间: 2026-09-17
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_apikey_models_include_aggregate_api_models() {
    let ctx = RpcTestContext::new("rpc-apikey-models-aggregate");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    let now = now_ts();

    for (id, provider_type, status, models) in [
        (
            "agg-picker-codex",
            "codex",
            "active",
            vec!["deepseek-chat", "gpt-5.4-mini"],
        ),
        (
            "agg-picker-claude",
            "claude",
            "active",
            vec!["claude-sonnet-5", "DeepSeek-Chat"],
        ),
        (
            "agg-picker-disabled",
            "codex",
            "disabled",
            vec!["hidden-model"],
        ),
    ] {
        storage
            .insert_aggregate_api(&AggregateApi {
                id: id.to_string(),
                provider_type: provider_type.to_string(),
                supported_models: models.into_iter().map(str::to_string).collect(),
                model_mapping: Default::default(),
                supplier_name: Some(id.to_string()),
                sort: 0,
                url: "https://example.com/v1".to_string(),
                auth_type: "apikey".to_string(),
                auth_params_json: None,
                request_compression: None,
                action: None,
                status: status.to_string(),
                created_at: now,
                updated_at: now,
                last_test_at: None,
                last_test_status: None,
                last_test_error: None,
                sub2api_account_id: None,
                active_time_start: None,
                active_time_end: None,
                allowed_api_key_ids: Vec::new(),
            })
            .expect("insert aggregate api");
    }

    for refresh_remote in [false, true] {
        let server = codexmanager_service::start_one_shot_server().expect("start server");
        let request = JsonRpcRequest {
            id: 79.into(),
            method: "apikey/models".to_string(),
            params: Some(serde_json::json!({ "refreshRemote": refresh_remote })),
            trace: None,
        };
        let response = post_rpc(
            &server.addr,
            &serde_json::to_string(&request).expect("serialize apikey models request"),
        );
        let slugs = response["result"]["items"]
            .as_array()
            .expect("model option items")
            .iter()
            .filter_map(|value| value["slug"].as_str())
            .collect::<Vec<_>>();
        assert!(
            slugs.contains(&"deepseek-chat"),
            "refreshRemote={refresh_remote} slugs: {slugs:?}"
        );
        assert!(slugs.contains(&"gpt-5.4-mini"), "slugs: {slugs:?}");
        assert!(slugs.contains(&"claude-sonnet-5"), "slugs: {slugs:?}");
        assert!(!slugs.contains(&"hidden-model"), "slugs: {slugs:?}");
    }
}

/// 函数 `rpc_apikey_usage_stats_reports_deepseek_tokens`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_apikey_usage_stats_reports_deepseek_tokens() {
    let ctx = RpcTestContext::new("rpc-apikey-usage-stats");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");
    let created_at = now_ts();

    let request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-ds-usage".to_string()),
            key_id: Some("gk-ds-usage".to_string()),
            request_path: "/v1/chat/completions".to_string(),
            method: "POST".to_string(),
            created_at,
            ..Default::default()
        })
        .expect("insert request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id,
            key_id: Some("gk-ds-usage".to_string()),
            account_id: None,
            model: Some("deepseek-chat".to_string()),
            input_tokens: Some(80),
            cached_input_tokens: Some(0),
            output_tokens: Some(20),
            total_tokens: Some(100),
            reasoning_output_tokens: Some(0),
            created_at,
        })
        .expect("insert token stat");

    let flash_request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-ds-flash-usage".to_string()),
            key_id: Some("gk-ds-flash-usage".to_string()),
            request_path: "/v1/chat/completions".to_string(),
            method: "POST".to_string(),
            created_at,
            ..Default::default()
        })
        .expect("insert request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id: flash_request_log_id,
            key_id: Some("gk-ds-flash-usage".to_string()),
            account_id: None,
            model: Some("deepseek-flash".to_string()),
            input_tokens: Some(1_000_000),
            cached_input_tokens: Some(0),
            output_tokens: Some(0),
            total_tokens: Some(1_000_000),
            reasoning_output_tokens: Some(0),
            created_at,
        })
        .expect("insert token stat");

    let server = codexmanager_service::start_one_shot_server().expect("start server");
    let request = JsonRpcRequest {
        id: 76.into(),
        method: "apikey/usageStats".to_string(),
        params: None,
        trace: None,
    };
    let response = post_rpc(
        &server.addr,
        &serde_json::to_string(&request).expect("serialize usage stats request"),
    );
    let items = response["result"]["items"]
        .as_array()
        .expect("usage stat items");
    let item = items
        .iter()
        .find(|value| value["keyId"] == "gk-ds-usage")
        .expect("deepseek key usage stat");
    assert_eq!(item["todayTokens"].as_i64(), Some(100));
    assert_eq!(item["totalTokens"].as_i64(), Some(100));
    assert_eq!(item["todayDeepseekTokens"].as_i64(), Some(100));
    assert_eq!(item["totalDeepseekTokens"].as_i64(), Some(100));
    // deepseek-chat 未收录价格，费用按 0 计
    assert_eq!(item["todayDeepseekCostCny"].as_f64(), Some(0.0));

    let flash_item = items
        .iter()
        .find(|value| value["keyId"] == "gk-ds-flash-usage")
        .expect("deepseek flash key usage stat");
    assert_eq!(flash_item["todayDeepseekTokens"].as_i64(), Some(1_000_000));
    // 1M 缓存未命中输入：空闲价 ¥1，高峰价 ¥2
    let flash_cost = flash_item["todayDeepseekCostCny"]
        .as_f64()
        .expect("deepseek flash cost");
    assert!(
        (1.0..=2.0).contains(&flash_cost),
        "unexpected deepseek flash cost: {flash_cost}"
    );
}

/// 函数 `rpc_rejects_missing_token`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_rejects_missing_token() {
    let _ctx = RpcTestContext::new("rpc-missing-token");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 8.into(),
        method: "initialize".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let (status, _) = post_rpc_raw(&server.addr, &json, &[("Content-Type", "application/json")]);
    assert_eq!(status, 401);
}

/// 函数 `rpc_rejects_cross_site_origin`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_rejects_cross_site_origin() {
    let _ctx = RpcTestContext::new("rpc-cross-site-origin");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 9.into(),
        method: "initialize".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let token = codexmanager_service::rpc_auth_token().to_string();
    let (status, _) = post_rpc_raw(
        &server.addr,
        &json,
        &[
            ("Content-Type", "application/json"),
            ("X-CodexManager-Rpc-Token", token.as_str()),
            ("Origin", "https://evil.example"),
            ("Sec-Fetch-Site", "cross-site"),
        ],
    );
    assert_eq!(status, 403);
}

/// 函数 `rpc_accepts_loopback_origin`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_accepts_loopback_origin() {
    let _ctx = RpcTestContext::new("rpc-loopback-origin");
    let server = codexmanager_service::start_one_shot_server().expect("start server");

    let req = JsonRpcRequest {
        id: 10.into(),
        method: "initialize".to_string(),
        params: None,
        trace: None,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let token = codexmanager_service::rpc_auth_token().to_string();
    let (status, body) = post_rpc_raw(
        &server.addr,
        &json,
        &[
            ("Content-Type", "application/json"),
            ("X-CodexManager-Rpc-Token", token.as_str()),
            ("Origin", "http://localhost:5173"),
            ("Sec-Fetch-Site", "same-site"),
        ],
    );
    assert_eq!(status, 200, "unexpected status {status}: {body}");
}

/// 函数 `rpc_requestlog_list_filters_by_key_name_and_prune_drops_old_logs`
///
/// 作者: gaohongshun
///
/// 时间: 2026-09-15
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn rpc_requestlog_list_filters_by_key_name_and_prune_drops_old_logs() {
    let ctx = RpcTestContext::new("rpc-requestlog-key-name-prune");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");

    for (id, name) in [("gk-name-prod", "生产密钥"), ("gk-name-test", "测试密钥")] {
        storage
            .insert_api_key(&ApiKey {
                id: id.to_string(),
                name: Some(name.to_string()),
                group_name: None,
                model_slug: None,
                reasoning_effort: None,
                service_tier: None,
                rotation_strategy: "account_rotation".to_string(),
                aggregate_api_id: None,
                aggregate_api_url: None,
                client_type: "codex".to_string(),
                protocol_type: "openai_compat".to_string(),
                auth_scheme: "authorization_bearer".to_string(),
                upstream_base_url: None,
                static_headers_json: None,
                key_hash: format!("hash-{id}"),
                allowed_models: Vec::new(),
                status: "active".to_string(),
                created_at: now_ts(),
                last_used_at: None,
            })
            .expect("insert api key");
    }

    let now = now_ts();
    for (trace_id, key_id, created_at) in [
        ("trc-prune-old", "gk-name-prod", now - 8 * 24 * 60 * 60),
        ("trc-prune-new-prod", "gk-name-prod", now - 60),
        ("trc-prune-new-test", "gk-name-test", now - 30),
    ] {
        storage
            .insert_request_log(&RequestLog {
                trace_id: Some(trace_id.to_string()),
                key_id: Some(key_id.to_string()),
                request_path: "/v1/responses".to_string(),
                method: "POST".to_string(),
                status_code: Some(200),
                created_at,
                ..Default::default()
            })
            .expect("insert request log");
    }

    let list_server = codexmanager_service::start_one_shot_server().expect("start list server");
    let list_req = JsonRpcRequest {
        id: 811.into(),
        method: "requestlog/list".to_string(),
        params: Some(serde_json::json!({ "keyName": "生产密钥" })),
        trace: None,
    };
    let list_resp = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_req).expect("serialize key name list"),
    );
    let list_result = list_resp.get("result").expect("requestlog list result");
    assert_eq!(
        list_result.get("total").and_then(|value| value.as_i64()),
        Some(2)
    );

    let partial_server = codexmanager_service::start_one_shot_server().expect("start partial server");
    let partial_req = JsonRpcRequest {
        id: 812.into(),
        method: "requestlog/list".to_string(),
        params: Some(serde_json::json!({ "keyName": "生产" })),
        trace: None,
    };
    let partial_resp = post_rpc(
        &partial_server.addr,
        &serde_json::to_string(&partial_req).expect("serialize partial key name list"),
    );
    assert_eq!(
        partial_resp["result"]
            .get("total")
            .and_then(|value| value.as_i64()),
        Some(0)
    );

    let prune_server = codexmanager_service::start_one_shot_server().expect("start prune server");
    let prune_req = JsonRpcRequest {
        id: 813.into(),
        method: "requestlog/prune".to_string(),
        params: None,
        trace: None,
    };
    let prune_resp = post_rpc(
        &prune_server.addr,
        &serde_json::to_string(&prune_req).expect("serialize prune request"),
    );
    assert_eq!(
        prune_resp.get("result").and_then(|value| value.as_i64()),
        Some(1)
    );
    let remaining = storage
        .list_request_logs(None, 20)
        .expect("list remaining request logs");
    assert_eq!(remaining.len(), 2);
    assert!(remaining
        .iter()
        .all(|log| log.trace_id.as_deref() != Some("trc-prune-old")));
}

#[test]
fn rpc_aggregate_api_allowed_platform_keys_create_and_update() {
    let ctx = RpcTestContext::new("rpc-aggregate-api-allowed-platform-keys");
    let storage = Storage::open(ctx.db_path()).expect("open db");
    storage.init().expect("init schema");

    let create_server = codexmanager_service::start_one_shot_server().expect("start server");
    let create_req = JsonRpcRequest {
        id: 91.into(),
        method: "aggregateApi/create".to_string(),
        params: Some(serde_json::json!({
            "providerType": "codex",
            "supplierName": "supplier",
            "url": "https://aggregate.example.com/v1",
            "keys": ["secret-1"],
            "supportedModels": ["gpt-5"],
            "allowedApiKeyIds": ["gk-b", " gk-a ", "gk-a"]
        })),
        trace: None,
    };
    let create_resp = post_rpc(
        &create_server.addr,
        &serde_json::to_string(&create_req).expect("serialize aggregate api create"),
    );
    let api_id = create_resp
        .get("result")
        .and_then(|value| value.get("id"))
        .and_then(|value| value.as_str())
        .expect("created aggregate api id")
        .to_string();

    let list_server = codexmanager_service::start_one_shot_server().expect("start server");
    let list_req = JsonRpcRequest {
        id: 92.into(),
        method: "aggregateApi/list".to_string(),
        params: None,
        trace: None,
    };
    let list_resp = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_req).expect("serialize aggregate api list"),
    );
    let created = list_resp["result"]["items"]
        .as_array()
        .expect("aggregate api items")
        .iter()
        .find(|value| value["id"] == api_id.as_str())
        .expect("created aggregate api");
    assert_eq!(
        created["allowedApiKeyIds"],
        serde_json::json!(["gk-b", "gk-a"])
    );

    let update_server = codexmanager_service::start_one_shot_server().expect("start server");
    let update_req = JsonRpcRequest {
        id: 93.into(),
        method: "aggregateApi/update".to_string(),
        params: Some(serde_json::json!({
            "id": api_id,
            "supplierName": "supplier",
            "allowedApiKeyIds": []
        })),
        trace: None,
    };
    let update_resp = post_rpc(
        &update_server.addr,
        &serde_json::to_string(&update_req).expect("serialize aggregate api update"),
    );
    assert_eq!(update_resp["result"]["ok"].as_bool(), Some(true));

    let list_server = codexmanager_service::start_one_shot_server().expect("start server");
    let list_resp = post_rpc(
        &list_server.addr,
        &serde_json::to_string(&list_req).expect("serialize aggregate api list"),
    );
    let updated = list_resp["result"]["items"]
        .as_array()
        .expect("aggregate api items")
        .iter()
        .find(|value| value["id"] == api_id.as_str())
        .expect("updated aggregate api");
    assert_eq!(updated["allowedApiKeyIds"], serde_json::json!([]));
}
