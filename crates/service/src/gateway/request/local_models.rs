use codexmanager_core::rpc::types::ModelOption;
use codexmanager_core::storage::now_ts;
use serde_json::json;
use std::collections::HashSet;
use tiny_http::Response;

use crate::aggregate_api::{
    AGGREGATE_API_PROVIDER_CLAUDE, AGGREGATE_API_PROVIDER_CODEX,
    AGGREGATE_API_STATUS_ACTIVE,
};
use crate::apikey_profile::{PROTOCOL_ANTHROPIC_NATIVE, ROTATION_AGGREGATE_API};

const MODEL_CACHE_SCOPE_DEFAULT: &str = "default";
const MODELS_OWNED_BY: &str = "openai";

/// 函数 `build_openai_models_list`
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
fn build_openai_models_list(items: &[ModelOption]) -> String {
    let mut ordered = items.iter().collect::<Vec<_>>();
    ordered.sort_by(|a, b| a.slug.cmp(&b.slug));
    let data = ordered
        .iter()
        .map(|item| {
            let created = created_timestamp_for_model(item.slug.as_str());
            json!({
                "id": item.slug.as_str(),
                "object": "model",
                "created": created,
                "owned_by": MODELS_OWNED_BY,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "object": "list",
        "data": data,
    })
    .to_string()
}

/// 函数 `created_timestamp_for_model`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - slug: 参数 slug
///
/// # 返回
/// 返回函数执行结果
fn created_timestamp_for_model(slug: &str) -> i64 {
    let normalized = slug.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "gpt-5.4-mini" => 1773705600,
        "gpt-5.4-pro" | "gpt-5.4" => 1772668800,
        "gpt-5.3-codex" => 1770249600,
        "gpt-5.2-pro" | "gpt-5.2-codex" | "gpt-5.2" => 1765411200,
        "gpt-5.1-codex-mini" | "gpt-5-codex-mini" | "gpt-5.1-codex-max" | "gpt-5.1-codex"
        | "gpt-5.1" => 1762992000,
        "gpt-5-mini" | "gpt-5-nano" | "gpt-5-codex" | "gpt-5" => 1754524800,
        "gpt-4.1-nano" | "gpt-4.1-mini" | "gpt-4.1" => 1744588800,
        "o3-deep-research" => 1738454400,
        "o3-mini" => 1738281600,
        "o3" => 1744761600,
        "o3-pro" => 1749513600,
        "gpt-4o-mini" => 1721260800,
        "gpt-4o-2024-05-13" | "gpt-4o" => 1715558400,
        "gpt-4" => 1678752000,
        _ => now_ts(),
    }
}

/// 函数 `fallback_model_options`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - model_for_log: 参数 model_for_log
///
/// # 返回
/// 返回函数执行结果
fn fallback_model_options(model_for_log: Option<&str>) -> Vec<ModelOption> {
    let Some(slug) = model_for_log
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Vec::new();
    };
    vec![ModelOption {
        slug: slug.to_string(),
        display_name: slug.to_string(),
    }]
}

/// 函数 `filter_allowed_models`
///
/// 作者: gaohongshun
///
/// 时间: 2026-09-17
///
/// # 参数
/// - items: 参数 items
/// - allowed_models: 参数 allowed_models
///
/// # 返回
/// 返回函数执行结果
fn filter_allowed_models(items: Vec<ModelOption>, allowed_models: &[String]) -> Vec<ModelOption> {
    if allowed_models.is_empty() {
        return items;
    }
    items
        .into_iter()
        .filter(|item| {
            let slug = item.slug.trim();
            allowed_models.iter().any(|allowed| allowed.trim() == slug)
        })
        .collect()
}

fn aggregate_api_provider_type(value: &str) -> &'static str {
    match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "claude" | "anthropic" | "anthropic_native" | "claude_code" => {
            AGGREGATE_API_PROVIDER_CLAUDE
        }
        _ => AGGREGATE_API_PROVIDER_CODEX,
    }
}

fn aggregate_api_model_options(
    storage: &codexmanager_core::storage::Storage,
    protocol_type: &str,
    excluded_aggregate_api_ids: &[String],
    key_id: &str,
) -> Vec<ModelOption> {
    let provider_type = if protocol_type == PROTOCOL_ANTHROPIC_NATIVE {
        AGGREGATE_API_PROVIDER_CLAUDE
    } else {
        AGGREGATE_API_PROVIDER_CODEX
    };
    collect_aggregate_api_model_options(
        storage,
        Some(provider_type),
        excluded_aggregate_api_ids,
        Some(key_id),
    )
}

/// 收集全部启用聚合 API 的模型列表（不区分供应商），供模型选择器使用。
pub(crate) fn aggregate_api_model_options_all(
    storage: &codexmanager_core::storage::Storage,
) -> Vec<ModelOption> {
    collect_aggregate_api_model_options(storage, None, &[], None)
}

fn collect_aggregate_api_model_options(
    storage: &codexmanager_core::storage::Storage,
    provider_type: Option<&str>,
    excluded_aggregate_api_ids: &[String],
    key_id: Option<&str>,
) -> Vec<ModelOption> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let apis = match storage.list_aggregate_apis() {
        Ok(apis) => apis,
        Err(err) => {
            log::warn!("aggregate api model list read failed: {}", err);
            return items;
        }
    };
    for api in apis {
        if excluded_aggregate_api_ids.iter().any(|id| id == &api.id) {
            continue;
        }
        if let Some(key_id) = key_id {
            if !api.allowed_api_key_ids.is_empty()
                && !api
                    .allowed_api_key_ids
                    .iter()
                    .any(|allowed| allowed == key_id)
            {
                continue;
            }
        }
        if !api.status.eq_ignore_ascii_case(AGGREGATE_API_STATUS_ACTIVE) {
            continue;
        }
        if provider_type.is_some_and(|provider_type| {
            aggregate_api_provider_type(api.provider_type.as_str()) != provider_type
        }) {
            continue;
        }
        let mut mapping_by_upstream: std::collections::HashMap<
            &str,
            Vec<&codexmanager_core::storage::AggregateModelMapping>,
        > = std::collections::HashMap::new();
        for entry in &api.model_mapping {
            mapping_by_upstream
                .entry(entry.upstream.as_str())
                .or_default()
                .push(entry);
        }
        for model in api.supported_models {
            let slug = model.trim();
            if slug.is_empty() {
                continue;
            }
            match mapping_by_upstream.get(slug) {
                Some(entries) => {
                    // 一个上游模型可映射多个对外名；任一映射开启开关即保留原始上游ID。
                    let mut show_original = false;
                    for entry in entries {
                        push_model_option(&mut items, &mut seen, entry.exposed.as_str());
                        show_original = show_original || entry.show_original;
                    }
                    if show_original {
                        push_model_option(&mut items, &mut seen, slug);
                    }
                }
                None => push_model_option(&mut items, &mut seen, slug),
            }
        }
        for entry in &api.model_mapping {
            push_model_option(&mut items, &mut seen, entry.exposed.as_str());
            if entry.show_original {
                push_model_option(&mut items, &mut seen, entry.upstream.as_str());
            }
        }
    }
    items
}

fn push_model_option(items: &mut Vec<ModelOption>, seen: &mut HashSet<String>, value: &str) {
    let slug = value.trim();
    if slug.is_empty() || !seen.insert(slug.to_string()) {
        return;
    }
    items.push(ModelOption {
        slug: slug.to_string(),
        display_name: slug.to_string(),
    });
}

/// 函数 `maybe_respond_local_models`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - super: 参数 super
///
/// # 返回
/// 返回函数执行结果
pub(super) fn maybe_respond_local_models(
    request: tiny_http::Request,
    trace_id: &str,
    key_id: &str,
    protocol_type: &str,
    original_path: &str,
    path: &str,
    response_adapter: super::ResponseAdapter,
    request_method: &str,
    rotation_strategy: &str,
    model_for_log: Option<&str>,
    reasoning_for_log: Option<&str>,
    allowed_models: &[String],
    queue_wait_ms: Option<u128>,
    storage: &codexmanager_core::storage::Storage,
) -> Result<Option<tiny_http::Request>, String> {
    let is_models_list = request_method.eq_ignore_ascii_case("GET")
        && (path == "/v1/models" || path.starts_with("/v1/models?"));
    if !is_models_list {
        return Ok(Some(request));
    }

    let mut fallback_reason: Option<String> = None;
    let cached_items = if rotation_strategy == ROTATION_AGGREGATE_API {
        Vec::new()
    } else {
        match storage.get_model_options_cache(MODEL_CACHE_SCOPE_DEFAULT) {
            Ok(Some(record)) => {
                serde_json::from_str::<Vec<ModelOption>>(&record.items_json).unwrap_or_default()
            }
            Ok(None) => Vec::new(),
            Err(err) => {
                let message = format!("model options cache read failed: {err}");
                super::trace_log::log_attempt_result(trace_id, "-", None, 503, Some(message.as_str()));
                super::trace_log::log_request_final(
                    trace_id,
                    503,
                    None,
                    None,
                    Some(message.as_str()),
                    0,
                );
                super::record_gateway_request_outcome(path, 503, Some(protocol_type));
                super::write_request_log(
                    storage,
                    super::request_log::RequestLogTraceContext {
                        trace_id: Some(trace_id),
                        original_path: Some(original_path),
                        adapted_path: Some(path),
                        queue_wait_ms,
                        response_adapter: Some(response_adapter),
                        ..Default::default()
                    },
                    Some(key_id),
                    None,
                    path,
                    request_method,
                    model_for_log,
                    reasoning_for_log,
                    None,
                    Some(503),
                    super::request_log::RequestLogUsage::default(),
                    Some(message.as_str()),
                    None,
                );
                let response =
                    super::error_response::terminal_text_response(503, message, Some(trace_id));
                let _ = request.respond(response);
                return Ok(None);
            }
        }
    };

    let items = if rotation_strategy == ROTATION_AGGREGATE_API {
        let excluded_aggregate_api_ids =
            match storage.read_api_key_excluded_aggregate_api_ids(key_id) {
                Ok(ids) => ids,
                Err(err) => {
                    log::warn!(
                        "event=gateway_model_options_exclusions_read_failed key_id={} err={}",
                        key_id,
                        err
                    );
                    Vec::new()
                }
            };
        aggregate_api_model_options(
            storage,
            protocol_type,
            excluded_aggregate_api_ids.as_slice(),
            key_id,
        )
    } else if !cached_items.is_empty() {
        cached_items
    } else {
        match super::fetch_models_for_picker() {
            Ok(fetched) if !fetched.is_empty() => {
                if let Ok(items_json) = serde_json::to_string(&fetched) {
                    if let Err(err) = storage.upsert_model_options_cache(
                        MODEL_CACHE_SCOPE_DEFAULT,
                        items_json.as_str(),
                        now_ts(),
                    ) {
                        log::warn!(
                            "event=gateway_model_options_cache_upsert_failed scope={} err={}",
                            MODEL_CACHE_SCOPE_DEFAULT,
                            err
                        );
                    }
                }
                fetched
            }
            Ok(_) => {
                let message = "models refresh returned empty list".to_string();
                fallback_reason = Some(message);
                fallback_model_options(model_for_log)
            }
            Err(err) => {
                let message = format!("models refresh failed: {err}");
                fallback_reason = Some(message);
                fallback_model_options(model_for_log)
            }
        }
    };

    let items = filter_allowed_models(items, allowed_models);
    let output = build_openai_models_list(&items);
    super::trace_log::log_attempt_result(trace_id, "-", None, 200, None);
    super::trace_log::log_request_final(trace_id, 200, None, None, None, 0);
    super::record_gateway_request_outcome(path, 200, Some(protocol_type));
    super::write_request_log(
        storage,
        super::request_log::RequestLogTraceContext {
            trace_id: Some(trace_id),
            original_path: Some(original_path),
            adapted_path: Some(path),
            queue_wait_ms,
            response_adapter: Some(response_adapter),
            ..Default::default()
        },
        Some(key_id),
        None,
        path,
        request_method,
        model_for_log,
        reasoning_for_log,
        None,
        Some(200),
        super::request_log::RequestLogUsage::default(),
        fallback_reason.as_deref(),
        None,
    );
    let response = super::error_response::with_trace_id_header(
        Response::from_string(output)
            .with_status_code(200)
            .with_header(
                tiny_http::Header::from_bytes(
                    b"content-type".as_slice(),
                    b"application/json".as_slice(),
                )
                .map_err(|_| "build content-type header failed".to_string())?,
            ),
        Some(trace_id),
    );
    let _ = request.respond(response);
    Ok(None)
}

#[cfg(test)]
#[path = "tests/local_models_tests.rs"]
mod tests;
