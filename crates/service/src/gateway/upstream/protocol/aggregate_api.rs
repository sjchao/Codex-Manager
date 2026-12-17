use bytes::Bytes;
use codexmanager_core::storage::{AggregateApi, Storage};
use flate2::write::GzEncoder;
use flate2::Compression;
use reqwest::header::{HeaderName, HeaderValue};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;
use tiny_http::Request;

use crate::aggregate_api::{
    AGGREGATE_API_AUTH_APIKEY, AGGREGATE_API_AUTH_USERPASS, AGGREGATE_API_PROVIDER_CLAUDE,
    AGGREGATE_API_PROVIDER_CODEX, AGGREGATE_API_STATUS_ACTIVE,
};
use crate::gateway::request_log::{AggregateApiAttemptFailure, RequestLogUsage};
use crate::gateway::model_type::ModelType;

const AGGREGATE_API_RETRY_ATTEMPTS_PER_CHANNEL: usize = 3;
const AGGREGATE_API_REQUEST_COMPRESSION_MIN_BYTES: usize = 64 * 1024;

/// 每个聚合 API 的密钥轮询游标；进程内共享，跨请求递增。
static AGGREGATE_API_SECRET_ROTATION: LazyLock<Mutex<HashMap<String, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn next_aggregate_api_secret(api_id: &str, secrets: &[String]) -> Option<String> {
    if secrets.is_empty() {
        return None;
    }
    let mut rotation = AGGREGATE_API_SECRET_ROTATION
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let cursor = rotation.entry(api_id.to_string()).or_insert(0);
    let secret = secrets.get(*cursor % secrets.len()).cloned();
    *cursor = cursor.wrapping_add(1);
    secret
}

fn candidate_request_compression(candidate: &AggregateApi) -> Option<&'static str> {
    let normalized = candidate
        .request_compression
        .as_deref()
        .map(str::trim)
        .map(|value| value.to_ascii_lowercase())?;
    match normalized.as_str() {
        "gzip" => Some("gzip"),
        "zstd" => Some("zstd"),
        _ => None,
    }
}

fn compress_aggregate_request_body(body: &[u8], encoding: &str) -> Option<Bytes> {
    match encoding {
        "gzip" => {
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(body).ok()?;
            let compressed = encoder.finish().ok()?;
            Some(Bytes::from(compressed))
        }
        "zstd" => zstd::stream::encode_all(std::io::Cursor::new(body), 3)
            .ok()
            .map(Bytes::from),
        _ => None,
    }
}

fn should_retry_same_aggregate_candidate(status_code: u16) -> bool {
    !matches!(status_code, 403 | 409)
}

fn should_failover_after_aggregate_bridge(
    error: Option<&str>,
    has_more_candidates: bool,
    request_preserved: bool,
) -> bool {
    request_preserved
        && error.is_some_and(|error| {
            crate::account_status::should_failover_for_gateway_error(error, has_more_candidates)
        })
}

fn push_aggregate_api_attempt_failure(
    failures: &mut Vec<AggregateApiAttemptFailure>,
    candidate: &AggregateApi,
    supplier_name: Option<&str>,
    status_code: u16,
    error: Option<&str>,
) {
    let Some(error) = error.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };
    failures.push(AggregateApiAttemptFailure {
        aggregate_api_id: Some(candidate.id.clone()),
        supplier_name: supplier_name
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        status_code: Some(i64::from(status_code)),
        error: error.to_string(),
    });
}

fn is_aggregate_api_active(status: &str) -> bool {
    status
        .trim()
        .eq_ignore_ascii_case(AGGREGATE_API_STATUS_ACTIVE)
}

/// 可用时间段按本机时区判断；未配置时视为全天可用，跨天时间段（如 23:00-07:30）按两段区间匹配。
fn aggregate_api_within_active_time_window(api: &AggregateApi, minutes_of_day: u32) -> bool {
    let Some((start, end)) = crate::aggregate_api::active_time_window_minutes(
        api.active_time_start.as_deref(),
        api.active_time_end.as_deref(),
    ) else {
        return true;
    };
    if start < end {
        minutes_of_day >= start && minutes_of_day < end
    } else {
        minutes_of_day >= start || minutes_of_day < end
    }
}

fn local_minutes_of_day() -> u32 {
    use chrono::Timelike;
    let now = chrono::Local::now();
    now.hour() * 60 + now.minute()
}

fn aggregate_api_open_to_platform_key(api: &AggregateApi, key_id: &str) -> bool {
    api.allowed_api_key_ids.is_empty()
        || api
            .allowed_api_key_ids
            .iter()
            .any(|allowed| allowed == key_id)
}

/// 过滤出可参与轮转的候选；`time_window_blocked` 表示存在仅因可用时间段被排除的供应商，
/// `key_restricted_blocked` 表示存在仅因限定平台密钥被排除的供应商。
fn filter_aggregate_api_candidates(
    apis: Vec<AggregateApi>,
    provider_type: &str,
    requested_model: Option<&str>,
    excluded_ids: &[String],
    key_id: &str,
    minutes_of_day: u32,
) -> (Vec<AggregateApi>, bool, bool) {
    let mut time_window_blocked = false;
    let mut key_restricted_blocked = false;
    let candidates = apis
        .into_iter()
        .filter(|api| {
            let matches_rotation = is_aggregate_api_active(api.status.as_str())
                && normalize_provider_type_value(api.provider_type.as_str()) == provider_type
                && aggregate_api_supports_model(api, requested_model)
                && !excluded_ids.iter().any(|id| id == &api.id);
            if !matches_rotation {
                return false;
            }
            if !aggregate_api_open_to_platform_key(api, key_id) {
                key_restricted_blocked = true;
                return false;
            }
            if !aggregate_api_within_active_time_window(api, minutes_of_day) {
                time_window_blocked = true;
                return false;
            }
            true
        })
        .collect::<Vec<_>>();
    (candidates, time_window_blocked, key_restricted_blocked)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiKeyAuthParams {
    location: String,
    name: String,
    #[serde(default)]
    header_value_format: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserPassAuthParams {
    mode: String,
    #[serde(default)]
    username_name: Option<String>,
    #[serde(default)]
    password_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserPassSecret {
    username: String,
    password: String,
}

#[derive(Debug, Clone)]
enum AggregateApiAuthConfig {
    ApiKeyDefaultBearer,
    ApiKeyHeader { name: String, format: String },
    ApiKeyQuery { name: String },
    UserPassBasic,
    UserPassHeaderPair {
        username_name: String,
        password_name: String,
    },
    UserPassQueryPair {
        username_name: String,
        password_name: String,
    },
}

fn normalize_header_key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

fn normalize_action_path(action: &str) -> String {
    let action_trimmed = action.trim();
    if action_trimmed.is_empty() {
        return String::new();
    }
    if action_trimmed.starts_with('/') {
        action_trimmed.to_string()
    } else {
        format!("/{action_trimmed}")
    }
}

fn effective_action_path(candidate: &AggregateApi, path: &str) -> String {
    match candidate.action.as_deref().map(str::trim) {
        Some("") => path.to_string(),
        Some(value) => normalize_action_path(value),
        None => path.to_string(),
    }
}

fn build_upstream_url(base_url: &str, effective_path: &str) -> Result<reqwest::Url, ()> {
    let mut url = reqwest::Url::parse(base_url).map_err(|_| ())?;
    let trimmed_path = effective_path.trim();
    if trimmed_path.is_empty() {
        return Ok(url);
    }
    let (path_part, query_part) = trimmed_path
        .split_once('?')
        .map_or((trimmed_path, None), |(path, query)| (path, Some(query)));
    let suffix = path_part.trim_start_matches('/');
    let base_path = url.path().trim_end_matches('/').to_string();
    let combined_path = if base_path.is_empty() || base_path == "/" {
        format!("/{}", suffix)
    } else if suffix.is_empty() {
        base_path
    } else {
        format!("{}/{}", base_path, suffix)
    };
    url.set_path(combined_path.as_str());
    url.set_query(query_part.filter(|query| !query.trim().is_empty()));
    Ok(url)
}

fn replace_query_param(mut url: reqwest::Url, name: &str, value: &str) -> reqwest::Url {
    let name_trimmed = name.trim();
    if name_trimmed.is_empty() {
        return url;
    }
    let existing = url.query_pairs().into_owned().collect::<Vec<_>>();
    url.set_query(None);
    {
        let mut qp = url.query_pairs_mut();
        for (k, v) in existing {
            if k == name_trimmed {
                continue;
            }
            qp.append_pair(k.as_str(), v.as_str());
        }
        qp.append_pair(name_trimmed, value);
    }
    url
}

fn parse_auth_config(candidate: &AggregateApi) -> Result<(AggregateApiAuthConfig, HashSet<String>), String> {
    let auth_type = candidate.auth_type.trim().to_ascii_lowercase();
    let raw_params = candidate
        .auth_params_json
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let mut injected_headers = HashSet::new();

    if raw_params.is_none() {
        if auth_type == AGGREGATE_API_AUTH_USERPASS {
            return Ok((AggregateApiAuthConfig::UserPassBasic, injected_headers));
        }
        return Ok((AggregateApiAuthConfig::ApiKeyDefaultBearer, injected_headers));
    }

    let value: serde_json::Value = serde_json::from_str(raw_params.unwrap())
        .map_err(|_| "invalid aggregate api authParams".to_string())?;

    if auth_type == AGGREGATE_API_AUTH_APIKEY {
        let parsed: ApiKeyAuthParams = serde_json::from_value(value)
            .map_err(|_| "invalid aggregate api authParams".to_string())?;
        let location = parsed.location.trim().to_ascii_lowercase();
        if location == "query" {
            return Ok((
                AggregateApiAuthConfig::ApiKeyQuery {
                    name: parsed.name.trim().to_string(),
                },
                injected_headers,
            ));
        }
        let header_name = parsed.name.trim().to_string();
        injected_headers.insert(normalize_header_key(header_name.as_str()));
        let format = parsed
            .header_value_format
            .as_deref()
            .unwrap_or("bearer")
            .trim()
            .to_ascii_lowercase();
        return Ok((
            AggregateApiAuthConfig::ApiKeyHeader {
                name: header_name,
                format,
            },
            injected_headers,
        ));
    }

    if auth_type == AGGREGATE_API_AUTH_USERPASS {
        let parsed: UserPassAuthParams = serde_json::from_value(value)
            .map_err(|_| "invalid aggregate api authParams".to_string())?;
        let mode = parsed.mode.trim().to_ascii_lowercase();
        match mode.as_str() {
            "basic" => return Ok((AggregateApiAuthConfig::UserPassBasic, injected_headers)),
            "headerpair" => {
                let username_name = parsed
                    .username_name
                    .as_deref()
                    .unwrap_or("username")
                    .trim()
                    .to_string();
                let password_name = parsed
                    .password_name
                    .as_deref()
                    .unwrap_or("password")
                    .trim()
                    .to_string();
                injected_headers.insert(normalize_header_key(username_name.as_str()));
                injected_headers.insert(normalize_header_key(password_name.as_str()));
                return Ok((
                    AggregateApiAuthConfig::UserPassHeaderPair {
                        username_name,
                        password_name,
                    },
                    injected_headers,
                ));
            }
            "querypair" => {
                let username_name = parsed
                    .username_name
                    .as_deref()
                    .unwrap_or("username")
                    .trim()
                    .to_string();
                let password_name = parsed
                    .password_name
                    .as_deref()
                    .unwrap_or("password")
                    .trim()
                    .to_string();
                return Ok((
                    AggregateApiAuthConfig::UserPassQueryPair {
                        username_name,
                        password_name,
                    },
                    injected_headers,
                ));
            }
            _ => return Err("invalid aggregate api authParams".to_string()),
        }
    }

    Ok((AggregateApiAuthConfig::ApiKeyDefaultBearer, injected_headers))
}

fn resolve_passthrough_sse_protocol(
    candidate: &AggregateApi,
    path: &str,
    response_adapter: super::super::super::ResponseAdapter,
) -> Option<super::super::super::PassthroughSseProtocol> {
    if response_adapter != super::super::super::ResponseAdapter::Passthrough {
        return None;
    }
    let provider_type = normalize_provider_type_value(candidate.provider_type.as_str());
    if provider_type != AGGREGATE_API_PROVIDER_CLAUDE {
        return None;
    }
    if path == "/v1/messages" || path.starts_with("/v1/messages?") {
        return Some(super::super::super::PassthroughSseProtocol::AnthropicNative);
    }
    None
}

/// 函数 `should_skip_forward_header`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - name: 参数 name
///
/// # 返回
/// 返回函数执行结果
fn should_skip_forward_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization"
            | "x-api-key"
            | "api-key"
            | "content-length"
            | "connection"
            | "proxy-authorization"
            | "proxy-authenticate"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "host"
            // 中文注释：SSE 转发泵按 UTF-8 文本逐行解析上游字节；若透传客户端的
            // accept-encoding，上游（如 DeepSeek 官方 API）会对 SSE 做 gzip/br/zstd
            // 压缩，压缩字节流会直接导致 "stream did not contain valid UTF-8"。
            // 这里统一改为 identity，避免响应被压缩。
            | "accept-encoding"
    )
}

fn should_skip_forward_header_with_overrides(name: &str, injected: &HashSet<String>) -> bool {
    if should_skip_forward_header(name) {
        return true;
    }
    injected.contains(normalize_header_key(name).as_str())
}

/// 函数 `respond_error`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - request: 参数 request
/// - status: 参数 status
/// - message: 参数 message
/// - trace_id: 参数 trace_id
///
/// # 返回
/// 无
fn respond_error(request: Request, status: u16, message: &str, trace_id: Option<&str>) {
    let response = super::super::super::error_response::terminal_text_response(
        status,
        message.to_string(),
        trace_id,
    );
    let _ = request.respond(response);
}

/// 函数 `normalize_candidate_order`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - candidates: 参数 candidates
///
/// # 返回
/// 返回函数执行结果
fn normalize_candidate_order(mut candidates: Vec<AggregateApi>) -> Vec<AggregateApi> {
    candidates.sort_by(|left, right| {
        left.sort
            .cmp(&right.sort)
            .then(right.created_at.cmp(&left.created_at))
            .then(left.id.cmp(&right.id))
    });
    candidates
}

/// 函数 `apply_gateway_route_strategy_to_aggregate_candidates`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - crate: 参数 crate
///
/// # 返回
/// 无
pub(crate) fn apply_gateway_route_strategy_to_aggregate_candidates(
    candidates: &mut [AggregateApi],
    key_id: &str,
    model: Option<&str>,
    preferred_aggregate_api_id: Option<&str>,
) {
    if candidates.len() <= 1 {
        return;
    }
    if crate::gateway::current_route_strategy() != "balanced" {
        return;
    }

    let preferred_id = preferred_aggregate_api_id
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let preserves_head = preferred_id
        .and_then(|preferred_id| candidates.first().map(|first| (preferred_id, first)))
        .is_some_and(|(preferred_id, first)| first.id == preferred_id);

    if preserves_head {
        if candidates.len() > 1 {
            super::super::super::route_hint::apply_balanced_round_robin(
                &mut candidates[1..],
                key_id,
                model,
            );
        }
    } else {
        super::super::super::route_hint::apply_balanced_round_robin(candidates, key_id, model);
    }
}

/// 函数 `normalize_provider_type_value`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - value: 参数 value
///
/// # 返回
/// 返回函数执行结果
fn normalize_provider_type_value(value: &str) -> String {
    let normalized = value.trim().to_ascii_lowercase().replace('-', "_");
    match normalized.as_str() {
        "claude" | "anthropic" | "anthropic_native" | "claude_code" => {
            AGGREGATE_API_PROVIDER_CLAUDE.to_string()
        }
        _ => AGGREGATE_API_PROVIDER_CODEX.to_string(),
    }
}

/// 函数 `first_upstream_header`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - headers: 参数 headers
/// - names: 参数 names
///
/// # 返回
/// 返回函数执行结果
fn first_upstream_header(headers: &reqwest::header::HeaderMap, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        headers
            .get(*name)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

/// 函数 `aggregate_api_failure_message`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - status_code: 参数 status_code
/// - body: 参数 body
/// - request_id: 参数 request_id
/// - cf_ray: 参数 cf_ray
/// - auth_error: 参数 auth_error
/// - identity_error_code: 参数 identity_error_code
///
/// # 返回
/// 返回函数执行结果
fn aggregate_api_failure_message(
    status_code: u16,
    body: &[u8],
    request_id: Option<&str>,
    cf_ray: Option<&str>,
    auth_error: Option<&str>,
    identity_error_code: Option<&str>,
) -> String {
    let mut parts =
        vec![
            crate::gateway::summarize_upstream_error_hint_from_body(status_code, body)
                .unwrap_or_else(|| format!("aggregate api upstream status={status_code}")),
        ];
    if let Some(request_id) = request_id.map(str::trim).filter(|value| !value.is_empty()) {
        parts.push(format!("request_id={request_id}"));
    }
    if let Some(cf_ray) = cf_ray.map(str::trim).filter(|value| !value.is_empty()) {
        parts.push(format!("cf_ray={cf_ray}"));
    }
    if let Some(auth_error) = auth_error.map(str::trim).filter(|value| !value.is_empty()) {
        parts.push(format!("auth_error={auth_error}"));
    }
    if let Some(identity_error_code) = identity_error_code
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        parts.push(format!("identity_error_code={identity_error_code}"));
    }
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        format!("{} [{}]", parts.remove(0), parts.join(", "))
    }
}

/// 函数 `build_aggregate_api_request`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - client: 参数 client
/// - request: 参数 request
/// - method: 参数 method
/// - url: 参数 url
/// - body: 参数 body
/// - secret: 参数 secret
/// - request_deadline: 参数 request_deadline
/// - is_stream: 参数 is_stream
///
/// # 返回
/// 返回函数执行结果
fn build_aggregate_api_request(
    client: &reqwest::blocking::Client,
    request: &Request,
    method: &reqwest::Method,
    url: reqwest::Url,
    body: &Bytes,
    content_encoding: Option<&str>,
    secret: &str,
    auth_config: &AggregateApiAuthConfig,
    injected_headers: &HashSet<String>,
    trace_id: &str,
    request_deadline: Option<Instant>,
    is_stream: bool,
) -> Result<reqwest::blocking::RequestBuilder, String> {
    let mut builder = client.request(method.clone(), url);
    if let Some(timeout) =
        super::super::support::deadline::send_timeout(request_deadline, is_stream)
    {
        builder = builder.timeout(timeout);
    }
    let request_headers = request.headers().to_vec();
    for header in &request_headers {
        let normalized_name = normalize_header_key(header.field.as_str().into());
        if matches!(normalized_name.as_str(), "x-request-id" | "x-client-request-id") {
            continue;
        }
        if should_skip_forward_header_with_overrides(
            header.field.as_str().into(),
            injected_headers,
        ) {
            continue;
        }
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(header.field.as_str().as_bytes()),
            HeaderValue::from_str(header.value.as_str()),
        ) {
            builder = builder.header(name, value);
        }
    }
    builder = builder
        .header("x-request-id", trace_id)
        .header("x-client-request-id", trace_id)
        .header("accept-encoding", "identity");
    if let Some(content_encoding) = content_encoding {
        builder = builder.header(reqwest::header::CONTENT_ENCODING, content_encoding);
    }

    let secret_trimmed = secret.trim();
    match auth_config {
        AggregateApiAuthConfig::ApiKeyDefaultBearer => {
            builder = builder.header(
                HeaderName::from_static("authorization"),
                HeaderValue::from_str(format!("Bearer {}", secret_trimmed).as_str())
                    .map_err(|_| "invalid aggregate api secret".to_string())?,
            );
        }
        AggregateApiAuthConfig::ApiKeyHeader { name, format } => {
            let header_name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| "invalid aggregate api auth header".to_string())?;
            let value = if format == "raw" {
                secret_trimmed.to_string()
            } else {
                format!("Bearer {}", secret_trimmed)
            };
            builder = builder.header(
                header_name,
                HeaderValue::from_str(value.as_str())
                    .map_err(|_| "invalid aggregate api secret".to_string())?,
            );
        }
        AggregateApiAuthConfig::ApiKeyQuery { .. } => {}
        AggregateApiAuthConfig::UserPassBasic
        | AggregateApiAuthConfig::UserPassHeaderPair { .. }
        | AggregateApiAuthConfig::UserPassQueryPair { .. } => {
            let parsed: UserPassSecret = serde_json::from_str(secret_trimmed)
                .map_err(|_| "invalid aggregate api secret".to_string())?;
            match auth_config {
                AggregateApiAuthConfig::UserPassBasic => {
                    builder = builder.basic_auth(parsed.username, Some(parsed.password));
                }
                AggregateApiAuthConfig::UserPassHeaderPair {
                    username_name,
                    password_name,
                } => {
                    let user_header = HeaderName::from_bytes(username_name.as_bytes())
                        .map_err(|_| "invalid aggregate api auth header".to_string())?;
                    let pass_header = HeaderName::from_bytes(password_name.as_bytes())
                        .map_err(|_| "invalid aggregate api auth header".to_string())?;
                    builder = builder.header(
                        user_header,
                        HeaderValue::from_str(parsed.username.as_str())
                            .map_err(|_| "invalid aggregate api secret".to_string())?,
                    );
                    builder = builder.header(
                        pass_header,
                        HeaderValue::from_str(parsed.password.as_str())
                            .map_err(|_| "invalid aggregate api secret".to_string())?,
                    );
                }
                AggregateApiAuthConfig::UserPassQueryPair { .. } => {}
                _ => {}
            }
        }
    }
    if !body.is_empty() {
        builder = builder.body(body.clone());
    }
    Ok(builder)
}

/// 函数 `resolve_aggregate_api_rotation_candidates`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - crate: 参数 crate
///
/// # 返回
/// 返回函数执行结果
pub(crate) fn resolve_aggregate_api_rotation_candidates(
    storage: &Storage,
    protocol_type: &str,
    requested_model: Option<&str>,
    aggregate_api_id: Option<&str>,
    key_id: &str,
) -> Result<Vec<AggregateApi>, String> {
    let provider_type = if protocol_type == "anthropic_native" {
        AGGREGATE_API_PROVIDER_CLAUDE
    } else {
        AGGREGATE_API_PROVIDER_CODEX
    };
    // 中文注释：平台密钥可排除部分聚合 API，命中排除名单的供应商不参与本次轮转。
    let excluded_ids = storage
        .read_api_key_excluded_aggregate_api_ids(key_id)
        .map_err(|err| err.to_string())?;

    let now_minutes = local_minutes_of_day();
    // 中文注释：可用时间段外的供应商（如夜间分组）同样不参与本次轮转。
    let (mut candidates, time_window_blocked, key_restricted_blocked) =
        filter_aggregate_api_candidates(
            storage
                .list_aggregate_apis()
                .map_err(|err| err.to_string())?,
            provider_type,
            requested_model,
            excluded_ids.as_slice(),
            key_id,
            now_minutes,
        );
    candidates = normalize_candidate_order(candidates);

    if let Some(api_id) = aggregate_api_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if let Some(preferred) = storage
            .find_aggregate_api_by_id(api_id)
            .map_err(|err| err.to_string())?
        {
            let preferred_provider = normalize_provider_type_value(preferred.provider_type.as_str());
            if is_aggregate_api_active(preferred.status.as_str())
                && preferred_provider == provider_type
                && aggregate_api_supports_model(&preferred, requested_model)
                && !excluded_ids.iter().any(|id| id == &preferred.id)
                && aggregate_api_open_to_platform_key(&preferred, key_id)
                && aggregate_api_within_active_time_window(&preferred, now_minutes)
            {
                candidates.retain(|api| api.id != preferred.id);
                candidates.insert(0, preferred);
            }
        }
    }

    if candidates.is_empty() {
        let mut message = format!(
            "aggregate api not found for provider {provider_type} and model {}",
            requested_model.unwrap_or("unknown")
        );
        if !excluded_ids.is_empty() {
            message.push_str("; excluded by platform key");
        }
        if key_restricted_blocked {
            message.push_str("; restricted to specific platform keys");
        }
        if time_window_blocked {
            message.push_str("; outside active time window");
        }
        Err(message)
    } else {
        Ok(candidates)
    }
}

fn aggregate_api_supports_model(api: &AggregateApi, requested_model: Option<&str>) -> bool {
    let Some(requested_model) = requested_model.map(str::trim).filter(|model| !model.is_empty()) else {
        return false;
    };
    // 模型匹配全链路严格区分大小写，避免大小写不同的请求被放行给供应商后报错。
    api.supported_models.iter().any(|model| model == requested_model)
        || api.model_mapping.iter().any(|entry| {
            entry.exposed == requested_model
                || (entry.show_original && entry.upstream == requested_model)
        })
}

fn aggregate_api_mapped_upstream_model<'a>(
    api: &'a AggregateApi,
    requested_model: &str,
) -> Option<&'a str> {
    api.model_mapping
        .iter()
        .find(|entry| entry.exposed == requested_model)
        .map(|entry| entry.upstream.as_str())
}

/// 按供应商映射改写请求体 model：客户端用对外模型名，上游收到映射后的模型ID。
fn apply_aggregate_api_model_mapping(
    body: &Bytes,
    api: &AggregateApi,
) -> Option<(String, Bytes)> {
    if api.model_mapping.is_empty() {
        return None;
    }
    let mut payload = serde_json::from_slice::<serde_json::Value>(body.as_ref()).ok()?;
    let obj = payload.as_object_mut()?;
    let requested_model = obj.get("model")?.as_str()?.trim().to_string();
    if requested_model.is_empty() {
        return None;
    }
    let upstream_model = aggregate_api_mapped_upstream_model(api, requested_model.as_str())?;
    if upstream_model == requested_model.as_str() {
        return None;
    }
    let upstream_model = upstream_model.to_string();
    obj.insert(
        "model".to_string(),
        serde_json::Value::String(upstream_model.clone()),
    );
    let rewritten = serde_json::to_vec(&payload).ok()?;
    Some((upstream_model, Bytes::from(rewritten)))
}

/// 函数 `proxy_aggregate_request`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - in super: 参数 in super
///
/// # 返回
/// 返回函数执行结果
#[allow(clippy::too_many_arguments)]
pub(in super::super) fn proxy_aggregate_request(
    request: Request,
    storage: &Storage,
    trace_id: &str,
    key_id: &str,
    original_path: &str,
    path: &str,
    request_method: &str,
    method: &reqwest::Method,
    body: &Bytes,
    request_body: Option<&str>,
    is_stream: bool,
    response_adapter: super::super::super::ResponseAdapter,
    model_for_log: Option<&str>,
    model_type: ModelType,
    image_count: Option<i64>,
    image_size: Option<&str>,
    reasoning_for_log: Option<&str>,
    effective_service_tier_for_log: Option<&str>,
    aggregate_api_candidates: Vec<AggregateApi>,
    request_deadline: Option<Instant>,
    started_at: Instant,
    queue_wait_ms: Option<u128>,
) -> Result<(), String> {
    if aggregate_api_candidates.is_empty() {
        let message = "aggregate api not found".to_string();
        super::super::super::record_gateway_request_outcome(path, 404, Some("aggregate_api"));
        super::super::super::trace_log::log_request_final(
            trace_id,
            404,
            Some(key_id),
            None,
            Some(message.as_str()),
            started_at.elapsed().as_millis(),
        );
        let request = request;
        respond_error(request, 404, message.as_str(), Some(trace_id));
        return Ok(());
    }

    let client = super::super::super::fresh_upstream_client();
    let client_has_content_encoding = request
        .headers()
        .iter()
        .any(|header| header.field.equiv("Content-Encoding"));
    let mut request = Some(request);
    let mut attempted_aggregate_api_ids = Vec::new();
    let mut aggregate_api_attempt_failures = Vec::new();
    let mut last_attempt_url: Option<String> = None;
    let mut last_attempt_supplier_name: Option<String> = None;
    let mut last_attempt_aggregate_api_id: Option<String> = None;
    let mut last_attempt_error: Option<String> = None;
    // 中文注释：Sub2API 面板不认我们发出的 x-client-request-id，会自造一个并回填到用量记录里，
    // 所以从响应头把它收下来存进请求日志，供后续按条回填真实成本时对齐。
    let mut last_attempt_upstream_client_request_id: Option<String> = None;
    let mut last_failure_status = 502u16;

    let total_candidates = aggregate_api_candidates.len();
    for (candidate_idx, candidate) in aggregate_api_candidates.into_iter().enumerate() {
        attempted_aggregate_api_ids.push(candidate.id.clone());
        last_attempt_aggregate_api_id = Some(candidate.id.clone());
        // 中文注释：换供应商后不能再带上一家的响应头 ID，否则该 ID 会被记到另一家供应商名下。
        last_attempt_upstream_client_request_id = None;
        let candidate_supplier_name = candidate.supplier_name.clone();
        let candidate_url = candidate.url.clone();
        let secrets = storage
            .list_aggregate_api_secrets(candidate.id.as_str())
            .map_err(|err| err.to_string())?;
        if secrets.is_empty() {
            last_attempt_url = Some(candidate_url.clone());
            last_attempt_supplier_name = candidate_supplier_name.clone();
            last_attempt_error = Some("aggregate api secret not found".to_string());
            last_failure_status = 403;
            push_aggregate_api_attempt_failure(
                &mut aggregate_api_attempt_failures,
                &candidate,
                candidate_supplier_name.as_deref(),
                403,
                last_attempt_error.as_deref(),
            );
            continue;
        }

        let effective_path = effective_action_path(&candidate, path);
        let (auth_config, injected_headers) = match parse_auth_config(&candidate) {
            Ok(value) => value,
            Err(err) => {
                last_attempt_url = Some(candidate_url.clone());
                last_attempt_supplier_name = candidate_supplier_name.clone();
                last_attempt_error = Some(err);
                last_failure_status = 502;
                push_aggregate_api_attempt_failure(
                    &mut aggregate_api_attempt_failures,
                    &candidate,
                    candidate_supplier_name.as_deref(),
                    502,
                    last_attempt_error.as_deref(),
                );
                continue;
            }
        };

        let mapped_model = apply_aggregate_api_model_mapping(body, &candidate);
        if let Some((upstream_model, _)) = mapped_model.as_ref() {
            log::info!(
                "event=aggregate_api_model_mapped candidate_id={} requested_model={} upstream_model={}",
                candidate.id,
                model_for_log.unwrap_or("unknown"),
                upstream_model
            );
        }
        let mapped_body = mapped_model.map(|(_, rewritten)| rewritten);
        let effective_body = mapped_body.as_ref().unwrap_or(body);

        let compressed_body = if client_has_content_encoding
            || effective_body.len() < AGGREGATE_API_REQUEST_COMPRESSION_MIN_BYTES
        {
            None
        } else {
            candidate_request_compression(&candidate).and_then(|encoding| {
                match compress_aggregate_request_body(effective_body.as_ref(), encoding) {
                    Some(compressed) => {
                        log::info!(
                            "event=aggregate_api_request_compressed candidate_id={} algorithm={} pre_bytes={} post_bytes={}",
                            candidate.id,
                            encoding,
                            effective_body.len(),
                            compressed.len()
                        );
                        Some((compressed, encoding))
                    }
                    None => {
                        log::warn!(
                            "event=aggregate_api_request_compression_failed candidate_id={} algorithm={}",
                            candidate.id,
                            encoding
                        );
                        None
                    }
                }
            })
        };
        let mut compression_disabled = false;

        let mut succeeded = false;
        let mut candidate_failure_status: Option<u16> = None;
        let mut candidate_failure_error: Option<String> = None;
        for attempt_idx in 0..=AGGREGATE_API_RETRY_ATTEMPTS_PER_CHANNEL {
            if super::super::support::deadline::is_expired(request_deadline) {
                let message = "aggregate api request timeout".to_string();
                push_aggregate_api_attempt_failure(
                    &mut aggregate_api_attempt_failures,
                    &candidate,
                    candidate_supplier_name.as_deref(),
                    504,
                    Some(message.as_str()),
                );
                let request = request
                    .take()
                    .expect("request should still be available for timeout response");
                super::super::super::record_gateway_request_outcome(
                    path,
                    504,
                    Some("aggregate_api"),
                );
                super::super::super::trace_log::log_request_final(
                    trace_id,
                    504,
                    Some(key_id),
                    Some(candidate_url.as_str()),
                    Some(message.as_str()),
                    started_at.elapsed().as_millis(),
                );
                super::super::super::write_request_log(
                    storage,
                    super::super::super::request_log::RequestLogTraceContext {
                        trace_id: Some(trace_id),
                        original_path: Some(original_path),
                        adapted_path: Some(path),
                        request_body,
                        queue_wait_ms,
                        response_adapter: Some(response_adapter),
                        model_type: Some(model_type),
                        image_count,
                        image_size,
                        effective_service_tier: effective_service_tier_for_log,
                        aggregate_api_supplier_name: candidate_supplier_name.as_deref(),
                        aggregate_api_url: Some(candidate_url.as_str()),
                        aggregate_api_id: Some(candidate.id.as_str()),
                        attempted_aggregate_api_ids: Some(attempted_aggregate_api_ids.as_slice()),
                        aggregate_api_attempt_failures: (!aggregate_api_attempt_failures
                            .is_empty())
                        .then_some(aggregate_api_attempt_failures.as_slice()),
                        ..Default::default()
                    },
                    Some(key_id),
                    None,
                    path,
                    request_method,
                    model_for_log,
                    reasoning_for_log,
                    Some(candidate_url.as_str()),
                    Some(504),
                    RequestLogUsage::default(),
                    Some(message.as_str()),
                    Some(started_at.elapsed().as_millis()),
                );
                respond_error(request, 504, message.as_str(), Some(trace_id));
                return Ok(());
            }

            // 每次尝试轮询使用下一个密钥，重试时自然切换到其他密钥。
            let Some(secret) =
                next_aggregate_api_secret(candidate.id.as_str(), secrets.as_slice())
            else {
                continue;
            };
            // 中文注释：每次尝试开始先清空，避免 send() 超时/连接失败时沿用上一次尝试的响应头 ID 造成串号。
            last_attempt_upstream_client_request_id = None;

            let mut url = match build_upstream_url(candidate_url.as_str(), effective_path.as_str()) {
                Ok(url) => url,
                Err(_) => {
                    last_attempt_url = Some(candidate_url.clone());
                    last_attempt_supplier_name = candidate_supplier_name.clone();
                    last_attempt_error = Some("invalid aggregate api url".to_string());
                    last_failure_status = 502;
                    candidate_failure_status = Some(502);
                    candidate_failure_error = last_attempt_error.clone();
                    break;
                }
            };

            match &auth_config {
                AggregateApiAuthConfig::ApiKeyQuery { name } => {
                    url = replace_query_param(url, name.as_str(), secret.trim());
                }
                AggregateApiAuthConfig::UserPassQueryPair {
                    username_name,
                    password_name,
                } => {
                    let parsed: UserPassSecret = serde_json::from_str(secret.trim())
                        .map_err(|_| "invalid aggregate api secret".to_string())?;
                    url = replace_query_param(url, username_name.as_str(), parsed.username.as_str());
                    url = replace_query_param(url, password_name.as_str(), parsed.password.as_str());
                }
                _ => {}
            }

            let (sent_body, sent_content_encoding) =
                match (&compressed_body, compression_disabled) {
                    (Some((compressed, encoding)), false) => {
                        (compressed.clone(), Some(*encoding))
                    }
                    _ => (effective_body.clone(), None),
                };
            let builder = build_aggregate_api_request(
                &client,
                request.as_ref().expect("request should still be available"),
                method,
                url.clone(),
                &sent_body,
                sent_content_encoding,
                secret.as_str(),
                &auth_config,
                &injected_headers,
                trace_id,
                request_deadline,
                is_stream,
            )?;
            let dispatch = format!("candidate_attempt_{attempt_idx}");
            super::super::super::trace_log::log_upstream_request_body(
                trace_id,
                "aggregate_api",
                dispatch.as_str(),
                url.as_str(),
                sent_content_encoding,
                body.as_ref(),
                sent_body.as_ref(),
            );

            let attempt_started_at = Instant::now();
            let upstream = match builder.send() {
                Ok(resp) => {
                    let duration_ms =
                        super::super::super::duration_to_millis(attempt_started_at.elapsed());
                    super::super::super::metrics::record_gateway_upstream_attempt(
                        duration_ms,
                        false,
                    );
                    resp
                }
                Err(err) => {
                    let duration_ms =
                        super::super::super::duration_to_millis(attempt_started_at.elapsed());
                    super::super::super::metrics::record_gateway_upstream_attempt(
                        duration_ms,
                        true,
                    );
                    let message = format!("aggregate api upstream error: {err}");
                    last_attempt_url = Some(url.as_str().to_string());
                    last_attempt_supplier_name = candidate_supplier_name.clone();
                    last_attempt_error = Some(message.clone());
                    last_failure_status = 502;
                    candidate_failure_status = Some(502);
                    candidate_failure_error = Some(message);
                    if attempt_idx < AGGREGATE_API_RETRY_ATTEMPTS_PER_CHANNEL {
                        continue;
                    }
                    break;
                }
            };
            last_attempt_upstream_client_request_id =
                first_upstream_header(upstream.headers(), &["x-client-request-id"]);

            if !upstream.status().is_success() {
                let status_code = upstream.status().as_u16();
                let upstream_request_id = first_upstream_header(
                    upstream.headers(),
                    &["x-request-id", "x-oai-request-id"],
                );
                let upstream_cf_ray = first_upstream_header(upstream.headers(), &["cf-ray"]);
                let upstream_auth_error =
                    first_upstream_header(upstream.headers(), &["x-openai-authorization-error"]);
                let upstream_identity_error_code =
                    crate::gateway::extract_identity_error_code_from_headers(upstream.headers());
                let upstream_body = upstream
                    .bytes()
                    .map_err(|err| format!("read upstream body failed: {err}"))?;
                let message = aggregate_api_failure_message(
                    status_code,
                    upstream_body.as_ref(),
                    upstream_request_id.as_deref(),
                    upstream_cf_ray.as_deref(),
                    upstream_auth_error.as_deref(),
                    upstream_identity_error_code.as_deref(),
                );
                last_attempt_url = Some(url.as_str().to_string());
                last_attempt_supplier_name = candidate_supplier_name.clone();
                last_attempt_error = Some(message.clone());
                last_failure_status = 502;
                candidate_failure_status = Some(status_code);
                candidate_failure_error = Some(message);
                if sent_content_encoding.is_some()
                    && matches!(status_code, 400 | 415 | 422)
                    && attempt_idx < AGGREGATE_API_RETRY_ATTEMPTS_PER_CHANNEL
                {
                    compression_disabled = true;
                    log::warn!(
                        "event=aggregate_api_request_compression_fallback candidate_id={} status={} algorithm={}",
                        candidate.id,
                        status_code,
                        sent_content_encoding.unwrap_or("-")
                    );
                    continue;
                }
                if should_retry_same_aggregate_candidate(status_code)
                    && attempt_idx < AGGREGATE_API_RETRY_ATTEMPTS_PER_CHANNEL
                {
                    continue;
                }
                break;
            }

            let inflight_guard = super::super::super::acquire_account_inflight(key_id);
            let passthrough_sse_protocol =
                resolve_passthrough_sse_protocol(&candidate, path, response_adapter);
            let (bridge, failover_request) = super::super::super::respond_with_upstream(
                request
                    .take()
                    .expect("request should be available before bridge"),
                upstream,
                inflight_guard,
                response_adapter,
                passthrough_sse_protocol,
                None,
                path,
                None,
                is_stream,
                candidate_idx + 1 < total_candidates,
                model_type == ModelType::Image,
                Some(trace_id),
                started_at,
            )?
            .into_parts();
            let bridge_output_text_len = bridge
                .usage
                .output_text
                .as_deref()
                .map(str::trim)
                .map(str::len)
                .unwrap_or(0);
            super::super::super::trace_log::log_bridge_result(
                trace_id,
                format!("{response_adapter:?}").as_str(),
                path,
                is_stream,
                bridge.stream_terminal_seen,
                bridge.stream_terminal_error.as_deref(),
                bridge.delivery_error.as_deref(),
                bridge_output_text_len,
                bridge.usage.output_tokens,
                bridge.delivered_status_code,
                bridge.upstream_error_hint.as_deref(),
                bridge.upstream_request_id.as_deref(),
                bridge.upstream_cf_ray.as_deref(),
                bridge.upstream_auth_error.as_deref(),
                bridge.upstream_identity_error_code.as_deref(),
                bridge.upstream_content_type.as_deref(),
                bridge.last_sse_event_type.as_deref(),
            );
            let bridge_ok = bridge.is_ok(is_stream);
            let mut final_error = bridge.upstream_error_hint.clone();
            if final_error.is_none() && !bridge_ok {
                final_error =
                    Some(bridge.error_message(is_stream).unwrap_or_else(|| {
                        "aggregate api upstream response incomplete".to_string()
                    }));
            }
            let status_code =
                bridge
                    .delivered_status_code
                    .unwrap_or_else(|| if bridge_ok { 200 } else { 502 });
            let status_code = if final_error.is_some() && status_code < 400 {
                502
            } else {
                status_code
            };
            let gateway_failover = should_failover_after_aggregate_bridge(
                final_error.as_deref(),
                candidate_idx + 1 < total_candidates,
                failover_request.is_some(),
            );
            let image_results_json = bridge.image_results_json.clone();
            let usage = bridge.usage;

            last_attempt_url = Some(url.as_str().to_string());
            last_attempt_supplier_name = candidate_supplier_name.clone();
            last_attempt_error = final_error.clone();
            last_failure_status = status_code;
            if gateway_failover {
                candidate_failure_status = Some(status_code);
                candidate_failure_error = final_error.clone();
                request = failover_request;
                break;
            }

            super::super::super::record_gateway_request_outcome(
                path,
                status_code,
                Some("aggregate_api"),
            );
            super::super::super::trace_log::log_request_final(
                trace_id,
                status_code,
                Some(key_id),
                Some(url.as_str()),
                final_error.as_deref(),
                started_at.elapsed().as_millis(),
            );
            if let Some(final_error_text) = final_error.as_deref() {
                push_aggregate_api_attempt_failure(
                    &mut aggregate_api_attempt_failures,
                    &candidate,
                    candidate_supplier_name.as_deref(),
                    status_code,
                    Some(final_error_text),
                );
            }
            super::super::super::write_request_log(
                storage,
                super::super::super::request_log::RequestLogTraceContext {
                    trace_id: Some(trace_id),
                    original_path: Some(original_path),
                    adapted_path: Some(path),
                    request_body,
                    response_body: usage.output_text.as_deref(),
                    queue_wait_ms,
                    response_adapter: Some(response_adapter),
                    model_type: Some(model_type),
                    image_count,
                    image_size,
                    image_results_json: image_results_json.as_deref(),
                    effective_service_tier: effective_service_tier_for_log,
                    aggregate_api_supplier_name: candidate_supplier_name.as_deref(),
                    aggregate_api_url: Some(candidate_url.as_str()),
                    aggregate_api_id: Some(candidate.id.as_str()),
                    attempted_aggregate_api_ids: Some(attempted_aggregate_api_ids.as_slice()),
                    aggregate_api_attempt_failures: (!aggregate_api_attempt_failures
                        .is_empty())
                        .then_some(aggregate_api_attempt_failures.as_slice()),
                    upstream_client_request_id: last_attempt_upstream_client_request_id
                        .as_deref(),
                    ..Default::default()
                },
                Some(key_id),
                None,
                path,
                request_method,
                model_for_log,
                reasoning_for_log,
                Some(url.as_str()),
                Some(status_code),
                RequestLogUsage {
                    input_tokens: usage.input_tokens,
                    cached_input_tokens: usage.cached_input_tokens,
                    output_tokens: usage.output_tokens,
                    total_tokens: usage.total_tokens,
                    reasoning_output_tokens: usage.reasoning_output_tokens,
                    first_response_ms: usage.first_response_ms,
                },
                final_error.as_deref(),
                Some(started_at.elapsed().as_millis()),
            );
            succeeded = true;
            break;
        }

        if succeeded {
            return Ok(());
        }

        push_aggregate_api_attempt_failure(
            &mut aggregate_api_attempt_failures,
            &candidate,
            candidate_supplier_name.as_deref(),
            candidate_failure_status.unwrap_or(last_failure_status),
            candidate_failure_error.as_deref(),
        );

        if candidate_idx + 1 < total_candidates {
            super::super::super::record_gateway_failover_attempt();
        }
    }

    let message =
        last_attempt_error.unwrap_or_else(|| "aggregate api upstream response failed".to_string());
    let status_code = last_failure_status;
    let request = request
        .take()
        .expect("request should still be available for failure response");
    super::super::super::record_gateway_request_outcome(path, status_code, Some("aggregate_api"));
    super::super::super::trace_log::log_request_final(
        trace_id,
        status_code,
        Some(key_id),
        last_attempt_url.as_deref(),
        Some(message.as_str()),
        started_at.elapsed().as_millis(),
    );
    super::super::super::write_request_log(
        storage,
        super::super::super::request_log::RequestLogTraceContext {
            trace_id: Some(trace_id),
            original_path: Some(original_path),
            adapted_path: Some(path),
            request_body,
            queue_wait_ms,
            response_adapter: Some(response_adapter),
            model_type: Some(model_type),
            image_count,
            image_size,
            effective_service_tier: effective_service_tier_for_log,
            aggregate_api_supplier_name: last_attempt_supplier_name.as_deref(),
            aggregate_api_url: last_attempt_url.as_deref(),
            aggregate_api_id: last_attempt_aggregate_api_id.as_deref(),
            attempted_aggregate_api_ids: Some(attempted_aggregate_api_ids.as_slice()),
            aggregate_api_attempt_failures: (!aggregate_api_attempt_failures.is_empty())
                .then_some(aggregate_api_attempt_failures.as_slice()),
            upstream_client_request_id: last_attempt_upstream_client_request_id.as_deref(),
            ..Default::default()
        },
        Some(key_id),
        None,
        path,
        request_method,
        model_for_log,
        reasoning_for_log,
        last_attempt_url.as_deref(),
        Some(status_code),
        RequestLogUsage::default(),
        Some(message.as_str()),
        Some(started_at.elapsed().as_millis()),
    );
    respond_error(request, status_code, message.as_str(), Some(trace_id));
    Ok(())
}

#[cfg(test)]
mod bridge_tests {
    use super::*;

    /// 函数 `candidate`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - id: 参数 id
    /// - sort: 参数 sort
    ///
    /// # 返回
    /// 返回函数执行结果
    fn candidate(id: &str, sort: i64) -> AggregateApi {
        AggregateApi {
            id: id.to_string(),
            provider_type: AGGREGATE_API_PROVIDER_CODEX.to_string(),
            supported_models: vec!["gpt-5.6-terra".to_string()],
            model_mapping: Default::default(),
            supplier_name: None,
            sort,
            url: format!("https://{id}.example.com"),
            auth_type: AGGREGATE_API_AUTH_APIKEY.to_string(),
            auth_params_json: None,
            request_compression: None,
            action: None,
            status: "active".to_string(),
            created_at: sort,
            updated_at: sort,
            last_test_at: None,
            last_test_status: None,
            last_test_error: None,
            sub2api_account_id: None,
            active_time_start: None,
            active_time_end: None,
            allowed_api_key_ids: Vec::new(),
        }
    }

    #[test]
    fn compress_aggregate_request_body_round_trips() {
        let mut raw = b"{\"input\":\"".to_vec();
        raw.extend(std::iter::repeat(b'a').take(96 * 1024));
        raw.extend_from_slice(b"\"}");
        for encoding in ["gzip", "zstd"] {
            let compressed = compress_aggregate_request_body(raw.as_slice(), encoding)
                .unwrap_or_else(|| panic!("{encoding} compress"));
            assert!(compressed.len() < raw.len(), "{encoding} should shrink");
            let decompressed = match encoding {
                "gzip" => {
                    let mut out = Vec::new();
                    std::io::Read::read_to_end(
                        &mut flate2::read::GzDecoder::new(compressed.as_ref()),
                        &mut out,
                    )
                    .expect("gzip decode");
                    out
                }
                _ => zstd::stream::decode_all(compressed.as_ref()).expect("zstd decode"),
            };
            assert_eq!(decompressed, raw);
        }
    }

    #[test]
    fn candidate_request_compression_reads_config() {
        let mut api = candidate("agg-compression", 0);
        assert_eq!(candidate_request_compression(&api), None);
        api.request_compression = Some(" GZIP ".to_string());
        assert_eq!(candidate_request_compression(&api), Some("gzip"));
        api.request_compression = Some("zstd".to_string());
        assert_eq!(candidate_request_compression(&api), Some("zstd"));
        api.request_compression = Some("off".to_string());
        assert_eq!(candidate_request_compression(&api), None);
    }

    /// 函数 `ids`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - items: 参数 items
    ///
    /// # 返回
    /// 返回函数执行结果
    fn ids(items: &[AggregateApi]) -> Vec<String> {
        items.iter().map(|item| item.id.clone()).collect()
    }

    /// 函数 `balanced_route_strategy_rotates_aggregate_candidates`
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
    fn balanced_route_strategy_rotates_aggregate_candidates() {
        let _guard = crate::test_env_guard();
        let previous = std::env::var("CODEXMANAGER_ROUTE_STRATEGY").ok();
        std::env::set_var("CODEXMANAGER_ROUTE_STRATEGY", "balanced");
        crate::gateway::reload_runtime_config_from_env();

        let mut candidates = vec![
            candidate("agg-a", 0),
            candidate("agg-b", 1),
            candidate("agg-c", 2),
        ];
        apply_gateway_route_strategy_to_aggregate_candidates(
            &mut candidates,
            "gk-aggregate-route-strategy",
            Some("gpt-5.4-mini"),
            None,
        );
        assert_eq!(ids(&candidates), vec!["agg-a", "agg-b", "agg-c"]);

        let mut second = vec![
            candidate("agg-a", 0),
            candidate("agg-b", 1),
            candidate("agg-c", 2),
        ];
        apply_gateway_route_strategy_to_aggregate_candidates(
            &mut second,
            "gk-aggregate-route-strategy",
            Some("gpt-5.4-mini"),
            None,
        );
        assert_eq!(ids(&second), vec!["agg-b", "agg-c", "agg-a"]);

        if let Some(value) = previous {
            std::env::set_var("CODEXMANAGER_ROUTE_STRATEGY", value);
        } else {
            std::env::remove_var("CODEXMANAGER_ROUTE_STRATEGY");
        }
        crate::gateway::reload_runtime_config_from_env();
    }

    /// 函数 `balanced_route_strategy_preserves_explicit_preferred_aggregate_api`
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
    fn balanced_route_strategy_preserves_explicit_preferred_aggregate_api() {
        let _guard = crate::test_env_guard();
        let previous = std::env::var("CODEXMANAGER_ROUTE_STRATEGY").ok();
        std::env::set_var("CODEXMANAGER_ROUTE_STRATEGY", "balanced");
        crate::gateway::reload_runtime_config_from_env();

        let mut candidates = vec![
            candidate("agg-preferred", 0),
            candidate("agg-b", 1),
            candidate("agg-c", 2),
        ];
        apply_gateway_route_strategy_to_aggregate_candidates(
            &mut candidates,
            "gk-aggregate-route-strategy-preferred",
            Some("gpt-5.4-mini"),
            Some("agg-preferred"),
        );
        assert_eq!(ids(&candidates), vec!["agg-preferred", "agg-b", "agg-c"]);

        let mut second = vec![
            candidate("agg-preferred", 0),
            candidate("agg-b", 1),
            candidate("agg-c", 2),
        ];
        apply_gateway_route_strategy_to_aggregate_candidates(
            &mut second,
            "gk-aggregate-route-strategy-preferred",
            Some("gpt-5.4-mini"),
            Some("agg-preferred"),
        );
        assert_eq!(ids(&second), vec!["agg-preferred", "agg-c", "agg-b"]);

        if let Some(value) = previous {
            std::env::set_var("CODEXMANAGER_ROUTE_STRATEGY", value);
        } else {
            std::env::remove_var("CODEXMANAGER_ROUTE_STRATEGY");
        }
        crate::gateway::reload_runtime_config_from_env();
    }
}

#[cfg(test)]
mod tests {
    use codexmanager_core::storage::{AggregateApi, AggregateModelMapping, Storage};

    use super::{
        aggregate_api_mapped_upstream_model, aggregate_api_supports_model,
        aggregate_api_within_active_time_window, apply_aggregate_api_model_mapping,
        build_upstream_url, effective_action_path, filter_aggregate_api_candidates,
        next_aggregate_api_secret, resolve_aggregate_api_rotation_candidates,
        resolve_passthrough_sse_protocol, should_failover_after_aggregate_bridge,
        should_retry_same_aggregate_candidate,
    };
    use crate::gateway::{PassthroughSseProtocol, ResponseAdapter};

    fn aggregate_api_with_action(action: Option<&str>) -> AggregateApi {
        AggregateApi {
            id: "agg-path-test".to_string(),
            provider_type: "claude".to_string(),
            supported_models: vec!["claude-haiku-4-5-20251001".to_string()],
            model_mapping: Default::default(),
            supplier_name: Some("test".to_string()),
            sort: 0,
            url: "https://open.bigmodel.cn/api/anthropic".to_string(),
            auth_type: "apikey".to_string(),
            auth_params_json: None,
            request_compression: None,
            action: action.map(str::to_string),
            status: "active".to_string(),
            created_at: 0,
            updated_at: 0,
            last_test_at: None,
            last_test_status: None,
            last_test_error: None,
            sub2api_account_id: None,
            active_time_start: None,
            active_time_end: None,
            allowed_api_key_ids: Vec::new(),
        }
    }

    #[test]
    fn model_mapping_exposes_alias_for_matching_case_sensitively() {
        let mut api = aggregate_api_with_action(None);
        api.model_mapping = vec![AggregateModelMapping {
            upstream: "deepseek41flash1017".to_string(),
            exposed: "deepseek-flash".to_string(),
            show_original: false,
        }];
        assert!(aggregate_api_supports_model(&api, Some("deepseek-flash")));
        assert!(!aggregate_api_supports_model(&api, Some("DEEPSEEK-FLASH")));
        assert!(!aggregate_api_supports_model(&api, Some("deepseek41flash1017")));
        assert_eq!(
            aggregate_api_mapped_upstream_model(&api, "deepseek-flash"),
            Some("deepseek41flash1017")
        );
        assert_eq!(
            aggregate_api_mapped_upstream_model(&api, "DeepSeek-Flash"),
            None
        );
        assert_eq!(aggregate_api_mapped_upstream_model(&api, "other"), None);

        // 开启「显示原始模型ID」后，上游ID也可直接匹配
        api.model_mapping[0].show_original = true;
        assert!(aggregate_api_supports_model(&api, Some("deepseek41flash1017")));
        assert!(!aggregate_api_supports_model(&api, Some("DEEPSEEK41FLASH1017")));

        // 同一上游模型映射多个对外名（1 对多），两个别名都应命中并改写
        api.model_mapping.push(AggregateModelMapping {
            upstream: "deepseek41flash1017".to_string(),
            exposed: "deepseek-chat".to_string(),
            show_original: false,
        });
        assert!(aggregate_api_supports_model(&api, Some("deepseek-chat")));
        assert_eq!(
            aggregate_api_mapped_upstream_model(&api, "deepseek-chat"),
            Some("deepseek41flash1017")
        );
    }

    #[test]
    fn model_mapping_rewrites_request_body_model() {
        let mut api = aggregate_api_with_action(None);
        api.model_mapping = vec![AggregateModelMapping {
            upstream: "DeepSeek-V4.1-Flash-1017".to_string(),
            exposed: "deepseek-flash".to_string(),
            show_original: false,
        }];
        let body = bytes::Bytes::from_static(br#"{"model":"deepseek-flash","input":"hi"}"#);
        let (upstream_model, rewritten) =
            apply_aggregate_api_model_mapping(&body, &api).expect("mapping applied");
        assert_eq!(upstream_model, "DeepSeek-V4.1-Flash-1017");
        let payload: serde_json::Value = serde_json::from_slice(rewritten.as_ref()).expect("json");
        assert_eq!(payload["model"], "DeepSeek-V4.1-Flash-1017");
        assert_eq!(payload["input"], "hi");

        // 请求大小写与对外名不一致时不改写、不命中
        let wrong_case = bytes::Bytes::from_static(br#"{"model":"DEEPSEEK-FLASH","input":"hi"}"#);
        assert!(apply_aggregate_api_model_mapping(&wrong_case, &api).is_none());
        let unmatched = bytes::Bytes::from_static(br#"{"model":"gpt-5","input":"hi"}"#);
        assert!(apply_aggregate_api_model_mapping(&unmatched, &api).is_none());
        let no_model = bytes::Bytes::from_static(br#"{"input":"hi"}"#);
        assert!(apply_aggregate_api_model_mapping(&no_model, &api).is_none());
    }

    #[test]
    fn aggregate_api_secret_rotation_cycles_in_order() {
        let secrets = vec![
            "key-a".to_string(),
            "key-b".to_string(),
            "key-c".to_string(),
        ];
        let api_id = format!("agg-rotation-test-{}", std::process::id());
        let picks = (0..5)
            .map(|_| next_aggregate_api_secret(api_id.as_str(), secrets.as_slice()).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(picks, vec!["key-a", "key-b", "key-c", "key-a", "key-b"]);

        let single_id = format!("agg-rotation-single-{}", std::process::id());
        let single = vec!["only-key".to_string()];
        for _ in 0..3 {
            assert_eq!(
                next_aggregate_api_secret(single_id.as_str(), single.as_slice()).as_deref(),
                Some("only-key")
            );
        }
        assert_eq!(next_aggregate_api_secret("agg-empty", &[]), None);
    }

    #[test]
    fn empty_custom_action_falls_back_to_original_path() {
        let api = aggregate_api_with_action(Some(""));
        let path = effective_action_path(&api, "/v1/messages?beta=true");
        assert_eq!(path, "/v1/messages?beta=true");
    }

    #[test]
    fn claude_messages_passthrough_uses_anthropic_native_terminal_rules() {
        let api = aggregate_api_with_action(None);
        let protocol =
            resolve_passthrough_sse_protocol(&api, "/v1/messages?beta=true", ResponseAdapter::Passthrough);
        assert_eq!(protocol, Some(PassthroughSseProtocol::AnthropicNative));
    }

    #[test]
    fn non_passthrough_adapter_does_not_override_sse_protocol() {
        let api = aggregate_api_with_action(None);
        let protocol =
            resolve_passthrough_sse_protocol(&api, "/v1/messages?beta=true", ResponseAdapter::AnthropicSse);
        assert_eq!(protocol, None);
    }

    #[test]
    fn build_upstream_url_preserves_base_path_prefix() {
        let url = build_upstream_url(
            "https://open.bigmodel.cn/api/anthropic",
            "/v1/messages?beta=true",
        )
        .expect("build upstream url");
        assert_eq!(
            url.as_str(),
            "https://open.bigmodel.cn/api/anthropic/v1/messages?beta=true"
        );
    }

    #[test]
    fn build_upstream_url_keeps_root_base_behavior() {
        let url = build_upstream_url("https://api.example.com", "/v1/messages?beta=true")
            .expect("build upstream url");
        assert_eq!(url.as_str(), "https://api.example.com/v1/messages?beta=true");
    }

    #[test]
    fn aggregate_api_409_does_not_retry_same_candidate() {
        assert!(!should_retry_same_aggregate_candidate(409));
    }

    #[test]
    fn aggregate_api_403_does_not_retry_same_candidate() {
        assert!(!should_retry_same_aggregate_candidate(403));
    }

    #[test]
    fn aggregate_api_5xx_still_retries_same_candidate() {
        assert!(should_retry_same_aggregate_candidate(503));
    }

    #[test]
    fn aggregate_bridge_failover_requires_preserved_request() {
        assert!(should_failover_after_aggregate_bridge(
            Some("workspace_deactivated"),
            true,
            true,
        ));
        assert!(!should_failover_after_aggregate_bridge(
            Some("workspace_deactivated"),
            true,
            false,
        ));
        assert!(!should_failover_after_aggregate_bridge(
            Some("workspace_deactivated"),
            false,
            true,
        ));
    }

    #[test]
    fn aggregate_api_active_time_window_allows_all_day_when_unset() {
        let api = aggregate_api_with_action(None);
        for minutes in [0, 1, 60, 12 * 60, 23 * 60 + 59] {
            assert!(aggregate_api_within_active_time_window(&api, minutes));
        }
    }

    #[test]
    fn aggregate_api_active_time_window_matches_same_day_range() {
        let mut api = aggregate_api_with_action(None);
        api.active_time_start = Some("09:00".to_string());
        api.active_time_end = Some("17:30".to_string());
        assert!(!aggregate_api_within_active_time_window(&api, 8 * 60 + 59));
        assert!(aggregate_api_within_active_time_window(&api, 9 * 60));
        assert!(aggregate_api_within_active_time_window(&api, 17 * 60 + 29));
        assert!(!aggregate_api_within_active_time_window(&api, 17 * 60 + 30));
    }

    #[test]
    fn aggregate_api_active_time_window_matches_overnight_range() {
        let mut api = aggregate_api_with_action(None);
        api.active_time_start = Some("23:00".to_string());
        api.active_time_end = Some("07:30".to_string());
        assert!(aggregate_api_within_active_time_window(&api, 23 * 60));
        assert!(aggregate_api_within_active_time_window(&api, 2 * 60));
        assert!(aggregate_api_within_active_time_window(&api, 7 * 60 + 29));
        assert!(!aggregate_api_within_active_time_window(&api, 7 * 60 + 30));
        assert!(!aggregate_api_within_active_time_window(&api, 12 * 60));
    }

    #[test]
    fn filter_aggregate_api_candidates_skips_suppliers_outside_active_window() {
        let mut night = aggregate_api_with_action(None);
        night.id = "agg-night".to_string();
        night.provider_type = "codex".to_string();
        night.active_time_start = Some("23:00".to_string());
        night.active_time_end = Some("07:30".to_string());

        let mut day = aggregate_api_with_action(None);
        day.id = "agg-day".to_string();
        day.provider_type = "codex".to_string();

        let apis = vec![night, day];
        let (candidates, blocked, _) = filter_aggregate_api_candidates(
            apis.clone(),
            "codex",
            Some("claude-haiku-4-5-20251001"),
            &[],
            "gk-test",
            2 * 60,
        );
        assert!(!blocked);
        assert_eq!(candidates.len(), 2);

        let (candidates, blocked, _) = filter_aggregate_api_candidates(
            apis,
            "codex",
            Some("claude-haiku-4-5-20251001"),
            &[],
            "gk-test",
            12 * 60,
        );
        assert!(blocked);
        assert_eq!(
            candidates
                .iter()
                .map(|candidate| candidate.id.as_str())
                .collect::<Vec<_>>(),
            vec!["agg-day"]
        );
    }

    /// 函数 `final_error_promotes_success_status_to_bad_gateway`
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
    fn final_error_promotes_success_status_to_bad_gateway() {
        let status_code = bridge_status_code(Some(200), true, Some("unsupported model"));
        assert_eq!(status_code, 502);
    }

    /// 函数 `successful_bridge_keeps_success_status`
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
    fn successful_bridge_keeps_success_status() {
        let status_code = bridge_status_code(Some(200), true, None);
        assert_eq!(status_code, 200);
    }

    /// 函数 `incomplete_bridge_without_status_defaults_to_bad_gateway`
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
    fn incomplete_bridge_without_status_defaults_to_bad_gateway() {
        let status_code = bridge_status_code(None, false, None);
        assert_eq!(status_code, 502);
    }

    /// 函数 `bridge_status_code`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - delivered_status_code: 参数 delivered_status_code
    /// - bridge_ok: 参数 bridge_ok
    /// - final_error: 参数 final_error
    ///
    /// # 返回
    /// 返回函数执行结果
    fn bridge_status_code(
        delivered_status_code: Option<u16>,
        bridge_ok: bool,
        final_error: Option<&str>,
    ) -> u16 {
        let status_code =
            delivered_status_code.unwrap_or_else(|| if bridge_ok { 200 } else { 502 });
        if final_error.is_some() && status_code < 400 {
            502
        } else {
            status_code
        }
    }

    #[test]
    fn aggregate_rotation_matches_final_model_before_applying_preferred_supplier() {
        let storage = Storage::open_in_memory().expect("open storage");
        storage.init().expect("init storage");

        let mut text = aggregate_api_with_action(None);
        text.id = "text-preferred".to_string();
        text.provider_type = "codex".to_string();
        text.supported_models = vec!["gpt-5.6-terra".to_string()];
        storage
            .insert_aggregate_api(&text)
            .expect("insert text supplier");

        let mut image = aggregate_api_with_action(None);
        image.id = "image-supplier".to_string();
        image.provider_type = "codex".to_string();
        image.supported_models = vec!["gpt-image2".to_string()];
        storage
            .insert_aggregate_api(&image)
            .expect("insert image supplier");

        let mut video = aggregate_api_with_action(None);
        video.id = "video-supplier".to_string();
        video.provider_type = "codex".to_string();
        video.supported_models = vec!["sora-2".to_string()];
        storage
            .insert_aggregate_api(&video)
            .expect("insert video supplier");

        let candidates = resolve_aggregate_api_rotation_candidates(
            &storage,
            "openai_compat",
            Some("gpt-image2"),
            Some("text-preferred"),
            "gk-test",
        )
        .expect("resolve image candidates");

        assert_eq!(
            candidates
                .iter()
                .map(|candidate| candidate.id.as_str())
                .collect::<Vec<_>>(),
            vec!["image-supplier"]
        );

        // 模型匹配严格区分大小写：大小写不一致不应命中供应商
        assert!(resolve_aggregate_api_rotation_candidates(
            &storage,
            "openai_compat",
            Some("GPT-IMAGE2"),
            Some("text-preferred"),
            "gk-test",
        )
        .is_err());
    }

    fn insert_platform_key_with_exclusions(storage: &Storage, excluded_ids: &[String]) {
        storage
            .insert_api_key(&codexmanager_core::storage::ApiKey {
                id: "gk-exclusion-test".to_string(),
                name: None,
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
                allowed_models: Vec::new(),
                key_hash: "hash-exclusion-test".to_string(),
                status: "active".to_string(),
                created_at: 0,
                last_used_at: None,
            })
            .expect("insert platform key");
        storage
            .update_api_key_excluded_aggregate_api_ids("gk-exclusion-test", excluded_ids)
            .expect("update excluded aggregate api ids");
    }

    #[test]
    fn aggregate_rotation_skips_platform_key_excluded_suppliers() {
        let storage = Storage::open_in_memory().expect("open storage");
        storage.init().expect("init storage");

        let mut excluded = aggregate_api_with_action(None);
        excluded.id = "agg-excluded".to_string();
        excluded.provider_type = "codex".to_string();
        excluded.supported_models = vec!["gpt-5.6-terra".to_string()];
        storage
            .insert_aggregate_api(&excluded)
            .expect("insert excluded supplier");

        let mut active = aggregate_api_with_action(None);
        active.id = "agg-active".to_string();
        active.provider_type = "codex".to_string();
        active.supported_models = vec!["gpt-5.6-terra".to_string()];
        storage
            .insert_aggregate_api(&active)
            .expect("insert active supplier");

        insert_platform_key_with_exclusions(&storage, &["agg-excluded".to_string()]);

        // 中文注释：即使被排除的供应商是密钥绑定的优选，也不再参与轮转。
        let candidates = resolve_aggregate_api_rotation_candidates(
            &storage,
            "openai_compat",
            Some("gpt-5.6-terra"),
            Some("agg-excluded"),
            "gk-exclusion-test",
        )
        .expect("resolve candidates");

        assert_eq!(
            candidates
                .iter()
                .map(|candidate| candidate.id.as_str())
                .collect::<Vec<_>>(),
            vec!["agg-active"]
        );

        insert_platform_key_with_exclusions(
            &storage,
            &["agg-excluded".to_string(), "agg-active".to_string()],
        );
        let err = resolve_aggregate_api_rotation_candidates(
            &storage,
            "openai_compat",
            Some("gpt-5.6-terra"),
            None,
            "gk-exclusion-test",
        )
        .expect_err("all suppliers excluded");
        assert!(err.contains("excluded by platform key"));
    }

    #[test]
    fn aggregate_rotation_restricts_suppliers_to_allowed_platform_keys() {
        let storage = Storage::open_in_memory().expect("open storage");
        storage.init().expect("init storage");

        let mut restricted = aggregate_api_with_action(None);
        restricted.id = "agg-restricted".to_string();
        restricted.provider_type = "codex".to_string();
        restricted.supported_models = vec!["gpt-5.6-terra".to_string()];
        restricted.allowed_api_key_ids = vec!["gk-allowed".to_string()];
        storage
            .insert_aggregate_api(&restricted)
            .expect("insert restricted supplier");

        let mut open = aggregate_api_with_action(None);
        open.id = "agg-open".to_string();
        open.provider_type = "codex".to_string();
        open.supported_models = vec!["gpt-5.6-terra".to_string()];
        storage
            .insert_aggregate_api(&open)
            .expect("insert open supplier");

        // 未在名单内的平台密钥只能命中的开放供应商，即使优选指向受限供应商也不生效。
        let candidates = resolve_aggregate_api_rotation_candidates(
            &storage,
            "openai_compat",
            Some("gpt-5.6-terra"),
            Some("agg-restricted"),
            "gk-other",
        )
        .expect("resolve candidates for other key");
        assert_eq!(
            candidates
                .iter()
                .map(|candidate| candidate.id.as_str())
                .collect::<Vec<_>>(),
            vec!["agg-open"]
        );

        // 名单内的平台密钥可以命中受限供应商，并保留优选顺序。
        let candidates = resolve_aggregate_api_rotation_candidates(
            &storage,
            "openai_compat",
            Some("gpt-5.6-terra"),
            Some("agg-restricted"),
            "gk-allowed",
        )
        .expect("resolve candidates for allowed key");
        assert_eq!(
            candidates
                .iter()
                .map(|candidate| candidate.id.as_str())
                .collect::<Vec<_>>(),
            vec!["agg-restricted", "agg-open"]
        );

        // 仅剩受限供应商时，其他平台密钥得到明确错误提示。
        storage
            .update_aggregate_api_status("agg-open", "disabled")
            .expect("disable open supplier");
        let err = resolve_aggregate_api_rotation_candidates(
            &storage,
            "openai_compat",
            Some("gpt-5.6-terra"),
            None,
            "gk-other",
        )
        .expect_err("restricted supplier not available");
        assert!(err.contains("restricted to specific platform keys"));
    }
}
