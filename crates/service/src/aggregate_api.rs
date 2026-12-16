use codexmanager_core::rpc::types::{
    AggregateApiCreateResult, AggregateApiModelCatalogResult, AggregateApiSecretResult,
    AggregateApiSummary, AggregateApiTestResult,
};
use codexmanager_core::storage::{
    normalize_allowed_api_key_ids, normalize_supported_models, now_ts, AggregateApi,
    AggregateModelMapping,
};
use reqwest::header::{HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::Read;
use std::time::Instant;

use crate::app_settings::{
    current_gateway_aggregate_api_test_model, current_gateway_claude_user_agent_version,
};
#[cfg(test)]
use crate::app_settings::{current_gateway_image_model_list, current_gateway_video_model_list};
use crate::apikey::usage_stats::local_day_bounds_ts;
use crate::apikey_profile::normalize_upstream_base_url;
use crate::gateway::{self, ModelType};
use crate::storage_helpers::{generate_aggregate_api_id, open_storage};

pub(crate) const AGGREGATE_API_PROVIDER_CODEX: &str = "codex";
pub(crate) const AGGREGATE_API_PROVIDER_CLAUDE: &str = "claude";
pub(crate) const AGGREGATE_API_AUTH_APIKEY: &str = "apikey";
pub(crate) const AGGREGATE_API_AUTH_USERPASS: &str = "userpass";
pub(crate) const AGGREGATE_API_STATUS_ACTIVE: &str = "active";
pub(crate) const AGGREGATE_API_STATUS_DISABLED: &str = "disabled";
pub(crate) const AGGREGATE_API_REQUEST_COMPRESSION_OFF: &str = "off";
pub(crate) const AGGREGATE_API_REQUEST_COMPRESSION_GZIP: &str = "gzip";
pub(crate) const AGGREGATE_API_REQUEST_COMPRESSION_ZSTD: &str = "zstd";
const AGGREGATE_API_CLAUDE_TEST_MODEL: &str = "claude-haiku-4-5-20251001";
const AGGREGATE_API_TEST_TIMEOUT_SECS: u64 = 30;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct UserPassSecret {
    username: String,
    password: String,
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

/// 归一化多密钥列表：去空白、去空项、按原顺序去重；`keys` 为空时回退到单个 `key`。
fn normalize_api_keys(keys: Option<Vec<String>>, key: Option<String>) -> Vec<String> {
    let source = keys
        .filter(|values| values.iter().any(|value| !value.trim().is_empty()))
        .or_else(|| key.map(|value| vec![value]))
        .unwrap_or_default();
    let mut normalized: Vec<String> = Vec::new();
    for value in source {
        let trimmed = value.trim();
        if trimmed.is_empty() || normalized.iter().any(|existing| existing == trimmed) {
            continue;
        }
        normalized.push(trimmed.to_string());
    }
    normalized
}

/// 函数 `normalize_supplier_name`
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
fn normalize_supplier_name(value: Option<String>) -> Result<String, String> {
    let normalized = value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "supplier name is required".to_string())?;
    Ok(normalized)
}

/// 函数 `normalize_sort`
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
fn normalize_sort(value: Option<i64>) -> i64 {
    value.unwrap_or(0)
}

fn normalize_auth_type(value: Option<String>) -> Result<String, String> {
    match value {
        Some(raw) => {
            let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
            match normalized.as_str() {
                "apikey" | "api_key" | "key" => Ok(AGGREGATE_API_AUTH_APIKEY.to_string()),
                "userpass"
                | "username_password"
                | "account_password"
                | "basic"
                | "http_basic" => Ok(AGGREGATE_API_AUTH_USERPASS.to_string()),
                other => Err(format!("unsupported aggregate api auth type: {other}")),
            }
        }
        None => Ok(AGGREGATE_API_AUTH_APIKEY.to_string()),
    }
}

fn normalize_request_compression(value: Option<String>) -> Result<String, String> {
    match value {
        Some(raw) => {
            let normalized = raw.trim().to_ascii_lowercase();
            match normalized.as_str() {
                "" | "off" | "none" | "disabled" => {
                    Ok(AGGREGATE_API_REQUEST_COMPRESSION_OFF.to_string())
                }
                "gzip" => Ok(AGGREGATE_API_REQUEST_COMPRESSION_GZIP.to_string()),
                "zstd" => Ok(AGGREGATE_API_REQUEST_COMPRESSION_ZSTD.to_string()),
                other => Err(format!("unsupported aggregate api request compression: {other}")),
            }
        }
        None => Ok(AGGREGATE_API_REQUEST_COMPRESSION_OFF.to_string()),
    }
}

/// 模型映射条目为「上游模型ID -> 对外模型名」，所有比较严格区分大小写；
/// 空值/完全同名映射直接丢弃，允许同一上游模型映射到多个对外名（对外名必须唯一），
/// `showOriginal` 控制是否在模型列表同时显示原始上游ID。
fn normalize_model_mapping(
    value: Option<serde_json::Value>,
) -> Result<Vec<AggregateModelMapping>, String> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(Vec::new());
    };
    let entries = if value.is_array() {
        serde_json::from_value::<Vec<AggregateModelMapping>>(value)
            .map_err(|_| "invalid modelMapping entries".to_string())?
    } else if let Some(object) = value.as_object() {
        // 兼容旧版 {"上游ID": "对外名"} 对象格式。
        let mut entries = Vec::with_capacity(object.len());
        for (upstream, exposed) in object {
            let exposed = exposed
                .as_str()
                .ok_or_else(|| "modelMapping values must be strings".to_string())?;
            entries.push(AggregateModelMapping {
                upstream: upstream.clone(),
                exposed: exposed.to_string(),
                show_original: false,
            });
        }
        entries
    } else {
        return Err("modelMapping must be an array".to_string());
    };
    let mut mapping: Vec<AggregateModelMapping> = Vec::new();
    for entry in entries {
        let upstream = entry.upstream.trim().to_string();
        let exposed = entry.exposed.trim().to_string();
        if upstream.is_empty() || exposed.is_empty() {
            continue;
        }
        if upstream == exposed {
            continue;
        }
        // 一个上游模型可映射多个对外名，但对外名不能重复（否则改写无法确定上游ID）。
        if mapping.iter().any(|existing| existing.exposed == exposed) {
            continue;
        }
        mapping.push(AggregateModelMapping {
            upstream,
            exposed,
            show_original: entry.show_original,
        });
    }
    Ok(mapping)
}

fn normalize_action(value: Option<String>) -> Result<Option<String>, String> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let normalized = trimmed.to_string();
    let lower = normalized.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Err("aggregate api action must be a path, not a full url".to_string());
    }
    if normalized.contains("://") {
        return Err("aggregate api action is invalid".to_string());
    }
    let with_slash = if normalized.starts_with('/') {
        normalized
    } else {
        format!("/{normalized}")
    };
    Ok(Some(with_slash))
}

fn normalize_auth_params_json(
    auth_type: &str,
    enabled: Option<bool>,
    auth_params: Option<serde_json::Value>,
) -> Result<Option<String>, String> {
    match enabled {
        None => Ok(None),
        Some(false) => Ok(Some(String::new())),
        Some(true) => {
            let value = auth_params.ok_or_else(|| "authParams is required".to_string())?;
            let obj = value
                .as_object()
                .ok_or_else(|| "authParams must be a JSON object".to_string())?;
            if obj.is_empty() {
                return Err("authParams must not be empty".to_string());
            }
            if auth_type == AGGREGATE_API_AUTH_APIKEY {
                let parsed: ApiKeyAuthParams = serde_json::from_value(value.clone())
                    .map_err(|_| "authParams is invalid".to_string())?;
                let location = parsed.location.trim().to_ascii_lowercase();
                if location != "header" && location != "query" {
                    return Err("authParams.location must be header or query".to_string());
                }
                if parsed.name.trim().is_empty() {
                    return Err("authParams.name is required".to_string());
                }
                if location == "header" {
                    let format = parsed
                        .header_value_format
                        .as_deref()
                        .unwrap_or("bearer")
                        .trim()
                        .to_ascii_lowercase();
                    if format != "bearer" && format != "raw" {
                        return Err(
                            "authParams.headerValueFormat must be bearer or raw".to_string()
                        );
                    }
                }
            } else if auth_type == AGGREGATE_API_AUTH_USERPASS {
                let parsed: UserPassAuthParams = serde_json::from_value(value.clone())
                    .map_err(|_| "authParams is invalid".to_string())?;
                let mode = parsed.mode.trim().to_ascii_lowercase();
                match mode.as_str() {
                    "basic" => {}
                    "headerpair" | "querypair" => {
                        if parsed
                            .username_name
                            .as_deref()
                            .map(str::trim)
                            .unwrap_or("")
                            .is_empty()
                        {
                            return Err("authParams.usernameName is required".to_string());
                        }
                        if parsed
                            .password_name
                            .as_deref()
                            .map(str::trim)
                            .unwrap_or("")
                            .is_empty()
                        {
                            return Err("authParams.passwordName is required".to_string());
                        }
                    }
                    _ => {
                        return Err(
                            "authParams.mode must be basic, headerPair, or queryPair".to_string()
                        );
                    }
                }
            }
            serde_json::to_string(&value).map(Some).map_err(|_| {
                "authParams must be a valid JSON object".to_string()
            })
        }
    }
}

fn normalize_action_override(
    enabled: Option<bool>,
    action: Option<String>,
) -> Result<Option<Option<String>>, String> {
    match enabled {
        None => Ok(None),
        Some(false) => Ok(Some(None)),
        Some(true) => normalize_action(action).map(|value| Some(Some(value.unwrap_or_default()))),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use codexmanager_core::storage::{AggregateApi, AggregateModelMapping, Storage};
    use tiny_http::{Header, Response, Server, StatusCode};

    use super::{
        action_path_or_default, aggregate_api_today_cache_usage,
        backfill_empty_aggregate_api_models, build_codex_probe_body,
        normalize_action_override, normalize_active_time_range, normalize_model_mapping,
        probe_accept_header, probe_claude_endpoint, probe_codex_endpoint,
        probe_default_path_for_model_type, probe_model_for_aggregate_api, probe_model_for_type,
        refresh_aggregate_api_model_catalog,
    };
    use crate::gateway::ModelType;
    use serde_json::json;

    fn unique_temp_db_path() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("codexmanager-aggregate-api-test-{unique}.db"))
    }

    fn aggregate_api_with_action(action: Option<&str>) -> AggregateApi {
        AggregateApi {
            id: "agg-test".to_string(),
            provider_type: "claude".to_string(),
            supported_models: vec![],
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
    fn action_override_disabled_stays_none() {
        let _guard = crate::test_env_guard();
        let value =
            normalize_action_override(Some(false), Some("/v1/messages".to_string())).unwrap();
        assert_eq!(value, Some(None));
    }

    #[test]
    fn model_mapping_normalization_handles_entries_and_case_sensitive_duplicates() {
        let mapping = normalize_model_mapping(Some(json!([
            { "upstream": " deepseek41flash1017 ", "exposed": " deepseek-flash ", "showOriginal": true },
            { "upstream": "CaseOnly", "exposed": "caseonly" },
            { "upstream": "same", "exposed": "same" },
            { "upstream": "  ", "exposed": "skipped" },
            { "upstream": "dup-upstream", "exposed": "deepseek-flash" },
            { "upstream": "deepseek41flash1017", "exposed": "deepseek-chat" }
        ])))
        .expect("normalize mapping");
        assert_eq!(
            mapping,
            vec![
                AggregateModelMapping {
                    upstream: "deepseek41flash1017".to_string(),
                    exposed: "deepseek-flash".to_string(),
                    show_original: true,
                },
                // 仅大小写不同的映射合法，必须保留
                AggregateModelMapping {
                    upstream: "CaseOnly".to_string(),
                    exposed: "caseonly".to_string(),
                    show_original: false,
                },
                // 同一上游模型映射到第二个对外名（1 对多）必须保留
                AggregateModelMapping {
                    upstream: "deepseek41flash1017".to_string(),
                    exposed: "deepseek-chat".to_string(),
                    show_original: false,
                },
            ]
        );

        // 兼容旧版对象格式
        let legacy = normalize_model_mapping(Some(json!({
            " glm-4.6 ": " glm ",
        })))
        .expect("normalize legacy mapping");
        assert_eq!(
            legacy,
            vec![AggregateModelMapping {
                upstream: "glm-4.6".to_string(),
                exposed: "glm".to_string(),
                show_original: false,
            }]
        );

        assert!(normalize_model_mapping(Some(json!("not-an-object"))).is_err());
        assert!(normalize_model_mapping(Some(serde_json::Value::Null))
            .expect("null mapping")
            .is_empty());
    }

    #[test]
    fn active_time_range_requires_complete_pair_in_hh_mm() {
        let _guard = crate::test_env_guard();
        assert_eq!(
            normalize_active_time_range(Some("23:00".to_string()), Some("7:30".to_string()))
                .unwrap(),
            (Some("23:00".to_string()), Some("07:30".to_string()))
        );
        assert_eq!(
            normalize_active_time_range(Some("  ".to_string()), Some(String::new())).unwrap(),
            (None, None)
        );
        assert_eq!(normalize_active_time_range(None, None).unwrap(), (None, None));
        assert!(normalize_active_time_range(Some("23:00".to_string()), None).is_err());
        assert!(normalize_active_time_range(None, Some("07:30".to_string())).is_err());
        assert!(
            normalize_active_time_range(Some("24:00".to_string()), Some("07:30".to_string()))
                .is_err()
        );
        assert!(
            normalize_active_time_range(Some("23:60".to_string()), Some("07:30".to_string()))
                .is_err()
        );
        assert!(
            normalize_active_time_range(Some("23:00".to_string()), Some("23:00".to_string()))
                .is_err()
        );
    }

    #[test]
    fn cache_usage_adds_cached_tokens_for_claude_input_total() {
        let _guard = crate::test_env_guard();

        let (input_tokens, hit_rate) = aggregate_api_today_cache_usage("claude", 300, 1200);
        assert_eq!(input_tokens, 1500);
        assert_eq!(hit_rate, Some(0.8));

        let (input_tokens, hit_rate) = aggregate_api_today_cache_usage("codex", 1500, 1200);
        assert_eq!(input_tokens, 1500);
        assert_eq!(hit_rate, Some(0.8));

        let (input_tokens, hit_rate) = aggregate_api_today_cache_usage("codex", 0, 0);
        assert_eq!(input_tokens, 0);
        assert_eq!(hit_rate, None);
    }

    #[test]
    fn aggregate_api_model_catalog_refresh_returns_normalized_models_without_overwriting_selection() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);

        let server = Server::http("127.0.0.1:0").expect("start mock catalog server");
        let addr = format!("http://{}", server.server_addr());
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let request = server
                .recv_timeout(Duration::from_secs(3))
                .expect("receive catalog request")
                .expect("catalog request present");
            let authorization = request
                .headers()
                .iter()
                .find(|header| header.field.equiv("authorization"))
                .map(|header| header.value.as_str().to_string());
            tx.send((request.method().as_str().to_string(), request.url().to_string(), authorization))
                .expect("record catalog request");
            request
                .respond(Response::from_string(
                    r#"{"data":[{"id":" gpt-image2 "},{"id":"GPT-IMAGE2"},{"id":"gpt-5.6-terra"}]}"#,
                ))
                .expect("respond catalog request");
        });

        {
            let storage = Storage::open(&db_path).expect("open storage");
            storage.init().expect("init storage");
            let mut api = aggregate_api_with_action(None);
            api.id = "agg-catalog-refresh".to_string();
            api.url = addr;
            api.supported_models = vec!["manual-model".to_string()];
            storage.insert_aggregate_api(&api).expect("insert supplier");
            storage
                .upsert_aggregate_api_secret(&api.id, "catalog-secret")
                .expect("store supplier secret");
        }

        let result = refresh_aggregate_api_model_catalog("agg-catalog-refresh")
            .expect("refresh catalog");
        assert_eq!(
            result.models,
            vec!["gpt-image2", "GPT-IMAGE2", "gpt-5.6-terra"]
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2))
                .expect("catalog request"),
            (
                "GET".to_string(),
                "/v1/models".to_string(),
                Some("Bearer catalog-secret".to_string()),
            )
        );
        handle.join().expect("join catalog server");

        let stored = Storage::open(&db_path)
            .expect("reopen storage")
            .find_aggregate_api_by_id("agg-catalog-refresh")
            .expect("load supplier")
            .expect("supplier exists");
        assert_eq!(stored.supported_models, vec!["manual-model"]);

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn aggregate_api_empty_model_backfill_persists_catalog() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);

        let server = Server::http("127.0.0.1:0").expect("start mock backfill server");
        let addr = format!("http://{}", server.server_addr());
        let handle = thread::spawn(move || {
            let request = server
                .recv_timeout(Duration::from_secs(3))
                .expect("receive backfill request")
                .expect("backfill request present");
            assert_eq!(request.method().as_str(), "GET");
            assert_eq!(request.url(), "/v1/models");
            request
                .respond(Response::from_string(r#"{"data":[{"id":"gpt-image2"},{"id":"sora-2"}]}"#))
                .expect("respond backfill request");
        });

        {
            let storage = Storage::open(&db_path).expect("open storage");
            storage.init().expect("init storage");
            let mut api = aggregate_api_with_action(None);
            api.id = "agg-catalog-backfill".to_string();
            api.url = addr;
            api.status = "active".to_string();
            api.supported_models.clear();
            storage.insert_aggregate_api(&api).expect("insert supplier");
            storage
                .upsert_aggregate_api_secret(&api.id, "catalog-secret")
                .expect("store supplier secret");
        }

        backfill_empty_aggregate_api_models().expect("backfill empty supplier models");
        handle.join().expect("join backfill server");

        let stored = Storage::open(&db_path)
            .expect("reopen storage")
            .find_aggregate_api_by_id("agg-catalog-backfill")
            .expect("load backfilled supplier")
            .expect("backfilled supplier exists");
        assert_eq!(stored.supported_models, vec!["gpt-image2", "sora-2"]);

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn probe_model_for_aggregate_api_uses_supported_image_model_and_rejects_empty_lists() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);
        crate::app_settings::set_gateway_model_lists(
            "gpt-image2\nsecond-image-model",
            "sora-2\nsecond-video-model",
        )
        .expect("save model lists");

        assert_eq!(
            probe_model_for_type(ModelType::Image).expect("image model"),
            "gpt-image2"
        );
        assert_eq!(
            probe_model_for_type(ModelType::Video).expect("video model"),
            "sora-2"
        );
        let mut api = aggregate_api_with_action(None);
        api.supported_models = vec!["gpt-image2".to_string()];
        assert_eq!(
            probe_model_for_aggregate_api(&api).expect("selected image model"),
            (ModelType::Image, "gpt-image2".to_string())
        );

        crate::app_settings::set_gateway_model_lists("", "").expect("clear model lists");
        assert_eq!(
            probe_model_for_type(ModelType::Image).expect_err("image list should be required"),
            "未配置生图模型，无法测试生图供应商"
        );
        assert_eq!(
            probe_model_for_type(ModelType::Video).expect_err("video list should be required"),
            "未配置视频模型，无法测试视频供应商"
        );

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn probe_model_for_aggregate_api_falls_back_to_supported_model() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);
        crate::app_settings::set_gateway_aggregate_api_test_model("gpt-5.6-terra")
            .expect("save aggregate api test model");

        let mut api = aggregate_api_with_action(None);
        api.supported_models = vec!["gpt-5.4".to_string()];
        assert_eq!(
            probe_model_for_aggregate_api(&api).expect("supported fallback model"),
            (ModelType::Text, "gpt-5.4".to_string())
        );

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn probe_model_for_aggregate_api_prefers_configured_model_when_supported() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);
        crate::app_settings::set_gateway_aggregate_api_test_model("gpt-5.6-terra")
            .expect("save aggregate api test model");

        let mut api = aggregate_api_with_action(None);
        api.supported_models = vec!["gpt-5.4".to_string(), "gpt-5.6-terra".to_string()];
        assert_eq!(
            probe_model_for_aggregate_api(&api).expect("configured supported model"),
            (ModelType::Text, "gpt-5.6-terra".to_string())
        );

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn image_and_video_probes_use_generation_request_payloads() {
        let image_body = build_codex_probe_body(
            ModelType::Image,
            "gpt-image2",
            "/v1/images/generations",
        );
        assert_eq!(image_body.get("model").and_then(|value| value.as_str()), Some("gpt-image2"));
        assert_eq!(image_body.get("prompt").and_then(|value| value.as_str()), Some("hi"));
        assert_eq!(image_body.get("n").and_then(|value| value.as_i64()), Some(1));
        assert!(image_body.get("input").is_none());
        assert_eq!(
            probe_accept_header(ModelType::Image, "/v1/images/generations"),
            "application/json"
        );

        let video_body = build_codex_probe_body(ModelType::Video, "sora-2", "/v1/videos");
        assert_eq!(video_body.get("model").and_then(|value| value.as_str()), Some("sora-2"));
        assert_eq!(video_body.get("prompt").and_then(|value| value.as_str()), Some("hi"));
        assert!(video_body.get("stream").is_none());
        assert!(video_body.get("input").is_none());
        assert_eq!(probe_accept_header(ModelType::Video, "/v1/videos"), "application/json");

        let responses_body = build_codex_probe_body(ModelType::Image, "gpt-image2", "/v1/responses");
        assert!(responses_body.get("input").is_some());
        assert!(responses_body.get("prompt").is_none());
        assert_eq!(
            probe_accept_header(ModelType::Image, "/v1/responses"),
            "text/event-stream"
        );
    }

    #[test]
    fn image_and_video_probes_default_to_generation_endpoints() {
        assert_eq!(
            probe_default_path_for_model_type(ModelType::Image),
            "/v1/images/generations"
        );
        assert_eq!(probe_default_path_for_model_type(ModelType::Video), "/v1/videos");
        assert_eq!(
            probe_default_path_for_model_type(ModelType::Text),
            "/v1/chat/completions"
        );
    }

    #[test]
    fn action_override_enabled_and_empty_preserves_empty_string() {
        let _guard = crate::test_env_guard();
        let value = normalize_action_override(Some(true), Some("   ".to_string())).unwrap();
        assert_eq!(value, Some(Some(String::new())));
    }

    #[test]
    fn empty_action_uses_default_path() {
        let _guard = crate::test_env_guard();
        let api = aggregate_api_with_action(Some(""));
        let path = action_path_or_default(&api, "/v1/messages?beta=true");
        assert_eq!(path, "/v1/messages?beta=true");
    }

    #[test]
    fn codex_probe_uses_action_chat_completions_path_for_real_request() {
        let _guard = crate::test_env_guard();
        let server = Server::http("127.0.0.1:0").expect("start mock aggregate api server");
        let addr = format!("http://{}", server.server_addr());
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let mut request = server
                .recv_timeout(Duration::from_secs(3))
                .expect("receive request")
                .expect("request present");
            let path = request.url().to_string();
            let mut body = String::new();
            request
                .as_reader()
                .read_to_string(&mut body)
                .expect("read request body");
            tx.send((path, body)).expect("record request");
            let response = Response::from_string(
                r#"{"id":"chatcmpl-test","choices":[{"message":{"role":"assistant","content":"ok"}}]}"#,
            )
            .with_status_code(StatusCode(200))
            .with_header(
                Header::from_bytes("Content-Type", "application/json")
                    .expect("content-type header"),
            );
            request.respond(response).expect("respond request");
        });

        let mut api = aggregate_api_with_action(Some("/v1/chat/completions"));
        api.provider_type = "codex".to_string();
        api.url = addr;
        let client = reqwest::blocking::Client::new();

        let status = probe_codex_endpoint(&client, &api, "test-secret").expect("probe success");
        let (path, body) = rx.recv_timeout(Duration::from_secs(3)).expect("recorded request");

        handle.join().expect("join server");

        assert_eq!(status, 200);
        assert_eq!(path, "/v1/chat/completions");
        let payload: serde_json::Value = serde_json::from_str(body.as_str()).expect("json body");
        assert_eq!(
            payload.get("model").and_then(|value| value.as_str()),
            Some("gpt-5.6-terra")
        );
        assert_eq!(
            payload
                .get("messages")
                .and_then(|value| value.as_array())
                .and_then(|items| items.first())
                .and_then(|item| item.get("role"))
                .and_then(|value| value.as_str()),
            Some("user")
        );
        assert_eq!(
            payload
                .get("messages")
                .and_then(|value| value.as_array())
                .and_then(|items| items.first())
                .and_then(|item| item.get("content"))
                .and_then(|value| value.as_str()),
            Some("hi")
        );
    }

    #[test]
    fn codex_probe_uses_configured_default_model() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);
        crate::app_settings::set_gateway_aggregate_api_test_model("gpt-5.4")
            .expect("save aggregate api test model");

        let server = Server::http("127.0.0.1:0").expect("start mock aggregate api server");
        let addr = format!("http://{}", server.server_addr());
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let mut request = server
                .recv_timeout(Duration::from_secs(3))
                .expect("receive request")
                .expect("request present");
            let path = request.url().to_string();
            let mut body = String::new();
            request
                .as_reader()
                .read_to_string(&mut body)
                .expect("read request body");
            tx.send((path, body)).expect("record request");
            let response = Response::from_string(
                r#"{"id":"chatcmpl-test","choices":[{"message":{"role":"assistant","content":"ok"}}]}"#,
            )
            .with_status_code(StatusCode(200))
            .with_header(
                Header::from_bytes("Content-Type", "application/json")
                    .expect("content-type header"),
            );
            request.respond(response).expect("respond request");
        });

        let mut api = aggregate_api_with_action(Some("/v1/chat/completions"));
        api.provider_type = "codex".to_string();
        api.url = addr;
        let client = reqwest::blocking::Client::new();

        let status = probe_codex_endpoint(&client, &api, "test-secret").expect("probe success");
        let (path, body) = rx.recv_timeout(Duration::from_secs(3)).expect("recorded request");

        handle.join().expect("join server");

        assert_eq!(status, 200);
        assert_eq!(path, "/v1/chat/completions");
        let payload: serde_json::Value = serde_json::from_str(body.as_str()).expect("json body");
        assert_eq!(
            payload.get("model").and_then(|value| value.as_str()),
            Some("gpt-5.4")
        );

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn claude_probe_uses_configured_user_agent_version() {
        let _guard = crate::test_env_guard();
        let db_path = unique_temp_db_path();
        let previous_db_path = std::env::var("CODEXMANAGER_DB_PATH").ok();
        std::env::set_var("CODEXMANAGER_DB_PATH", &db_path);
        assert_eq!(
            crate::app_settings::current_gateway_claude_user_agent_version(),
            "2.1.258"
        );
        crate::app_settings::set_gateway_claude_user_agent_version("2.1.259")
            .expect("save Claude user agent version");

        let server = Server::http("127.0.0.1:0").expect("start mock aggregate api server");
        let addr = format!("http://{}", server.server_addr());
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let request = server
                .recv_timeout(Duration::from_secs(3))
                .expect("receive request")
                .expect("request present");
            let user_agent = request
                .headers()
                .iter()
                .find(|header| header.field.equiv("user-agent"))
                .map(|header| header.value.as_str().to_string());
            tx.send(user_agent).expect("record user agent");
            request
                .respond(Response::from_string(r#"{"content":[{"type":"text","text":"ok"}]}"#))
                .expect("respond request");
        });

        let mut api = aggregate_api_with_action(None);
        api.url = addr;
        let client = reqwest::blocking::Client::new();

        let status = probe_claude_endpoint(&client, &api, "test-secret").expect("probe success");
        let user_agent = rx
            .recv_timeout(Duration::from_secs(3))
            .expect("recorded user agent");

        handle.join().expect("join server");

        assert_eq!(status, 200);
        assert_eq!(
            user_agent.as_deref(),
            Some("claude-cli/2.1.259 (external, cli)")
        );

        if let Some(value) = previous_db_path {
            std::env::set_var("CODEXMANAGER_DB_PATH", value);
        } else {
            std::env::remove_var("CODEXMANAGER_DB_PATH");
        }
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn codex_probe_surfaces_upstream_error_message() {
        let _guard = crate::test_env_guard();
        let server = Server::http("127.0.0.1:0").expect("start mock aggregate api server");
        let addr = format!("http://{}", server.server_addr());
        let handle = thread::spawn(move || {
            let request = server
                .recv_timeout(Duration::from_secs(3))
                .expect("receive request")
                .expect("request present");
            let response = Response::from_string(
                r#"{"error":{"message":"invalid_api_key from upstream"}}"#,
            )
            .with_status_code(StatusCode(403))
            .with_header(
                Header::from_bytes("Content-Type", "application/json")
                    .expect("content-type header"),
            );
            request.respond(response).expect("respond request");
        });

        let mut api = aggregate_api_with_action(Some("/v1/chat/completions"));
        api.provider_type = "codex".to_string();
        api.url = addr;
        let client = reqwest::blocking::Client::new();

        let error = probe_codex_endpoint(&client, &api, "test-secret").expect_err("probe failure");

        handle.join().expect("join server");

        assert!(error.contains("http_status=403"), "error = {error}");
        assert!(
            error.contains("invalid_api_key from upstream"),
            "error = {error}"
        );
    }

    #[test]
    fn codex_probe_uses_configured_text_model_without_retry() {
        let _guard = crate::test_env_guard();
        let server = Server::http("127.0.0.1:0").expect("start mock aggregate api server");
        let addr = format!("http://{}", server.server_addr());
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let mut request = server
                .recv_timeout(Duration::from_secs(3))
                .expect("receive request")
                .expect("request present");
            let path = request.url().to_string();
            let mut body = String::new();
            request
                .as_reader()
                .read_to_string(&mut body)
                .expect("read request body");
            request
                .respond(
                    Response::from_string(
                        r#"{"error":{"message":"Service temporarily unavailable","type":"api_error"}}"#,
                    )
                    .with_status_code(StatusCode(503))
                    .with_header(
                        Header::from_bytes("Content-Type", "application/json")
                            .expect("content-type header"),
                    ),
                )
                .expect("respond request");
            let retried = server
                .recv_timeout(Duration::from_millis(250))
                .expect("wait for unexpected retry")
                .is_some();
            tx.send((path, body, retried)).expect("record request");
        });

        let mut api = aggregate_api_with_action(None);
        api.provider_type = "codex".to_string();
        api.url = addr;
        api.supported_models = vec!["stored-model".to_string()];
        let client = reqwest::blocking::Client::new();

        let error = probe_codex_endpoint(&client, &api, "test-secret").expect_err("probe failure");
        let (path, body, retried) = rx.recv_timeout(Duration::from_secs(3)).expect("recorded request");

        handle.join().expect("join server");

        assert!(error.contains("http_status=503"), "error = {error}");
        assert_eq!(path, "/v1/chat/completions");
        assert!(!retried, "the probe must not request /v1/models or retry another model");
        let payload: serde_json::Value =
            serde_json::from_str(body.as_str()).expect("json body");
        assert_eq!(
            payload.get("model").and_then(|value| value.as_str()),
            Some("gpt-5.6-terra")
        );
    }
}

fn serialize_userpass_secret(username: &str, password: &str) -> Result<String, String> {
    let secret = UserPassSecret {
        username: username.trim().to_string(),
        password: password.trim().to_string(),
    };
    serde_json::to_string(&secret).map_err(|_| "invalid username/password".to_string())
}

fn parse_time_of_day(value: &str) -> Option<(u32, u32)> {
    let (hour, minute) = value.split_once(':')?;
    if hour.is_empty() || minute.is_empty() || hour.len() > 2 || minute.len() > 2 {
        return None;
    }
    let hour = hour.parse::<u32>().ok()?;
    let minute = minute.parse::<u32>().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some((hour, minute))
}

fn normalize_active_time_value(
    value: Option<String>,
    field: &str,
) -> Result<Option<String>, String> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let (hour, minute) =
        parse_time_of_day(trimmed).ok_or_else(|| format!("{field} must use HH:MM format"))?;
    Ok(Some(format!("{hour:02}:{minute:02}")))
}

/// 解析可用时间段为当天分钟数；未配置或格式不合法时返回 None（视为不限制）。
pub(crate) fn active_time_window_minutes(
    start: Option<&str>,
    end: Option<&str>,
) -> Option<(u32, u32)> {
    let (start_hour, start_minute) = parse_time_of_day(start?.trim())?;
    let (end_hour, end_minute) = parse_time_of_day(end?.trim())?;
    Some((
        start_hour * 60 + start_minute,
        end_hour * 60 + end_minute,
    ))
}

/// 可用时间段按本机时区解析；只填一个端点视为无效。
fn normalize_active_time_range(
    start: Option<String>,
    end: Option<String>,
) -> Result<(Option<String>, Option<String>), String> {
    let start = normalize_active_time_value(start, "activeTimeStart")?;
    let end = normalize_active_time_value(end, "activeTimeEnd")?;
    match (start.as_deref(), end.as_deref()) {
        (Some(_), None) | (None, Some(_)) => Err(
            "activeTimeStart and activeTimeEnd must be provided together".to_string(),
        ),
        (Some(start), Some(end)) if start == end => {
            Err("activeTimeStart and activeTimeEnd must differ".to_string())
        }
        _ => Ok((start, end)),
    }
}

fn action_path_or_default(api: &AggregateApi, default: &str) -> String {
    match api.action.as_deref().map(str::trim) {
        Some("") => default.to_string(),
        Some(value) => {
            if value.starts_with('/') {
                value.to_string()
            } else {
                format!("/{value}")
            }
        }
        None => default.to_string(),
    }
}

fn with_query_param(url: &str, name: &str, value: &str) -> String {
    let mut parsed = match reqwest::Url::parse(url) {
        Ok(value) => value,
        Err(_) => return url.to_string(),
    };
    let existing = parsed.query_pairs().into_owned().collect::<Vec<_>>();
    parsed.set_query(None);
    {
        let mut query = parsed.query_pairs_mut();
        for (key, val) in existing {
            if key == name {
                continue;
            }
            query.append_pair(key.as_str(), val.as_str());
        }
        query.append_pair(name, value);
    }
    parsed.to_string()
}

fn apply_probe_auth(
    mut builder: reqwest::blocking::RequestBuilder,
    mut url: String,
    api: &AggregateApi,
    secret: &str,
) -> Result<(reqwest::blocking::RequestBuilder, String), String> {
    let auth_type = normalize_auth_type(Some(api.auth_type.clone()))?;
    let auth_params = api
        .auth_params_json
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());

    if auth_type == AGGREGATE_API_AUTH_USERPASS {
        let parsed: UserPassSecret = serde_json::from_str(secret.trim())
            .map_err(|_| "invalid aggregate api secret".to_string())?;
        if let Some(raw) = auth_params {
            let params: UserPassAuthParams = serde_json::from_str(raw)
                .map_err(|_| "invalid authParams".to_string())?;
            let mode = params.mode.trim().to_ascii_lowercase();
            if mode == "headerpair" {
                let username_name = params
                    .username_name
                    .as_deref()
                    .unwrap_or("username")
                    .trim();
                let password_name = params
                    .password_name
                    .as_deref()
                    .unwrap_or("password")
                    .trim();
                builder = builder
                    .header(username_name, parsed.username.as_str())
                    .header(password_name, parsed.password.as_str());
                return Ok((builder, url));
            }
            if mode == "querypair" {
                let username_name = params
                    .username_name
                    .as_deref()
                    .unwrap_or("username")
                    .trim();
                let password_name = params
                    .password_name
                    .as_deref()
                    .unwrap_or("password")
                    .trim();
                url = with_query_param(url.as_str(), username_name, parsed.username.as_str());
                url = with_query_param(url.as_str(), password_name, parsed.password.as_str());
                return Ok((builder, url));
            }
        }
        builder = builder.basic_auth(parsed.username, Some(parsed.password));
        return Ok((builder, url));
    }

    if let Some(raw) = auth_params {
        let params: ApiKeyAuthParams =
            serde_json::from_str(raw).map_err(|_| "invalid authParams".to_string())?;
        let location = params.location.trim().to_ascii_lowercase();
        if location == "query" {
            url = with_query_param(url.as_str(), params.name.trim(), secret.trim());
            return Ok((builder, url));
        }
        let value_format = params
            .header_value_format
            .as_deref()
            .unwrap_or("bearer")
            .trim()
            .to_ascii_lowercase();
        let header_value = if value_format == "raw" {
            secret.trim().to_string()
        } else {
            format!("Bearer {}", secret.trim())
        };
        builder = builder.header(params.name.trim(), header_value);
        return Ok((builder, url));
    }

    let auth_value = format!("Bearer {}", secret.trim());
    builder = builder
        .header(
            HeaderName::from_static("authorization"),
            HeaderValue::from_str(auth_value.as_str())
                .map_err(|_| "invalid aggregate api key".to_string())?,
        )
        .header("x-api-key", secret.trim())
        .header("api-key", secret.trim());
    Ok((builder, url))
}

/// 函数 `normalize_provider_type`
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
fn normalize_provider_type(value: Option<String>) -> Result<String, String> {
    match value {
        Some(raw) => {
            let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
            match normalized.as_str() {
                "codex" | "openai" | "openai_compat" | "gpt" | "gemini" | "gemini_native" => {
                    Ok(AGGREGATE_API_PROVIDER_CODEX.to_string())
                }
                "claude" | "anthropic" | "anthropic_native" | "claude_code" => {
                    Ok(AGGREGATE_API_PROVIDER_CLAUDE.to_string())
                }
                other => Err(format!("unsupported aggregate api provider type: {other}")),
            }
        }
        None => Ok(AGGREGATE_API_PROVIDER_CODEX.to_string()),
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

/// 函数 `provider_default_url`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - provider_type: 参数 provider_type
///
/// # 返回
/// 返回函数执行结果
fn provider_default_url(provider_type: &str) -> &'static str {
    match provider_type {
        AGGREGATE_API_PROVIDER_CLAUDE => "https://api.anthropic.com/v1",
        _ => "https://api.openai.com/v1",
    }
}

/// 函数 `normalize_probe_url`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - base_url: 参数 base_url
/// - suffix: 参数 suffix
///
/// # 返回
/// 返回函数执行结果
fn normalize_probe_url(base_url: &str, suffix: &str) -> String {
    let base = base_url.trim();
    let trimmed_suffix = suffix.trim();
    if trimmed_suffix.is_empty() {
        return base.trim_end_matches('/').to_string();
    }

    let mut url = match reqwest::Url::parse(base) {
        Ok(value) => value,
        Err(_) => return format!("{}{}", base.trim_end_matches('/'), trimmed_suffix),
    };
    let (path_part, query_part) = trimmed_suffix
        .split_once('?')
        .map_or((trimmed_suffix, None), |(path, query)| (path, Some(query)));
    let suffix = path_part.trim_start_matches('/');
    let base_path = url.path().trim_end_matches('/').to_string();
    let combined_path = if base_path.is_empty() || base_path == "/" {
        format!("/{}", suffix)
    } else if suffix.is_empty() {
        base_path
    } else {
        format!("{base_path}/{suffix}")
    };
    url.set_path(combined_path.as_str());
    url.set_query(query_part);
    url.to_string()
}

/// 函数 `read_first_chunk`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - response: 参数 response
///
/// # 返回
/// 返回函数执行结果
fn read_first_chunk(mut response: reqwest::blocking::Response) -> Result<(), String> {
    let mut buf = [0u8; 16];
    let read = response.read(&mut buf).map_err(|err| err.to_string())?;
    if read > 0 {
        Ok(())
    } else {
        Err("No response data received".to_string())
    }
}

fn format_probe_request_error(error: &reqwest::Error, url: &str) -> String {
    let error_text = error.to_string().to_ascii_lowercase();
    if error.is_timeout()
        || error_text.contains("timed out")
        || error_text.contains("timeout")
        || error_text.contains("deadline has elapsed")
    {
        return format!(
            "请求超过 {} 秒超时（{}）",
            AGGREGATE_API_TEST_TIMEOUT_SECS, url
        );
    }
    format!("请求失败（{}）：{}", url, error)
}

fn format_probe_response_error(error: String, url: &str) -> String {
    let normalized = error.to_ascii_lowercase();
    if normalized.contains("timed out")
        || normalized.contains("timeout")
        || normalized.contains("deadline has elapsed")
    {
        return format!(
            "请求超过 {} 秒超时（{}）",
            AGGREGATE_API_TEST_TIMEOUT_SECS, url
        );
    }
    format!("响应读取失败（{}）：{}", url, error)
}

fn normalize_probe_error_text(value: &str) -> Option<String> {
    let normalized = value
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return None;
    }
    let truncated = if trimmed.chars().count() > 320 {
        format!("{}...", trimmed.chars().take(320).collect::<String>())
    } else {
        trimmed.to_string()
    };
    Some(truncated)
}

fn extract_probe_json_error_message(value: &serde_json::Value) -> Option<String> {
    let candidates = [
        value.get("message").and_then(|item| item.as_str()),
        value.get("detail").and_then(|item| item.as_str()),
        value.get("msg").and_then(|item| item.as_str()),
        value.get("error")
            .and_then(|item| item.get("message"))
            .and_then(|item| item.as_str()),
        value.get("error")
            .and_then(|item| item.get("detail"))
            .and_then(|item| item.as_str()),
        value.get("error")
            .and_then(|item| item.get("msg"))
            .and_then(|item| item.as_str()),
        value.get("errors")
            .and_then(|item| item.as_array())
            .and_then(|items| items.first())
            .and_then(|item| item.get("message"))
            .and_then(|item| item.as_str()),
        value.get("error").and_then(|item| item.as_str()),
    ];

    for candidate in candidates {
        if let Some(message) = candidate.and_then(normalize_probe_error_text) {
            return Some(message);
        }
    }
    None
}

fn format_probe_http_error(
    response: reqwest::blocking::Response,
    prefix: &str,
    status_code: i64,
) -> String {
    let body = match response.bytes() {
        Ok(bytes) => bytes,
        Err(_) => return format!("{prefix} http_status={status_code}"),
    };
    if body.is_empty() {
        return format!("{prefix} http_status={status_code}");
    }

    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(body.as_ref()) {
        if let Some(message) = extract_probe_json_error_message(&value) {
            return format!("{prefix} http_status={status_code}; upstream={message}");
        }
    }

    let raw = String::from_utf8_lossy(body.as_ref());
    if let Some(message) = normalize_probe_error_text(raw.as_ref()) {
        return format!("{prefix} http_status={status_code}; upstream={message}");
    }

    format!("{prefix} http_status={status_code}")
}

fn parse_codex_models_response(value: &serde_json::Value) -> Vec<String> {
    let models = value
        .get("data")
        .and_then(|item| item.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("id").and_then(|id| id.as_str()))
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    normalize_supported_models(models.as_slice())
}

/// 函数 `build_claude_probe_body`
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
fn build_claude_probe_body() -> serde_json::Value {
    json!({
        "model": AGGREGATE_API_CLAUDE_TEST_MODEL,
        "max_tokens": 1,
        "messages": [{
            "role": "user",
            "content": "Who are you?"
        }],
        "stream": true
    })
}

/// 函数 `build_codex_probe_body`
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
fn build_codex_probe_body(
    model_type: ModelType,
    model: &str,
    probe_path: &str,
) -> serde_json::Value {
    let normalized_path = probe_path.to_ascii_lowercase();
    if normalized_path.contains("chat/completions") {
        return json!({
            "model": model,
            "messages": [{"role":"user","content":"hi"}],
            "stream": false
        });
    }
    if normalized_path.contains("responses") {
        return json!({
            "model": model,
            "input": [{
                "role": "user",
                "content": [{
                    "type": "text",
                    "text": "hi"
                }]
            }],
            "stream": false
        });
    }

    match model_type {
        ModelType::Image => json!({
            "model": model,
            "prompt": "hi",
            "n": 1
        }),
        ModelType::Video => json!({
            "model": model,
            "prompt": "hi"
        }),
        ModelType::Text => json!({
            "model": model,
            "input": [{
                "role": "user",
                "content": [{
                    "type": "text",
                    "text": "hi"
                }]
            }],
            "stream": false
        }),
    }
}

fn probe_default_path_for_model_type(model_type: ModelType) -> &'static str {
    match model_type {
        ModelType::Text => "/v1/chat/completions",
        ModelType::Image => "/v1/images/generations",
        ModelType::Video => "/v1/videos",
    }
}

fn probe_accept_header(model_type: ModelType, probe_path: &str) -> &'static str {
    if model_type == ModelType::Text || probe_path.to_ascii_lowercase().contains("responses") {
        "text/event-stream"
    } else {
        "application/json"
    }
}

/// 函数 `probe_codex_only_for_provider`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - provider_type: 参数 provider_type
///
/// # 返回
/// 返回函数执行结果
fn probe_codex_only_for_provider(provider_type: &str) -> bool {
    provider_type != AGGREGATE_API_PROVIDER_CLAUDE
}

/// 函数 `add_codex_probe_headers`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - builder: 参数 builder
/// - secret: 参数 secret
///
/// # 返回
/// 返回函数执行结果
fn add_codex_probe_headers(
    builder: reqwest::blocking::RequestBuilder,
) -> Result<reqwest::blocking::RequestBuilder, String> {
    Ok(builder
        .header("accept", "application/json")
        .header("user-agent", gateway::current_codex_user_agent())
        .header("originator", gateway::current_wire_originator())
        .header("accept-encoding", "identity"))
}

fn probe_codex_models_endpoint(
    client: &reqwest::blocking::Client,
    api: &AggregateApi,
    secret: &str,
) -> Result<Vec<String>, String> {
    let url = normalize_probe_url(api.url.as_str(), "/v1/models");
    let builder = client.get(url.as_str());
    let (builder, updated_url) = apply_probe_auth(builder, url.clone(), api, secret)?;
    let builder = if updated_url != url {
        let rebuilt = client.get(updated_url.as_str());
        let (rebuilt, _) = apply_probe_auth(rebuilt, updated_url, api, secret)?;
        rebuilt
    } else {
        builder
    };
    let response = add_codex_probe_headers(builder)?
        .send()
        .map_err(|err| err.to_string())?;

    let status_code = response.status().as_u16() as i64;
    if !response.status().is_success() {
        return Err(format_probe_http_error(response, "codex models probe", status_code));
    }
    let payload = response
        .json::<serde_json::Value>()
        .map_err(|err| err.to_string())?;
    let models = parse_codex_models_response(&payload);
    if models.is_empty() {
        return Err("codex models probe returned empty model list".to_string());
    }
    Ok(models)
}

/// 函数 `probe_codex_models_endpoint`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - client: 参数 client
/// - base_url: 参数 base_url
/// - secret: 参数 secret
///
/// # 返回
/// 返回函数执行结果
/// 函数 `probe_codex_responses_endpoint`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - client: 参数 client
/// - base_url: 参数 base_url
/// - secret: 参数 secret
///
/// # 返回
/// 返回函数执行结果
fn probe_codex_real_endpoint(
    client: &reqwest::blocking::Client,
    api: &AggregateApi,
    secret: &str,
    model_type: ModelType,
    model: &str,
) -> Result<i64, String> {
    let default_path = probe_default_path_for_model_type(model_type);
    let probe_path = action_path_or_default(api, default_path);
    let url = normalize_probe_url(api.url.as_str(), probe_path.as_str());
    let builder = client.post(url.as_str());
    let (builder, updated_url) = apply_probe_auth(builder, url.clone(), api, secret)?;
    let builder = if updated_url != url {
        let rebuilt = client.post(updated_url.as_str());
        let (rebuilt, _) = apply_probe_auth(rebuilt, updated_url, api, secret)?;
        rebuilt
    } else {
        builder
    };
    let request_body = build_codex_probe_body(model_type, model, probe_path.as_str());
    let response = add_codex_probe_headers(builder)?
        .header("content-type", "application/json")
        .header("accept", probe_accept_header(model_type, probe_path.as_str()))
        .json(&request_body)
        .send()
        .map_err(|err| format_probe_request_error(&err, url.as_str()))?;

    let status_code = response.status().as_u16() as i64;
    if !response.status().is_success() {
        return Err(format_probe_http_error(response, "codex probe", status_code));
    }
    read_first_chunk(response)
        .map_err(|err| format_probe_response_error(err, url.as_str()))?;
    Ok(status_code)
}

/// 函数 `probe_codex_endpoint`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - client: 参数 client
/// - base_url: 参数 base_url
/// - secret: 参数 secret
///
/// # 返回
/// 返回函数执行结果
#[cfg(test)]
fn probe_codex_endpoint(
    client: &reqwest::blocking::Client,
    api: &AggregateApi,
    secret: &str,
) -> Result<i64, String> {
    let (model_type, model) = probe_model_for_aggregate_api(api)?;
    probe_codex_real_endpoint(client, api, secret, model_type, model.as_str())
}

fn probe_model_for_aggregate_api(api: &AggregateApi) -> Result<(ModelType, String), String> {
    let configured_model = current_gateway_aggregate_api_test_model();
    if let Some(stored_model) = api
        .supported_models
        .iter()
        .find(|model| model.as_str() == configured_model.as_str())
        .cloned()
    {
        return Ok((
            gateway::classify_model_for_gateway_settings(Some(stored_model.as_str())),
            stored_model,
        ));
    }
    if let Some(stored_model) = api.supported_models.first().cloned() {
        return Ok((
            gateway::classify_model_for_gateway_settings(Some(stored_model.as_str())),
            stored_model,
        ));
    }
    Ok((
        gateway::classify_model_for_gateway_settings(Some(configured_model.as_str())),
        configured_model,
    ))
}

#[cfg(test)]
fn probe_model_for_type(model_type: ModelType) -> Result<String, String> {
    match model_type {
        ModelType::Text => Ok(current_gateway_aggregate_api_test_model()),
        ModelType::Image => current_gateway_image_model_list()
            .into_iter()
            .next()
            .ok_or_else(|| "未配置生图模型，无法测试生图供应商".to_string()),
        ModelType::Video => current_gateway_video_model_list()
            .into_iter()
            .next()
            .ok_or_else(|| "未配置视频模型，无法测试视频供应商".to_string()),
    }
}

/// 函数 `probe_claude_endpoint`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - client: 参数 client
/// - base_url: 参数 base_url
/// - secret: 参数 secret
///
/// # 返回
/// 返回函数执行结果
fn probe_claude_endpoint(
    client: &reqwest::blocking::Client,
    api: &AggregateApi,
    secret: &str,
) -> Result<i64, String> {
    let probe_path = action_path_or_default(api, "/v1/messages?beta=true");
    let url = normalize_probe_url(api.url.as_str(), probe_path.as_str());
    let builder = client.post(url.as_str());
    let (builder, updated_url) = apply_probe_auth(builder, url.clone(), api, secret)?;
    let builder = if updated_url != url {
        let rebuilt = client.post(updated_url.as_str());
        let (rebuilt, _) = apply_probe_auth(rebuilt, updated_url, api, secret)?;
        rebuilt
    } else {
        builder
    };
    let response = builder
        .header("anthropic-version", "2023-06-01")
        .header(
            "anthropic-beta",
            "claude-code-20250219,interleaved-thinking-2025-05-14",
        )
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .header("accept-encoding", "identity")
        .header(
            "user-agent",
            format!(
                "claude-cli/{} (external, cli)",
                current_gateway_claude_user_agent_version()
            ),
        )
        .header("x-app", "cli")
        .json(&build_claude_probe_body())
        .send()
        .map_err(|err| format_probe_request_error(&err, url.as_str()))?;

    let status_code = response.status().as_u16() as i64;
    if !response.status().is_success() {
        return Err(format_probe_http_error(response, "claude probe", status_code));
    }
    read_first_chunk(response)
        .map_err(|err| format_probe_response_error(err, url.as_str()))?;
    Ok(status_code)
}

/// Anthropic 风格上游（claude 类型）的 input_tokens 不含缓存词元，输入总量需补上缓存部分。
fn aggregate_api_today_cache_usage(
    provider_type: &str,
    raw_input_tokens: i64,
    cached_input_tokens: i64,
) -> (i64, Option<f64>) {
    let cached_input_tokens = cached_input_tokens.max(0);
    let input_tokens = if provider_type.eq_ignore_ascii_case(AGGREGATE_API_PROVIDER_CLAUDE) {
        raw_input_tokens.saturating_add(cached_input_tokens)
    } else {
        raw_input_tokens
    };
    let hit_rate = if input_tokens > 0 {
        Some(cached_input_tokens as f64 / input_tokens as f64)
    } else {
        None
    };
    (input_tokens, hit_rate)
}

/// 函数 `list_aggregate_apis`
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
pub(crate) fn list_aggregate_apis() -> Result<Vec<AggregateApiSummary>, String> {
    let storage = open_storage().ok_or_else(|| "open storage failed".to_string())?;
    let items = storage
        .list_aggregate_apis()
        .map_err(|err| format!("list aggregate apis failed: {err}"))?;
    let usage_status_by_api_id = storage
        .list_aggregate_api_usage_sync_statuses()
        .map_err(|err| format!("list aggregate api usage sync status failed: {err}"))?
        .into_iter()
        .map(|status| (status.aggregate_api_id.clone(), status))
        .collect::<std::collections::HashMap<_, _>>();
    let (start_ts, end_ts) = local_day_bounds_ts()?;
    let today_token_usage_by_api_id = storage
        .summarize_request_token_stats_by_aggregate_api(start_ts, end_ts)
        .map_err(|err| format!("summarize aggregate api token stats failed: {err}"))?
        .into_iter()
        .map(|usage| (usage.aggregate_api_id.clone(), usage))
        .collect::<std::collections::HashMap<_, _>>();
    Ok(items
        .into_iter()
        .map(|item| {
            let usage_status = usage_status_by_api_id.get(item.id.as_str());
            let today_token_usage = today_token_usage_by_api_id.get(item.id.as_str());
            let raw_input_tokens = today_token_usage.map(|usage| usage.input_tokens).unwrap_or(0);
            let today_cached_input_tokens = today_token_usage
                .map(|usage| usage.cached_input_tokens)
                .unwrap_or(0);
            let (today_input_tokens, today_cache_hit_rate) = aggregate_api_today_cache_usage(
                item.provider_type.as_str(),
                raw_input_tokens,
                today_cached_input_tokens,
            );
            AggregateApiSummary {
            id: item.id,
            provider_type: item.provider_type,
            supported_models: item.supported_models,
            model_mapping: item.model_mapping,
            supplier_name: item.supplier_name,
            sort: item.sort,
            url: item.url,
            auth_type: item.auth_type,
            auth_params: item
                .auth_params_json
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok()),
            request_compression: item.request_compression,
            action: item.action,
            status: item.status,
            created_at: item.created_at,
            updated_at: item.updated_at,
            last_test_at: item.last_test_at,
            last_test_status: item.last_test_status,
            last_test_error: item.last_test_error,
            usage_sync_configured: usage_status.is_some_and(|status| status.configured),
            usage_last_sync_at: usage_status.and_then(|status| status.last_sync_at),
            usage_last_sync_status: usage_status.and_then(|status| status.last_sync_status.clone()),
            usage_last_sync_error: usage_status.and_then(|status| status.last_sync_error.clone()),
            sub2api_account_id: item.sub2api_account_id,
            today_input_tokens,
            today_cached_input_tokens,
            today_cache_hit_rate,
            active_time_start: item.active_time_start,
            active_time_end: item.active_time_end,
            allowed_api_key_ids: item.allowed_api_key_ids,
        }
        })
        .collect())
}

/// 函数 `create_aggregate_api`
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
pub(crate) fn create_aggregate_api(
    url: Option<String>,
    key: Option<String>,
    provider_type: Option<String>,
    supported_models: Option<Vec<String>>,
    supplier_name: Option<String>,
    sort: Option<i64>,
    auth_type: Option<String>,
    auth_custom_enabled: Option<bool>,
    auth_params: Option<serde_json::Value>,
    action_custom_enabled: Option<bool>,
    action: Option<String>,
    username: Option<String>,
    password: Option<String>,
    sub2api_account_id: Option<String>,
    active_time_start: Option<String>,
    active_time_end: Option<String>,
    request_compression: Option<String>,
    model_mapping: Option<serde_json::Value>,
    keys: Option<Vec<String>>,
    allowed_api_key_ids: Option<Vec<String>>,
) -> Result<AggregateApiCreateResult, String> {
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let normalized_provider_type = normalize_provider_type(provider_type)?;
    let (active_time_start, active_time_end) =
        normalize_active_time_range(active_time_start, active_time_end)?;
    let normalized_allowed_api_key_ids = normalize_allowed_api_key_ids(
        allowed_api_key_ids.unwrap_or_default().as_slice(),
    );
    let normalized_request_compression = normalize_request_compression(request_compression)?;
    let normalized_model_mapping = normalize_model_mapping(model_mapping)?;
    let normalized_supported_models = normalize_supported_models(
        supported_models.unwrap_or_default().as_slice(),
    );
    let normalized_supplier_name = normalize_supplier_name(supplier_name)?;
    let normalized_sort = normalize_sort(sort);
    let normalized_url = normalize_upstream_base_url(url)?
        .unwrap_or_else(|| provider_default_url(normalized_provider_type.as_str()).to_string());
    let normalized_auth_type = normalize_auth_type(auth_type)?;
    let normalized_auth_params_json =
        normalize_auth_params_json(normalized_auth_type.as_str(), auth_custom_enabled, auth_params)?;
    let normalized_action = normalize_action_override(action_custom_enabled, action)?.unwrap_or(None);
    let normalized_secrets = if normalized_auth_type == AGGREGATE_API_AUTH_APIKEY {
        let keys = normalize_api_keys(keys, key);
        if keys.is_empty() {
            return Err("key is required".to_string());
        }
        keys
    } else {
        let username = username
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| "username is required".to_string())?;
        let password = password
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| "password is required".to_string())?;
        vec![serialize_userpass_secret(username, password)?]
    };
    let id = generate_aggregate_api_id();
    let normalized_sub2api_account_id = sub2api_account_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(account_id) = normalized_sub2api_account_id {
        if storage
            .find_sub2api_account_by_id(account_id)
            .map_err(|err| err.to_string())?
            .is_none()
        {
            return Err("Sub2API 账号不存在".to_string());
        }
    }
    let created_at = now_ts();
    let record = AggregateApi {
        id: id.clone(),
        provider_type: normalized_provider_type,
        supported_models: normalized_supported_models,
        model_mapping: normalized_model_mapping,
        supplier_name: Some(normalized_supplier_name),
        sort: normalized_sort,
        url: normalized_url,
        auth_type: normalized_auth_type,
        auth_params_json: normalized_auth_params_json
            .map(|value| if value.is_empty() { None } else { Some(value) })
            .unwrap_or(None),
        request_compression: Some(normalized_request_compression),
        action: normalized_action,
        status: AGGREGATE_API_STATUS_ACTIVE.to_string(),
        created_at,
        updated_at: created_at,
        last_test_at: None,
        last_test_status: None,
        last_test_error: None,
        sub2api_account_id: normalized_sub2api_account_id.map(str::to_string),
        active_time_start,
        active_time_end,
        allowed_api_key_ids: normalized_allowed_api_key_ids,
    };
    storage
        .insert_aggregate_api(&record)
        .map_err(|err| err.to_string())?;
    if let Err(err) = storage.replace_aggregate_api_secrets(&id, normalized_secrets.as_slice()) {
        let _ = storage.delete_aggregate_api(&id);
        return Err(format!("persist aggregate api secret failed: {err}"));
    }
    if record.supported_models.is_empty() {
        schedule_empty_aggregate_api_models_backfill();
    }
    Ok(AggregateApiCreateResult {
        id,
        key: if record.auth_type == AGGREGATE_API_AUTH_APIKEY {
            normalized_secrets.join("\n")
        } else {
            String::new()
        },
    })
}

/// 函数 `update_aggregate_api`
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
pub(crate) fn update_aggregate_api(
    api_id: &str,
    url: Option<String>,
    key: Option<String>,
    provider_type: Option<String>,
    supported_models: Option<Vec<String>>,
    supplier_name: Option<String>,
    sort: Option<i64>,
    auth_type: Option<String>,
    auth_custom_enabled: Option<bool>,
    auth_params: Option<serde_json::Value>,
    action_custom_enabled: Option<bool>,
    action: Option<String>,
    username: Option<String>,
    password: Option<String>,
    sub2api_account_id: Option<String>,
    active_time_start: Option<String>,
    active_time_end: Option<String>,
    request_compression: Option<String>,
    model_mapping: Option<serde_json::Value>,
    keys: Option<Vec<String>>,
    allowed_api_key_ids: Option<Vec<String>>,
) -> Result<(), String> {
    if api_id.is_empty() {
        return Err("aggregate api id required".to_string());
    }
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let existing = storage
        .find_aggregate_api_by_id(api_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "aggregate api not found".to_string())?;
    let existing_auth_type =
        normalize_auth_type(Some(existing.auth_type.clone())).unwrap_or_else(|_| {
            AGGREGATE_API_AUTH_APIKEY.to_string()
        });
    let normalized_auth_type = match auth_type {
        Some(raw) => Some(normalize_auth_type(Some(raw))?),
        None => None,
    };
    let next_auth_type = normalized_auth_type
        .as_deref()
        .unwrap_or(existing_auth_type.as_str())
        .to_string();
    let auth_type_changed = next_auth_type != existing_auth_type;

    if let Some(next) = normalized_auth_type.as_deref() {
        storage
            .update_aggregate_api_auth_type(api_id, next)
            .map_err(|err| err.to_string())?;
    }
    if let Some(provider_type) = provider_type {
        let normalized_provider_type = normalize_provider_type(Some(provider_type))?;
        storage
            .update_aggregate_api_type(api_id, normalized_provider_type.as_str())
            .map_err(|err| err.to_string())?;
    }
    if let Some(models) = supported_models.as_ref() {
        storage
            .update_aggregate_api_supported_models(
                api_id,
                normalize_supported_models(models.as_slice()).as_slice(),
            )
            .map_err(|err| err.to_string())?;
    }
    let normalized_supplier_name = normalize_supplier_name(supplier_name)?;
    storage
        .update_aggregate_api_supplier_name(api_id, Some(normalized_supplier_name.as_str()))
        .map_err(|err| err.to_string())?;
    if sort.is_some() {
        storage
            .update_aggregate_api_sort(api_id, normalize_sort(sort))
            .map_err(|err| err.to_string())?;
    }
    if let Some(url) = url {
        let normalized_url =
            normalize_upstream_base_url(Some(url))?.ok_or_else(|| "url is required".to_string())?;
        storage
            .update_aggregate_api(api_id, normalized_url.as_str())
            .map_err(|err| err.to_string())?;
    }
    if sub2api_account_id.is_some() {
        let account_id = sub2api_account_id.as_deref().map(str::trim).filter(|v| !v.is_empty());
        if let Some(id) = account_id {
            if storage.find_sub2api_account_by_id(id).map_err(|e| e.to_string())?.is_none() { return Err("Sub2API 账号不存在".to_string()); }
        }
        storage.update_aggregate_api_sub2api_account_id(api_id, account_id).map_err(|e| e.to_string())?;
    }

    if active_time_start.is_some() || active_time_end.is_some() {
        let (start, end) = normalize_active_time_range(active_time_start, active_time_end)?;
        storage
            .update_aggregate_api_active_time(api_id, start.as_deref(), end.as_deref())
            .map_err(|err| err.to_string())?;
    }

    if request_compression.is_some() {
        let normalized = normalize_request_compression(request_compression)?;
        storage
            .update_aggregate_api_request_compression(api_id, Some(normalized.as_str()))
            .map_err(|err| err.to_string())?;
    }

    if model_mapping.is_some() {
        let normalized = normalize_model_mapping(model_mapping)?;
        storage
            .update_aggregate_api_model_mapping(api_id, &normalized)
            .map_err(|err| err.to_string())?;
    }

    if let Some(allowed_api_key_ids) = allowed_api_key_ids {
        let normalized = normalize_allowed_api_key_ids(allowed_api_key_ids.as_slice());
        storage
            .update_aggregate_api_allowed_api_key_ids(api_id, normalized.as_slice())
            .map_err(|err| err.to_string())?;
    }

    if let Some(auth_params_json) =
        normalize_auth_params_json(next_auth_type.as_str(), auth_custom_enabled, auth_params)?
    {
        let normalized = auth_params_json.trim().to_string();
        if normalized.is_empty() {
            storage
                .update_aggregate_api_auth_params_json(api_id, None)
                .map_err(|err| err.to_string())?;
        } else {
            storage
                .update_aggregate_api_auth_params_json(api_id, Some(normalized.as_str()))
                .map_err(|err| err.to_string())?;
        }
    }

    if let Some(action_override) = normalize_action_override(action_custom_enabled, action)? {
        if let Some(action) = action_override {
            let normalized = action.trim().to_string();
            storage
                .update_aggregate_api_action(api_id, Some(normalized.as_str()))
                .map_err(|err| err.to_string())?;
        } else {
            storage
                .update_aggregate_api_action(api_id, None)
                .map_err(|err| err.to_string())?;
        }
    }

    if next_auth_type == AGGREGATE_API_AUTH_APIKEY {
        let normalized_keys = normalize_api_keys(keys, key);
        if auth_type_changed && normalized_keys.is_empty() {
            return Err("key is required when switching authType to apikey".to_string());
        }
        if !normalized_keys.is_empty() {
            storage
                .replace_aggregate_api_secrets(api_id, normalized_keys.as_slice())
                .map_err(|err| err.to_string())?;
        }
    } else {
        let username = username.as_deref().map(str::trim).unwrap_or("");
        let password = password.as_deref().map(str::trim).unwrap_or("");
        let has_user = !username.is_empty();
        let has_pass = !password.is_empty();
        if (has_user && !has_pass) || (!has_user && has_pass) {
            return Err("username and password must be provided together".to_string());
        }
        if auth_type_changed && (!has_user || !has_pass) {
            return Err("username and password are required when switching authType to userpass".to_string());
        }
        if has_user && has_pass {
            let secret = serialize_userpass_secret(username, password)?;
            storage
                .replace_aggregate_api_secrets(api_id, &[secret])
                .map_err(|err| err.to_string())?;
        }
    }
    let should_backfill = supported_models
        .as_ref()
        .map(|models| normalize_supported_models(models.as_slice()).is_empty())
        .unwrap_or(existing.supported_models.is_empty());
    if should_backfill {
        schedule_empty_aggregate_api_models_backfill();
    }
    Ok(())
}

pub(crate) fn refresh_aggregate_api_model_catalog(
    api_id: &str,
) -> Result<AggregateApiModelCatalogResult, String> {
    if api_id.trim().is_empty() {
        return Err("aggregate api id required".to_string());
    }
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let api = storage
        .find_aggregate_api_by_id(api_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "aggregate api not found".to_string())?;
    let secret = storage
        .list_aggregate_api_secrets(api_id)
        .map_err(|err| err.to_string())?
        .into_iter()
        .next()
        .ok_or_else(|| "aggregate api secret not found".to_string())?;
    let models = probe_codex_models_endpoint(&gateway::fresh_upstream_client(), &api, secret.as_str())?;
    Ok(AggregateApiModelCatalogResult {
        id: api.id,
        models,
    })
}

pub(crate) fn backfill_empty_aggregate_api_models() -> Result<(), String> {
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let client = gateway::fresh_upstream_client();
    let apis = storage
        .list_aggregate_apis()
        .map_err(|err| err.to_string())?;
    for api in apis.into_iter().filter(|api| {
        api.status.eq_ignore_ascii_case(AGGREGATE_API_STATUS_ACTIVE)
            && api.supported_models.is_empty()
    }) {
        let Some(secret) = storage
            .list_aggregate_api_secrets(api.id.as_str())
            .map_err(|err| err.to_string())?
            .into_iter()
            .next()
        else {
            log::warn!("aggregate api {} has no secret for model catalog refresh", api.id);
            continue;
        };
        match probe_codex_models_endpoint(&client, &api, secret.as_str()) {
            Ok(models) => {
                storage
                    .update_aggregate_api_supported_models(api.id.as_str(), models.as_slice())
                    .map_err(|err| err.to_string())?;
            }
            Err(err) => log::warn!("aggregate api {} model catalog refresh failed: {}", api.id, err),
        }
    }
    Ok(())
}

pub(crate) fn schedule_empty_aggregate_api_models_backfill() {
    let _ = std::thread::Builder::new()
        .name("aggregate-api-model-backfill".to_string())
        .spawn(|| {
            if let Err(err) = backfill_empty_aggregate_api_models() {
                log::warn!("aggregate api model catalog backfill failed: {}", err);
            }
        });
}

pub(crate) fn disable_aggregate_api(api_id: &str) -> Result<(), String> {
    if api_id.is_empty() {
        return Err("aggregate api id required".to_string());
    }
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    storage
        .update_aggregate_api_status(api_id, AGGREGATE_API_STATUS_DISABLED)
        .map_err(|err| err.to_string())
}

pub(crate) fn enable_aggregate_api(api_id: &str) -> Result<(), String> {
    if api_id.is_empty() {
        return Err("aggregate api id required".to_string());
    }
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    storage
        .update_aggregate_api_status(api_id, AGGREGATE_API_STATUS_ACTIVE)
        .map_err(|err| err.to_string())
}

/// 函数 `delete_aggregate_api`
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
pub(crate) fn delete_aggregate_api(api_id: &str) -> Result<(), String> {
    if api_id.is_empty() {
        return Err("aggregate api id required".to_string());
    }
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    storage
        .delete_aggregate_api(api_id)
        .map_err(|err| err.to_string())
}

/// 函数 `read_aggregate_api_secret`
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
pub(crate) fn read_aggregate_api_secret(api_id: &str) -> Result<AggregateApiSecretResult, String> {
    if api_id.is_empty() {
        return Err("aggregate api id required".to_string());
    }
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let api = storage
        .find_aggregate_api_by_id(api_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "aggregate api not found".to_string())?;
    let secrets = storage
        .list_aggregate_api_secrets(api_id)
        .map_err(|err| err.to_string())?;
    if secrets.is_empty() {
        return Err("aggregate api secret not found".to_string());
    }
    let auth_type = normalize_auth_type(Some(api.auth_type))?;
    if auth_type == AGGREGATE_API_AUTH_USERPASS {
        let parsed: UserPassSecret = serde_json::from_str(secrets[0].as_str())
            .map_err(|_| "invalid aggregate api secret".to_string())?;
        return Ok(AggregateApiSecretResult {
            id: api_id.to_string(),
            key: String::new(),
            auth_type,
            username: Some(parsed.username),
            password: Some(parsed.password),
        });
    }
    Ok(AggregateApiSecretResult {
        id: api_id.to_string(),
        key: secrets.join("\n"),
        auth_type,
        username: None,
        password: None,
    })
}

/// 函数 `test_aggregate_api_connection`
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
pub(crate) fn test_aggregate_api_connection(
    api_id: &str,
) -> Result<AggregateApiTestResult, String> {
    if api_id.is_empty() {
        return Err("aggregate api id required".to_string());
    }
    let storage = open_storage().ok_or_else(|| "storage unavailable".to_string())?;
    let api = storage
        .find_aggregate_api_by_id(api_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "aggregate api not found".to_string())?;
    let secrets = storage
        .list_aggregate_api_secrets(api_id)
        .map_err(|err| err.to_string())?;
    if secrets.is_empty() {
        return Err("aggregate api secret not found".to_string());
    }
    let client = gateway::fresh_upstream_client_with_timeout(
        std::time::Duration::from_secs(AGGREGATE_API_TEST_TIMEOUT_SECS),
    );
    let started_at = Instant::now();
    let provider_type = normalize_provider_type_value(api.provider_type.as_str());
    // 多密钥依次尝试：任一密钥可用即视为连通。
    let (model, result) = if probe_codex_only_for_provider(provider_type.as_str()) {
        let (model_type, model) = probe_model_for_aggregate_api(&api)?;
        let mut result = Err("aggregate api secret not found".to_string());
        for secret in &secrets {
            match probe_codex_real_endpoint(&client, &api, secret, model_type, model.as_str()) {
                Ok(code) => {
                    result = Ok(code);
                    break;
                }
                Err(err) => result = Err(err),
            }
        }
        (model, result)
    } else {
        let mut result = Err("aggregate api secret not found".to_string());
        for secret in &secrets {
            match probe_claude_endpoint(&client, &api, secret) {
                Ok(code) => {
                    result = Ok(code);
                    break;
                }
                Err(err) => result = Err(err),
            }
        }
        (AGGREGATE_API_CLAUDE_TEST_MODEL.to_string(), result)
    };
    let (ok, status_code, last_error) = match result {
        Ok(code) => (true, Some(code), None),
        Err(err) => (false, None, Some(err)),
    };
    let error = last_error.map(|err| format!("provider={provider_type}; {err}"));

    let _ = storage.update_aggregate_api_test_result(api_id, ok, status_code, error.as_deref());
    Ok(AggregateApiTestResult {
        id: api_id.to_string(),
        ok,
        status_code,
        error,
        model: Some(model),
        tested_at: now_ts(),
        latency_ms: started_at.elapsed().as_millis() as i64,
    })
}
