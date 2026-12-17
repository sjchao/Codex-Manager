use chrono::{Duration as ChronoDuration, Local, TimeZone};
use codexmanager_core::rpc::types::{
    AggregateApiPlatformKeyUsageDailySummary, AggregateApiUsageDailySummary,
    AggregateApiUsageSummaryResult,
};
use codexmanager_core::storage::{
    now_ts, AggregateApi, AggregateApiDailyUsage, AggregateApiUsageSyncCursor, Storage,
    Sub2ApiUsageUpdate,
};
use reqwest::blocking::{Client, RequestBuilder};
use reqwest::StatusCode;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::aggregate_api::AGGREGATE_API_AUTH_APIKEY;
use crate::storage_helpers::open_storage;

const SUB2API_USAGE_PAGE_SIZE: usize = 1000;
const SUB2API_USAGE_MAX_PAGES: usize = 100;
// 中文注释：面板按明文 key 精确匹配拿到 api_key_id 后，用量列表只拉这把 key 的记录，避免全账号翻页。
const SUB2API_KEYS_PAGE_SIZE: usize = 1000;
const SUB2API_KEYS_MAX_PAGES: usize = 5;
const SUB2API_TOKEN_REFRESH_AHEAD_SECS: i64 = 300;
const SUB2API_USAGE_POLL_INTERVAL: Duration = Duration::from_secs(60);
// 中文注释：账号汇总与每日用量仍按 10 分钟一轮；逐条回填每分钟都跑，积压由追平逻辑负责。
const SUB2API_FULL_SYNC_INTERVAL: Duration = Duration::from_secs(600);
// 中文注释：翻页失败（429/网络抖动）时的重试次数与退避基数。
const SUB2API_USAGE_MAX_RETRIES: usize = 3;
const SUB2API_USAGE_RETRY_BASE_DELAY: Duration = Duration::from_millis(800);
const SUB2API_USAGE_RETRY_MAX_DELAY: Duration = Duration::from_secs(20);
// 中文注释：上游静默截断 page_size 时返回的条数远小于请求值，必须识别出来继续翻页。
const SUB2API_USAGE_MIN_TRUNCATION_RATIO: usize = 2;
// 中文注释：连续这么多页都没有补上新成本，就认为已翻到同步过的区域，避免空转翻满 MAX_PAGES。
const SUB2API_USAGE_IDLE_PAGE_LIMIT: usize = 2;

static SUB2API_USAGE_POLLING_STARTED: OnceLock<()> = OnceLock::new();

#[derive(Debug)]
enum UsageHttpError {
    Unauthorized,
    RateLimited(String),
    /// 瞬时故障（网络抖动、5xx、响应体截断），退避重试后可恢复。
    Transient(String),
    /// 确定性失败（4xx、业务错误），重试无意义，直接上报。
    Failed(String),
}

#[derive(Clone, Copy)]
enum UsageTokenOwner<'a> {
    AggregateApi(&'a str),
    Sub2ApiAccount(&'a str),
}

fn normalized_non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn normalize_token_expires_at(value: Option<i64>) -> Option<i64> {
    value.map(|value| {
        if value > 1_000_000_000_000 {
            value / 1_000
        } else {
            value
        }
    })
}

fn sub2api_origin_from_url(raw_url: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(raw_url.trim())
        .map_err(|_| "aggregate api URL is invalid for Sub2API usage sync".to_string())?;
    let origin = url.origin().ascii_serialization();
    if origin == "null" {
        Err("aggregate api URL must use HTTP or HTTPS for Sub2API usage sync".to_string())
    } else {
        Ok(origin)
    }
}

fn is_success_payload(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return true;
    };
    if let Some(code) = object.get("code") {
        return matches!(code.as_i64(), Some(0)) || matches!(code.as_str(), Some("0"));
    }
    !matches!(object.get("success").and_then(Value::as_bool), Some(false))
}

fn response_data(value: &Value) -> &Value {
    value.get("data").unwrap_or(value)
}

fn read_number(value: Option<&Value>) -> Option<f64> {
    value.and_then(|value| match value {
        Value::Number(number) => number.as_f64(),
        Value::String(raw) => raw.trim().parse::<f64>().ok(),
        _ => None,
    })
}

fn read_i64(value: Option<&Value>) -> Option<i64> {
    value.and_then(|value| match value {
        Value::Number(number) => number.as_i64(),
        Value::String(raw) => raw.trim().parse::<i64>().ok(),
        _ => None,
    })
}

fn read_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn field<'a>(value: &'a Value, names: &[&str]) -> Option<&'a Value> {
    let object = value.as_object()?;
    names.iter().find_map(|name| object.get(*name))
}

fn array_field<'a>(value: &'a Value, names: &[&str]) -> Option<&'a Vec<Value>> {
    field(value, names).and_then(Value::as_array)
}

fn usage_items(value: &Value) -> Vec<&Value> {
    let data = response_data(value);
    if let Some(items) = data.as_array() {
        return items.iter().collect();
    }
    array_field(data, &["items", "records", "list", "usage"]).map_or_else(Vec::new, |items| {
        items.iter().collect()
    })
}

fn request_total(value: &Value) -> Option<usize> {
    let data = response_data(value);
    read_i64(field(data, &["total", "total_count", "totalCount"]))
        .and_then(|value| usize::try_from(value).ok())
}

static USAGE_API_KEY_IDS: OnceLock<Mutex<HashMap<(String, String), i64>>> = OnceLock::new();

fn cached_usage_api_key_id(origin: &str, api_key: &str) -> Option<i64> {
    USAGE_API_KEY_IDS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|cache| cache.get(&(origin.to_string(), api_key.to_string())).copied())
}

fn store_usage_api_key_id(origin: &str, api_key: &str, api_key_id: i64) {
    if let Ok(mut cache) = USAGE_API_KEY_IDS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        cache.insert((origin.to_string(), api_key.to_string()), api_key_id);
    }
}

fn call_json(builder: RequestBuilder) -> Result<Value, UsageHttpError> {
    let response = builder
        .send()
        .map_err(|err| UsageHttpError::Transient(format!("request failed: {err}")))?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        let message = response
            .json::<Value>()
            .ok()
            .and_then(|payload| read_string(field(&payload, &["message", "msg", "error", "reason"])))
            .unwrap_or_else(|| "unauthorized".to_string());
        if super::sub2api::is_session_binding_mismatch(message.as_str()) {
            return Err(UsageHttpError::Failed(format!("HTTP 401: {message}")));
        }
        return Err(UsageHttpError::Unauthorized);
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok());
        let message = match retry_after {
            Some(seconds) => format!("endpoint returned HTTP 429 (retry-after {seconds}s)"),
            None => "endpoint returned HTTP 429".to_string(),
        };
        return Err(UsageHttpError::RateLimited(message));
    }
    if status.is_server_error() {
        return Err(UsageHttpError::Transient(format!(
            "endpoint returned HTTP {}",
            status.as_u16()
        )));
    }
    if !status.is_success() {
        return Err(UsageHttpError::Failed(format!(
            "endpoint returned HTTP {}",
            status.as_u16()
        )));
    }
    let payload = response
        .json::<Value>()
        .map_err(|err| UsageHttpError::Transient(format!("invalid JSON response: {err}")))?;
    if !is_success_payload(&payload) {
        return Err(UsageHttpError::Failed(
            "endpoint returned an unsuccessful Sub2API result".to_string(),
        ));
    }
    Ok(payload)
}

/// 仅对瞬时故障（限流、网络抖动、5xx）退避重试；
/// 401 交给调用方刷新 token，4xx/业务错误属于确定性失败，重试只会白白占用限流配额。
fn call_json_with_retry(
    build: impl Fn() -> RequestBuilder,
    user_agent: Option<&str>,
) -> Result<Value, UsageHttpError> {
    let mut attempt = 0usize;
    loop {
        match call_json(with_user_agent(build(), user_agent)) {
            Ok(payload) => return Ok(payload),
            Err(error @ UsageHttpError::RateLimited(_))
            | Err(error @ UsageHttpError::Transient(_)) => {
                if attempt >= SUB2API_USAGE_MAX_RETRIES {
                    return Err(error);
                }
                attempt += 1;
                let backoff = SUB2API_USAGE_RETRY_BASE_DELAY
                    .saturating_mul(1u32 << (attempt - 1))
                    .min(SUB2API_USAGE_RETRY_MAX_DELAY);
                log::warn!(
                    "event=sub2api_usage_request_retry attempt={} backoff_ms={} err={}",
                    attempt,
                    backoff.as_millis(),
                    error_text(error)
                );
                thread::sleep(backoff);
            }
            Err(error) => return Err(error),
        }
    }
}

fn error_text(error: UsageHttpError) -> String {
    match error {
        UsageHttpError::Unauthorized => "endpoint returned HTTP 401".to_string(),
        UsageHttpError::RateLimited(message) => message,
        UsageHttpError::Transient(message) => message,
        UsageHttpError::Failed(message) => message,
    }
}

/// 面板开启会话 IP/UA 绑定时，所有携带面板 token 的请求都要带登录时的 User-Agent。
fn with_user_agent(builder: RequestBuilder, user_agent: Option<&str>) -> RequestBuilder {
    match user_agent.map(str::trim).filter(|value| !value.is_empty()) {
        Some(user_agent) => builder.header(reqwest::header::USER_AGENT, user_agent),
        None => builder,
    }
}

fn refresh_access_token(
    storage: &Storage,
    client: &Client,
    origin: &str,
    token_owner: UsageTokenOwner<'_>,
    auth_token: &mut String,
    refresh_token: &mut Option<String>,
    token_expires_at: &mut Option<i64>,
    user_agent: Option<&str>,
) -> Result<(), String> {
    let refresh = refresh_token
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Sub2API access token expired but refresh token is missing".to_string())?;
    let endpoint = format!("{origin}/api/v1/auth/refresh");
    let payload = call_json(with_user_agent(client.post(endpoint), user_agent).json(&serde_json::json!({
        "refresh_token": refresh,
    })))
    .map_err(error_text)?;
    let data = response_data(&payload);
    let next_access_token = read_string(field(data, &["access_token", "accessToken"]))
        .ok_or_else(|| "Sub2API refresh response did not include access_token".to_string())?;
    let next_refresh_token = read_string(field(data, &["refresh_token", "refreshToken"]));
    let expires_in = read_i64(field(data, &["expires_in", "expiresIn"]));
    *auth_token = next_access_token;
    if next_refresh_token.is_some() {
        *refresh_token = next_refresh_token;
    }
    *token_expires_at = expires_in
        .map(|seconds| now_ts().saturating_add(seconds.max(0)))
        .or_else(|| super::sub2api::jwt_expires_at(auth_token.as_str()));
    match token_owner {
        UsageTokenOwner::AggregateApi(api_id) => storage
            .update_aggregate_api_usage_tokens(
                api_id,
                auth_token.as_str(),
                refresh_token.as_deref(),
                *token_expires_at,
            ),
        UsageTokenOwner::Sub2ApiAccount(account_id) => storage
            .update_sub2api_account_tokens(
                account_id,
                auth_token.as_str(),
                refresh_token.as_deref(),
                *token_expires_at,
            ),
    }
    .map_err(|err| format!("persist refreshed Sub2API token failed: {err}"))
}

fn fetch_daily_usage(
    client: &Client,
    origin: &str,
    api_key: &str,
) -> Result<Value, String> {
    call_json_with_retry(
        || {
            client
                .get(format!("{origin}/v1/usage"))
                .bearer_auth(api_key.trim())
        },
        None,
    )
    .map_err(error_text)
}

fn persist_daily_usage(
    storage: &Storage,
    api_id: &str,
    payload: &Value,
    today: &str,
) -> Result<(), String> {
    let data = response_data(payload);
    let usage = data.get("usage").unwrap_or(data);
    let synced_at = now_ts();
    let mut persisted_today = false;
    if let Some(days) = array_field(usage, &["daily_usage", "dailyUsage", "days"]) {
        for day in days {
            let Some(usage_date) = read_string(field(day, &["date", "usage_date", "usageDate"])) else {
                continue;
            };
            let actual_cost = read_number(field(day, &["actual_cost", "actualCost"]))
                .unwrap_or(0.0);
            let total_cost = read_number(field(day, &["total_cost", "totalCost"]));
            let request_count = read_i64(field(day, &["request_count", "requestCount", "count"]));
            storage
                .upsert_aggregate_api_daily_usage(&AggregateApiDailyUsage {
                    aggregate_api_id: api_id.to_string(),
                    usage_date: usage_date.clone(),
                    actual_cost,
                    total_cost,
                    request_count,
                    synced_at,
                })
                .map_err(|err| format!("persist Sub2API daily usage failed: {err}"))?;
            persisted_today |= usage_date == today;
        }
    }
    if !persisted_today {
        if let Some(today_usage) = usage.get("today").or_else(|| Some(usage)) {
            // 中文注释：面板首页统计（dashboard/stats）把当日数据平铺在 today_* 字段上，
            // 其它形态的响应则用 actual_cost/total_cost/request_count，这里两种都兼容。
            let actual_cost = read_number(field(
                today_usage,
                &[
                    "today_actual_cost",
                    "todayActualCost",
                    "actual_cost",
                    "actualCost",
                ],
            ))
            .unwrap_or(0.0);
            let total_cost = read_number(field(
                today_usage,
                &["today_cost", "todayCost", "total_cost", "totalCost"],
            ));
            let request_count = read_i64(field(
                today_usage,
                &[
                    "today_requests",
                    "todayRequests",
                    "request_count",
                    "requestCount",
                    "count",
                ],
            ));
            storage
                .upsert_aggregate_api_daily_usage(&AggregateApiDailyUsage {
                    aggregate_api_id: api_id.to_string(),
                    usage_date: today.to_string(),
                    actual_cost,
                    total_cost,
                    request_count,
                    synced_at,
                })
                .map_err(|err| format!("persist Sub2API current daily usage failed: {err}"))?;
        }
    }
    Ok(())
}

fn find_api_key_id(payload: &Value, api_key: &str) -> Option<i64> {
    usage_items(payload).into_iter().find_map(|item| {
        if read_string(field(item, &["key"]))? != api_key {
            return None;
        }
        read_i64(field(item, &["id", "key_id", "keyId"]))
    })
}

fn resolve_usage_api_key_id(
    storage: &Storage,
    client: &Client,
    origin: &str,
    aggregate_api_id: &str,
    api_key: &str,
    token_owner: UsageTokenOwner<'_>,
    auth_token: &mut String,
    refresh_token: &mut Option<String>,
    token_expires_at: &mut Option<i64>,
    user_agent: Option<&str>,
) -> Option<i64> {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return None;
    }
    if let Some(api_key_id) = cached_usage_api_key_id(origin, api_key) {
        return Some(api_key_id);
    }
    let mut refreshed_after_401 = false;
    let mut page = 1usize;
    while page <= SUB2API_KEYS_MAX_PAGES {
        let result = call_json_with_retry(
            || {
                client
                    .get(format!("{origin}/api/v1/keys"))
                    .bearer_auth(auth_token.as_str())
                    .query(&[
                        ("page", page.to_string()),
                        ("page_size", SUB2API_KEYS_PAGE_SIZE.to_string()),
                    ])
            },
            user_agent,
        );
        match result {
            Ok(payload) => {
                if let Some(api_key_id) = find_api_key_id(&payload, api_key) {
                    store_usage_api_key_id(origin, api_key, api_key_id);
                    return Some(api_key_id);
                }
                if usage_items(&payload).len() < SUB2API_KEYS_PAGE_SIZE {
                    return None;
                }
                page += 1;
            }
            Err(UsageHttpError::Unauthorized) if !refreshed_after_401 => {
                refreshed_after_401 = true;
                if let Err(error) = refresh_access_token(
                    storage,
                    client,
                    origin,
                    token_owner,
                    auth_token,
                    refresh_token,
                    token_expires_at,
                    user_agent,
                ) {
                    log::warn!(
                        "event=sub2api_usage_key_lookup_failed aggregate_api_id={} err={}",
                        aggregate_api_id,
                        error
                    );
                    return None;
                }
            }
            Err(error) => {
                log::warn!(
                    "event=sub2api_usage_key_lookup_failed aggregate_api_id={} err={}",
                    aggregate_api_id,
                    error_text(error)
                );
                return None;
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn fetch_usage_page(
    client: &Client,
    origin: &str,
    auth_token: &str,
    page: usize,
    start_date: &str,
    end_date: &str,
    api_key_id: Option<i64>,
    user_agent: Option<&str>,
) -> Result<Value, UsageHttpError> {
    let mut query = vec![
        ("page", page.to_string()),
        ("page_size", SUB2API_USAGE_PAGE_SIZE.to_string()),
        ("start_date", start_date.to_string()),
        ("end_date", end_date.to_string()),
    ];
    if let Some(api_key_id) = api_key_id {
        query.push(("api_key_id", api_key_id.to_string()));
    }
    call_json_with_retry(
        || {
            client
                .get(format!("{origin}/api/v1/usage"))
                .bearer_auth(auth_token)
                .query(&query)
        },
        user_agent,
    )
}

/// 一轮逐条回填的结果，供调用方决定状态与是否继续追平。
#[derive(Debug, Default, Clone, Copy)]
struct UsageSyncOutcome {
    pages: usize,
    records: usize,
    matched: usize,
    newly_filled: usize,
    /// true 表示已翻到末尾或已翻到同步过的区域，没有遗漏页。
    reached_end: bool,
}

#[allow(clippy::too_many_arguments)]
fn sync_request_usage(
    storage: &Storage,
    client: &Client,
    origin: &str,
    aggregate_api_id: &str,
    api_keys: &[String],
    token_owner: UsageTokenOwner<'_>,
    auth_token: &mut String,
    refresh_token: &mut Option<String>,
    token_expires_at: &mut Option<i64>,
    user_agent: Option<&str>,
) -> Result<UsageSyncOutcome, String> {
    let near_expiry = token_expires_at.is_some_and(|expires_at| {
        expires_at <= now_ts().saturating_add(SUB2API_TOKEN_REFRESH_AHEAD_SECS)
    }) || (token_expires_at.is_none()
        && refresh_token.as_deref().is_some_and(|value| !value.trim().is_empty()));
    if near_expiry {
        refresh_access_token(
            storage,
            client,
            origin,
            token_owner,
            auth_token,
            refresh_token,
            token_expires_at,
            user_agent,
        )?;
    }

    // 中文注释：网关轮询全部密钥转发，只按第一把 key 过滤会漏掉其余密钥的用量；
    // 这里给每把密钥都解析 api_key_id，全部解析成功才逐 key 拉取，否则退回不带过滤的全量拉取。
    let mut api_key_ids = Vec::new();
    let mut all_resolved = !api_keys.is_empty();
    for api_key in api_keys {
        match resolve_usage_api_key_id(
            storage,
            client,
            origin,
            aggregate_api_id,
            api_key.as_str(),
            token_owner,
            auth_token,
            refresh_token,
            token_expires_at,
            user_agent,
        ) {
            Some(api_key_id) => api_key_ids.push(api_key_id),
            None => {
                all_resolved = false;
                break;
            }
        }
    }
    let filters: Vec<Option<i64>> = if all_resolved {
        api_key_ids.into_iter().map(Some).collect()
    } else {
        vec![None]
    };

    // 中文注释：窗口取“昨天到今天”，跨零点时上一轮的记录仍能回填。
    let today = Local::now().date_naive();
    let start_date = (today - ChronoDuration::days(1)).format("%F").to_string();
    let end_date = today.format("%F").to_string();

    let mut outcome = UsageSyncOutcome::default();
    outcome.reached_end = true;
    for api_key_id in filters {
        let result = sync_usage_pages(
            storage,
            client,
            origin,
            aggregate_api_id,
            token_owner,
            auth_token,
            refresh_token,
            token_expires_at,
            start_date.as_str(),
            end_date.as_str(),
            api_key_id,
            user_agent,
        )?;
        outcome.pages = outcome.pages.saturating_add(result.pages);
        outcome.records = outcome.records.saturating_add(result.records);
        outcome.matched = outcome.matched.saturating_add(result.matched);
        outcome.newly_filled = outcome.newly_filled.saturating_add(result.newly_filled);
        outcome.reached_end = outcome.reached_end && result.reached_end;
    }
    Ok(outcome)
}

#[allow(clippy::too_many_arguments)]
fn sync_usage_pages(
    storage: &Storage,
    client: &Client,
    origin: &str,
    aggregate_api_id: &str,
    token_owner: UsageTokenOwner<'_>,
    auth_token: &mut String,
    refresh_token: &mut Option<String>,
    token_expires_at: &mut Option<i64>,
    start_date: &str,
    end_date: &str,
    api_key_id: Option<i64>,
    user_agent: Option<&str>,
) -> Result<UsageSyncOutcome, String> {
    let mut api_key_id = api_key_id;
    let mut refreshed_after_401 = false;
    let mut outcome = UsageSyncOutcome::default();
    let mut idle_pages = 0usize;

    for page in 1..=SUB2API_USAGE_MAX_PAGES {
        let payload = match fetch_usage_page(
            client,
            origin,
            auth_token.as_str(),
            page,
            start_date,
            end_date,
            api_key_id,
            user_agent,
        ) {
            Ok(payload) => payload,
            Err(UsageHttpError::Unauthorized) if !refreshed_after_401 => {
                refreshed_after_401 = true;
                refresh_access_token(
                    storage,
                    client,
                    origin,
                    token_owner,
                    auth_token,
                    refresh_token,
                    token_expires_at,
                    user_agent,
                )?;
                fetch_usage_page(
                    client,
                    origin,
                    auth_token.as_str(),
                    page,
                    start_date,
                    end_date,
                    api_key_id,
                    user_agent,
                )
                .map_err(error_text)?
            }
            Err(UsageHttpError::Failed(message)) if api_key_id.is_some() => {
                // 中文注释：key 过滤不被面板接受（如跨账号 key）时退回全量拉取，保证回填不中断。
                log::warn!(
                    "event=sub2api_usage_filter_dropped aggregate_api_id={} err={}",
                    aggregate_api_id,
                    message
                );
                api_key_id = None;
                fetch_usage_page(
                    client,
                    origin,
                    auth_token.as_str(),
                    page,
                    start_date,
                    end_date,
                    api_key_id,
                    user_agent,
                )
                .map_err(error_text)?
            }
            Err(error) => return Err(error_text(error)),
        };

        let items = usage_items(&payload);
        let item_count = items.len();
        if item_count == 0 {
            outcome.reached_end = true;
            return Ok(outcome);
        }

        let synced_at = now_ts();
        let mut updates = Vec::with_capacity(item_count);
        for item in &items {
            let Some(request_id) = read_string(field(item, &["request_id", "requestId"])) else {
                continue;
            };
            let trace_id = request_id
                .strip_prefix("client:")
                .unwrap_or(request_id.as_str())
                .trim();
            if trace_id.is_empty() {
                continue;
            }
            updates.push(Sub2ApiUsageUpdate {
                trace_id: trace_id.to_string(),
                actual_cost: read_number(field(item, &["actual_cost", "actualCost"])),
                total_cost: read_number(field(item, &["total_cost", "totalCost"])),
                duration_ms: read_i64(field(item, &["duration_ms", "durationMs"])),
                first_response_ms: read_i64(field(item, &["first_token_ms", "firstTokenMs"])),
                synced_at,
            });
        }
        let applied = storage
            .update_request_log_sub2api_usage_batch(aggregate_api_id, updates.as_slice())
            .map_err(|err| format!("update request log Sub2API usage failed: {err}"))?;

        outcome.pages = outcome.pages.saturating_add(1);
        outcome.records = outcome.records.saturating_add(item_count);
        outcome.matched = outcome.matched.saturating_add(applied.matched);
        outcome.newly_filled = outcome.newly_filled.saturating_add(applied.newly_filled);

        let total = request_total(&payload);
        // 中文注释：上游静默截断 page_size 时 item_count 会远小于请求值，绝不能凭“不足一页”判定到末尾，
        // 否则永远停在第 1 页。改用 total 与“连续多页无进展”判断。
        if total.is_some_and(|total| outcome.records >= total) {
            outcome.reached_end = true;
            return Ok(outcome);
        }
        // 中文注释：连续多页没有补上任何新成本就停——对应已同步过的区域，或上游根本不计费的请求。
        // 不在这里查本地缺口：62 万行的 request_logs 上每页全表扫一次的开销远大于收益。
        if applied.newly_filled == 0 {
            idle_pages = idle_pages.saturating_add(1);
        } else {
            idle_pages = 0;
        }
        if idle_pages >= SUB2API_USAGE_IDLE_PAGE_LIMIT {
            outcome.reached_end = true;
            return Ok(outcome);
        }
        if item_count < SUB2API_USAGE_PAGE_SIZE
            && item_count < SUB2API_USAGE_PAGE_SIZE / SUB2API_USAGE_MIN_TRUNCATION_RATIO
        {
            log::warn!(
                "event=sub2api_usage_page_truncated aggregate_api_id={} page={} items={} requested={} total={:?}",
                aggregate_api_id,
                page,
                item_count,
                SUB2API_USAGE_PAGE_SIZE,
                total
            );
        }
    }

    // 中文注释：触顶说明本轮没翻完，不算失败；下一轮从第 1 页继续追，直到补满为止。
    outcome.reached_end = false;
    log::warn!(
        "event=sub2api_usage_sync_incomplete aggregate_api_id={} pages={} records={} matched={} newly_filled={}",
        aggregate_api_id,
        outcome.pages,
        outcome.records,
        outcome.matched,
        outcome.newly_filled
    );
    Ok(outcome)
}

fn sync_one_aggregate_api_usage(
    storage: &Storage,
    api: &AggregateApi,
    full_sync: bool,
) -> Result<(), String> {
    if !api.auth_type.eq_ignore_ascii_case(AGGREGATE_API_AUTH_APIKEY) {
        return Err("Sub2API usage sync only supports API key aggregate APIs".to_string());
    }
    let bound_account = api.sub2api_account_id.as_deref().and_then(|id| storage.find_sub2api_account_by_id(id).ok().flatten());
    let user_agent = bound_account
        .as_ref()
        .and_then(|account| account.user_agent.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let credential = match bound_account.as_ref() {
        Some(account) => (account.auth_token.clone(), account.refresh_token.clone(), account.token_expires_at, UsageTokenOwner::Sub2ApiAccount(account.id.as_str())),
        None => {
            let credential = storage.find_aggregate_api_usage_credential_by_id(api.id.as_str()).map_err(|err| format!("read Sub2API usage credential failed: {err}"))?.ok_or_else(|| "Sub2API usage credential is not configured".to_string())?;
            (credential.auth_token, credential.refresh_token, credential.token_expires_at, UsageTokenOwner::AggregateApi(api.id.as_str()))
        }
    };
    // 中文注释：网关按顺序轮询全部密钥，用量同步必须覆盖每一把，否则非首把密钥的请求永远缺成本。
    let api_keys = storage
        .list_aggregate_api_secrets(api.id.as_str())
        .unwrap_or_default();
    let origin = sub2api_origin_from_url(bound_account.as_ref().map(|a| a.base_url.as_str()).unwrap_or(api.url.as_str()))?;
    let client = crate::gateway::fresh_upstream_client_with_timeout(Duration::from_secs(30));
    let today = Local::now().date_naive().format("%F").to_string();
    let mut auth_token = credential.0;
    let mut refresh_token = credential.1;
    let mut token_expires_at = credential.2;

    let daily_result = if full_sync {
        match api_keys.first().map(String::as_str) {
            Some(api_key) if bound_account.is_none() => fetch_daily_usage(&client, origin.as_str(), api_key).and_then(|payload| persist_daily_usage(storage, api.id.as_str(), &payload, today.as_str())),
            // 中文注释：面板的 /api/v1/usage/stats 不认 period=day，会退化成近 7 天口径；改取面板首页统计，
            // 它的 today_actual_cost/today_cost/today_requests 才是当日数据（账号汇总用的也是这个接口）。
            _ => call_json_with_retry(|| client.get(format!("{origin}/api/v1/usage/dashboard/stats")).bearer_auth(auth_token.as_str()), user_agent).map_err(error_text).and_then(|payload| persist_daily_usage(storage, api.id.as_str(), &payload, today.as_str())),
        }
    } else {
        Ok(())
    };
    let request_result = sync_request_usage(
        storage,
        &client,
        origin.as_str(),
        api.id.as_str(),
        api_keys.as_slice(),
        credential.3,
        &mut auth_token,
        &mut refresh_token,
        &mut token_expires_at,
        user_agent,
    );

    match (daily_result, request_result) {
        (Ok(()), Ok(outcome)) => {
            persist_sync_cursor(storage, api.id.as_str(), &outcome);
            storage
                .record_aggregate_api_usage_sync_status(api.id.as_str(), "success", None)
                .map_err(|err| format!("update Sub2API sync status failed: {err}"))?;
            Ok(())
        }
        (daily_result, request_result) => {
            let mut errors = Vec::new();
            if let Err(error) = daily_result {
                errors.push(format!("daily cost: {error}"));
            }
            if let Err(error) = request_result {
                errors.push(format!("request usage: {error}"));
            }
            let status = if errors.len() == 2 { "failed" } else { "partial" };
            let message = errors.join("; ");
            // 中文注释：凭证表为空时旧实现写状态等于静默失败，这里落到独立表保证可观测。
            storage
                .record_aggregate_api_usage_sync_status(
                    api.id.as_str(),
                    status,
                    Some(message.as_str()),
                )
                .map_err(|err| format!("update Sub2API sync status failed: {err}"))?;
            Err(message)
        }
    }
}

/// 把本轮追平进度落库；失败只记日志，不影响主流程。
fn persist_sync_cursor(storage: &Storage, aggregate_api_id: &str, outcome: &UsageSyncOutcome) {
    let today = Local::now().date_naive();
    // 中文注释：这里不查本地缺口——62 万行的 request_logs 上每轮全表扫一次得不偿失。
    let cursor = AggregateApiUsageSyncCursor {
        aggregate_api_id: aggregate_api_id.to_string(),
        window_start_date: (today - ChronoDuration::days(1)).format("%F").to_string(),
        window_end_date: today.format("%F").to_string(),
        last_recorded_at: Some(now_ts()),
        pages_synced: outcome.pages as i64,
        records_synced: outcome.records as i64,
        completed_at: outcome.reached_end.then(now_ts),
        updated_at: now_ts(),
    };
    if let Err(err) = storage.upsert_aggregate_api_usage_sync_cursor(&cursor) {
        log::warn!(
            "event=sub2api_usage_cursor_persist_failed aggregate_api_id={} err={}",
            aggregate_api_id,
            err
        );
    }
    log::info!(
        "event=sub2api_usage_synced aggregate_api_id={} pages={} records={} matched={} newly_filled={} reached_end={}",
        aggregate_api_id,
        outcome.pages,
        outcome.records,
        outcome.matched,
        outcome.newly_filled,
        outcome.reached_end
    );
}

pub(crate) fn save_aggregate_api_usage_credentials(
    api_id: &str,
    auth_token: Option<String>,
    refresh_token: Option<String>,
    token_expires_at: Option<i64>,
) -> Result<(), String> {
    let api_id = api_id.trim();
    if api_id.is_empty() {
        return Err("aggregate api id required".to_string());
    }
    let auth_token = normalized_non_empty(auth_token)
        .ok_or_else(|| "Sub2API auth token is required".to_string())?;
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let api = storage
        .find_aggregate_api_by_id(api_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "aggregate api not found".to_string())?;
    if !api.auth_type.eq_ignore_ascii_case(AGGREGATE_API_AUTH_APIKEY) {
        return Err("Sub2API usage sync only supports API key aggregate APIs".to_string());
    }
    storage
        .upsert_aggregate_api_usage_credential(
            api_id,
            auth_token.as_str(),
            normalized_non_empty(refresh_token).as_deref(),
            normalize_token_expires_at(token_expires_at),
        )
        .map_err(|err| format!("persist Sub2API usage credential failed: {err}"))
}

pub(crate) fn read_aggregate_api_usage_summary() -> Result<AggregateApiUsageSummaryResult, String> {
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let today = Local::now().date_naive();
    let usage_date = today.format("%F").to_string();
    let statuses = storage
        .list_aggregate_api_usage_sync_statuses()
        .map_err(|err| format!("list Sub2API usage sync status failed: {err}"))?
        .into_iter()
        .map(|status| (status.aggregate_api_id.clone(), status))
        .collect::<HashMap<_, _>>();
    let sub2api_accounts = storage
        .list_sub2api_account_summaries()
        .map_err(|err| format!("list Sub2API accounts failed: {err}"))?
        .into_iter()
        .map(|account| (account.id.clone(), account))
        .collect::<HashMap<_, _>>();
    let mut total_actual_cost = 0.0;
    let mut counted_sub2api_account_ids = std::collections::HashSet::new();
    let mut items = Vec::new();
    for api in storage
        .list_aggregate_apis()
        .map_err(|err| format!("list aggregate APIs failed: {err}"))?
    {
        let legacy_status = statuses.get(api.id.as_str());
        let bound_account = api
            .sub2api_account_id
            .as_deref()
            .and_then(|id| sub2api_accounts.get(id));
        if legacy_status.is_none() && bound_account.is_none() {
            continue;
        }
        let daily = storage
            .find_aggregate_api_daily_usage(api.id.as_str(), usage_date.as_str())
            .map_err(|err| format!("read Sub2API daily usage failed: {err}"))?;
        let actual_cost = daily.as_ref().map(|item| item.actual_cost).unwrap_or(0.0);
        let should_add_to_total = api
            .sub2api_account_id
            .as_deref()
            .map(|account_id| counted_sub2api_account_ids.insert(account_id.to_string()))
            .unwrap_or(true);
        if should_add_to_total {
            total_actual_cost += actual_cost;
        }
        items.push(AggregateApiUsageDailySummary {
            aggregate_api_id: api.id,
            supplier_name: api.supplier_name,
            url: api.url,
            usage_date: usage_date.clone(),
            actual_cost,
            total_cost: daily.as_ref().and_then(|item| item.total_cost),
            request_count: daily.as_ref().and_then(|item| item.request_count),
            synced_at: daily.as_ref().map(|item| item.synced_at),
            configured: legacy_status.is_some_and(|status| status.configured) || bound_account.is_some(),
            last_sync_at: legacy_status
                .and_then(|status| status.last_sync_at)
                .or_else(|| bound_account.and_then(|account| account.last_sync_at)),
            last_sync_status: legacy_status
                .and_then(|status| status.last_sync_status.clone())
                .or_else(|| bound_account.and_then(|account| account.last_sync_status.clone())),
            last_sync_error: legacy_status
                .and_then(|status| status.last_sync_error.clone())
                .or_else(|| bound_account.and_then(|account| account.last_sync_error.clone())),
        });
    }
    let start_at = Local
        .from_local_datetime(&today.and_hms_opt(0, 0, 0).expect("midnight should be valid"))
        .earliest()
        .expect("local midnight should resolve")
        .timestamp();
    let end_at = start_at.saturating_add(ChronoDuration::days(1).num_seconds());
    let api_keys_by_id = storage
        .list_api_keys()
        .map_err(|err| format!("list platform keys failed: {err}"))?
        .into_iter()
        .map(|key| (key.id.clone(), key))
        .collect::<HashMap<_, _>>();
    let platform_key_items = storage
        .summarize_request_log_upstream_actual_cost_by_key(start_at, end_at)
        .map_err(|err| format!("summarize platform key actual cost failed: {err}"))?
        .into_iter()
        .map(|item| {
            let key = api_keys_by_id.get(item.key_id.as_str());
            AggregateApiPlatformKeyUsageDailySummary {
                key_id: item.key_id,
                key_name: key.and_then(|key| key.name.clone()),
                group_name: key.and_then(|key| key.group_name.clone()),
                actual_cost: item.actual_cost,
                request_count: item.request_count,
            }
        })
        .collect::<Vec<_>>();
    let mapped_platform_key_actual_cost = platform_key_items
        .iter()
        .map(|item| item.actual_cost)
        .sum();
    Ok(AggregateApiUsageSummaryResult {
        usage_date,
        total_actual_cost,
        mapped_platform_key_actual_cost,
        items,
        platform_key_items,
    })
}

pub(crate) fn sync_all_aggregate_api_usage() -> Result<AggregateApiUsageSummaryResult, String> {
    let _ = crate::sub2api::sync_all_sub2api_accounts();
    sync_aggregate_api_usage(true)
}

fn sync_aggregate_api_usage(
    full_sync: bool,
) -> Result<AggregateApiUsageSummaryResult, String> {
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let configured_ids = storage
        .list_aggregate_api_usage_sync_statuses()
        .map_err(|err| format!("list Sub2API usage sync status failed: {err}"))?
        .into_iter()
        .map(|item| item.aggregate_api_id)
        .collect::<std::collections::HashSet<_>>();
    let apis = storage
        .list_aggregate_apis()
        .map_err(|err| format!("list aggregate APIs failed: {err}"))?;
    for api in apis.into_iter().filter(|api| {
        configured_ids.contains(api.id.as_str()) || api.sub2api_account_id.is_some()
    }) {
        if let Err(error) = sync_one_aggregate_api_usage(&storage, &api, full_sync) {
            log::warn!(
                "event=sub2api_usage_sync_failed aggregate_api_id={} err={}",
                api.id,
                error
            );
        }
    }
    drop(storage);
    read_aggregate_api_usage_summary()
}

pub(crate) fn ensure_aggregate_api_usage_polling() {
    SUB2API_USAGE_POLLING_STARTED.get_or_init(|| {
        let _ = thread::Builder::new()
            .name("sub2api-usage-polling".to_string())
            .spawn(|| {
                let mut last_full_sync: Option<Instant> = None;
                loop {
                    let full_sync_due = last_full_sync
                        .map(|at| at.elapsed() >= SUB2API_FULL_SYNC_INTERVAL)
                        .unwrap_or(true);
                    if full_sync_due {
                        last_full_sync = Some(Instant::now());
                        let _ = crate::sub2api::sync_all_sub2api_accounts();
                    }
                    // 中文注释：每分钟都做逐条追平回填（带翻页与退避）；账号汇总与每日用量随 10 分钟整轮执行。
                    if let Err(error) = sync_aggregate_api_usage(full_sync_due) {
                        log::warn!("event=sub2api_usage_polling_failed err={}", error);
                    }
                    thread::sleep(SUB2API_USAGE_POLL_INTERVAL);
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::{
        find_api_key_id, is_success_payload, normalize_token_expires_at, persist_daily_usage,
        sub2api_origin_from_url, sync_usage_pages, SUB2API_USAGE_IDLE_PAGE_LIMIT,
        SUB2API_USAGE_MAX_PAGES,
    };
    use codexmanager_core::storage::{now_ts, RequestLog, Storage};
    use std::sync::mpsc;
    use std::time::Duration;
    use tiny_http::{Response, Server, StatusCode as TinyStatusCode};

    fn unique_temp_db_path() -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("codexmanager-usage-sync-{nanos}.db"))
    }

    /// 已回填成本的记录数；与本地种子总数相减即缺口，避免在 storage 层保留只给测试用的查询。
    fn count_backfilled(storage: &Storage, _api_id: &str) -> i64 {
        storage
            .summarize_request_log_upstream_actual_cost_by_key(0, now_ts() + 60)
            .expect("summarize")
            .iter()
            .filter(|item| item.key_id == "gk_usage")
            .map(|item| item.request_count)
            .sum()
    }

    fn seed_request_logs(storage: &Storage, api_id: &str, count: usize) {
        let created_at = now_ts();
        for index in 0..count {
            storage
                .insert_request_log(&RequestLog {
                    trace_id: Some(format!("trc-{index:05}")),
                    aggregate_api_id: Some(api_id.to_string()),
                    key_id: Some("gk_usage".to_string()),
                    request_path: "/v1/responses".to_string(),
                    method: "POST".to_string(),
                    created_at,
                    ..Default::default()
                })
                .expect("insert request log");
        }
    }

    /// 起一个 mock 面板：按给定规则返回用量页，用完即退出。
    fn spawn_usage_server<F>(handle_request: F) -> (String, std::thread::JoinHandle<()>)
    where
        F: Fn(&tiny_http::Request) -> (u16, String) + Send + 'static,
    {
        let server = Server::http("127.0.0.1:0").expect("start mock usage server");
        let addr = format!("http://{}", server.server_addr());
        let join = std::thread::spawn(move || {
            // 中文注释：等待窗口要覆盖退避重试间隔，否则 429 重试时 server 已退出。
            for _ in 0..SUB2API_USAGE_MAX_PAGES {
                let Ok(Some(request)) = server.recv_timeout(Duration::from_secs(3)) else {
                    break;
                };
                let (status, body) = handle_request(&request);
                let response = Response::from_string(body).with_status_code(TinyStatusCode(status));
                let _ = request.respond(response);
            }
        });
        (addr, join)
    }

    fn sync_usage_pages_result(
        storage: &Storage,
        origin: &str,
        api_id: &str,
    ) -> Result<super::UsageSyncOutcome, String> {
        let client = crate::gateway::fresh_upstream_client_with_timeout(Duration::from_secs(5));
        let mut auth_token = "token".to_string();
        let mut refresh_token = None;
        let mut token_expires_at = None;
        sync_usage_pages(
            storage,
            &client,
            origin,
            api_id,
            super::UsageTokenOwner::AggregateApi(api_id),
            &mut auth_token,
            &mut refresh_token,
            &mut token_expires_at,
            "2026-01-01",
            "2026-12-31",
            None,
            None,
        )
    }

    fn run_sync(storage: &Storage, origin: &str, api_id: &str) -> super::UsageSyncOutcome {
        sync_usage_pages_result(storage, origin, api_id).expect("sync usage pages")
    }

    #[test]
    fn usage_origin_drops_upstream_v1_path() {
        assert_eq!(
            sub2api_origin_from_url("https://sub2api.example:8443/v1").expect("origin"),
            "https://sub2api.example:8443"
        );
    }

    /// 复现报告中的核心故障：上游静默截断 page_size（只回 3 条且带 total），
    /// 旧逻辑因 item_count < PAGE_SIZE 永远停在第 1 页，只能补到最新 3 条。
    #[test]
    fn usage_sync_keeps_paging_when_upstream_truncates_page_size() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);

        let storage = Storage::open(&db_path).expect("open storage");
        storage.init().expect("init schema");
        let api_id = "agg-truncate";
        let total_records = 12usize;
        seed_request_logs(&storage, api_id, total_records);

        let (origin, join) = spawn_usage_server(move |request| {
            let url = request.url().to_string();
            let page = url
                .split("page=")
                .nth(1)
                .and_then(|rest| rest.split('&').next())
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(1);
            // 中文注释：上游把 page_size 截断成 3 条/页，但 total 仍是全量。
            let page_size = 3usize;
            let start = (page - 1) * page_size;
            let items = (start..(start + page_size).min(total_records))
                .map(|index| {
                    serde_json::json!({
                        "request_id": format!("trc-{index:05}"),
                        "actual_cost": 0.5,
                        "total_cost": 1.0,
                    })
                })
                .collect::<Vec<_>>();
            (
                200,
                serde_json::json!({
                    "code": 0,
                    "data": { "items": items, "total": total_records }
                })
                .to_string(),
            )
        });

        let outcome = run_sync(&storage, origin.as_str(), api_id);
        join.join().expect("join mock server");

        // 中文注释：12 条记录全部回填，缺口为 0。
        let pending = total_records as i64 - count_backfilled(&storage, api_id);
        assert_eq!(pending, 0, "all records should be backfilled");
        assert_eq!(outcome.newly_filled, total_records);

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    /// 复现 429 静默失败：首请求被限流后应退避重试并最终补齐，而不是整轮放弃。
    #[test]
    fn usage_sync_retries_after_rate_limit_and_still_backfills() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);

        let storage = Storage::open(&db_path).expect("open storage");
        storage.init().expect("init schema");
        let api_id = "agg-429";
        let total_records = 4usize;
        seed_request_logs(&storage, api_id, total_records);

        let (tx, rx) = mpsc::channel();
        let (origin, join) = spawn_usage_server(move |request| {
            let url = request.url().to_string();
            let page = url
                .split("page=")
                .nth(1)
                .and_then(|rest| rest.split('&').next())
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(1);
            let _ = tx.send(page);
            if page == 1 {
                // 中文注释：第 1 页首次访问返回 429，重试应能成功。
                static FIRST: std::sync::OnceLock<std::sync::Mutex<bool>> =
                    std::sync::OnceLock::new();
                let flag = FIRST.get_or_init(|| std::sync::Mutex::new(true));
                let mut guard = flag.lock().expect("lock");
                if *guard {
                    *guard = false;
                    return (429, r#"{"code":429,"message":"rate limited"}"#.to_string());
                }
            }
            let items = (0..total_records)
                .map(|index| {
                    serde_json::json!({
                        "request_id": format!("trc-{index:05}"),
                        "actual_cost": 0.25,
                    })
                })
                .collect::<Vec<_>>();
            (
                200,
                serde_json::json!({ "code": 0, "data": { "items": items, "total": total_records } })
                    .to_string(),
            )
        });

        let outcome = run_sync(&storage, origin.as_str(), api_id);
        join.join().expect("join mock server");

        let attempts = rx.try_iter().collect::<Vec<_>>();
        assert!(
            attempts.len() >= 2,
            "page 1 should be retried after 429, saw {attempts:?}"
        );
        assert_eq!(outcome.newly_filled, total_records);
        let pending = total_records as i64 - count_backfilled(&storage, api_id);
        assert_eq!(pending, 0);

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    /// 追平终止条件：已同步过的区域再次翻到时必须停下，不能无限翻页。
    #[test]
    fn usage_sync_stops_once_it_reaches_already_synced_records() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);

        let storage = Storage::open(&db_path).expect("open storage");
        storage.init().expect("init schema");
        let api_id = "agg-repeat";
        let total_records = 6usize;
        seed_request_logs(&storage, api_id, total_records);

        // 中文注释：上游每次都返回全量且无 total，第 2 轮起不会再补上新成本，应及时停止。
        let (origin, join) = spawn_usage_server(move |_request| {
            let items = (0..total_records)
                .map(|index| {
                    serde_json::json!({
                        "request_id": format!("trc-{index:05}"),
                        "actual_cost": 0.1,
                    })
                })
                .collect::<Vec<_>>();
            (200, serde_json::json!({ "code": 0, "data": { "items": items } }).to_string())
        });

        let first = run_sync(&storage, origin.as_str(), api_id);
        assert_eq!(first.newly_filled, total_records);
        let second = run_sync(&storage, origin.as_str(), api_id);
        join.join().expect("join mock server");

        // 中文注释：第二轮没有新成本可补，缺口为 0 时必须停下，而不是把 MAX_PAGES 翻满。
        assert_eq!(second.newly_filled, 0);
        assert!(
            second.pages <= SUB2API_USAGE_IDLE_PAGE_LIMIT,
            "should stop once the local gap is closed, paged {} times",
            second.pages
        );
        let pending = total_records as i64 - count_backfilled(&storage, api_id);
        assert_eq!(pending, 0);

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    /// 确定性失败（4xx）不能退避重试，否则只会白白占用上游 Heavy 限流配额。
    #[test]
    fn usage_sync_does_not_retry_deterministic_client_errors() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);

        let storage = Storage::open(&db_path).expect("open storage");
        storage.init().expect("init schema");
        let api_id = "agg-403";
        seed_request_logs(&storage, api_id, 2);

        let (tx, rx) = mpsc::channel();
        let (origin, join) = spawn_usage_server(move |_request| {
            let _ = tx.send(());
            (403, r#"{"code":403,"message":"forbidden"}"#.to_string())
        });

        let result = sync_usage_pages_result(&storage, origin.as_str(), api_id);
        join.join().expect("join mock server");

        assert!(result.is_err(), "403 should surface as an error");
        let attempts = rx.try_iter().count();
        assert_eq!(attempts, 1, "403 must not be retried, saw {attempts} attempts");

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn api_key_id_resolves_from_plaintext_key() {
        let payload = serde_json::json!({
            "code": 0,
            "data": {
                "items": [
                    { "id": 100, "key": "sk_other" },
                    { "id": 101, "key": "sk_target" }
                ],
                "total": 2
            }
        });
        assert_eq!(find_api_key_id(&payload, "sk_target"), Some(101));
        assert_eq!(find_api_key_id(&payload, "sk_missing"), None);
    }

    #[test]
    fn token_expiry_accepts_milliseconds() {
        assert_eq!(normalize_token_expires_at(Some(1_700_000_000_000)), Some(1_700_000_000));
    }

    #[test]
    fn code_zero_is_success_but_other_codes_are_not() {
        assert!(is_success_payload(&serde_json::json!({ "code": 0 })));
        assert!(!is_success_payload(&serde_json::json!({ "code": 401 })));
    }

    #[test]
    fn daily_usage_prefers_dashboard_today_fields() {
        use codexmanager_core::storage::{AggregateApi, Storage};

        let storage = Storage::open_in_memory().expect("open in memory");
        storage.init().expect("init schema");
        storage
            .insert_aggregate_api(&AggregateApi {
                id: "agg-dashboard".to_string(),
                provider_type: "codex".to_string(),
                supported_models: Vec::new(),
                model_mapping: Default::default(),
                supplier_name: None,
                sort: 0,
                url: "https://sub2api.example".to_string(),
                auth_type: "apikey".to_string(),
                auth_params_json: None,
                request_compression: None,
                action: None,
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
            })
            .expect("insert supplier");
        let payload = serde_json::json!({
            "code": 0,
            "data": {
                "total_cost": 102773.12,
                "total_actual_cost": 12677.57,
                "today_cost": 210.86,
                "today_actual_cost": 18.77,
                "today_requests": 1314
            }
        });
        persist_daily_usage(&storage, "agg-dashboard", &payload, "2026-09-15")
            .expect("persist daily usage");
        let row = storage
            .find_aggregate_api_daily_usage("agg-dashboard", "2026-09-15")
            .expect("read daily usage")
            .expect("daily usage row");
        assert!((row.actual_cost - 18.77).abs() < f64::EPSILON);
        assert_eq!(row.total_cost, Some(210.86));
        assert_eq!(row.request_count, Some(1314));
    }
}
