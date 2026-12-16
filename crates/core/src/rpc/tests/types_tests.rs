use super::{
    AccountListParams, AccountListResult, AccountSummary, AggregateApiSummary,
    ApiKeySummary, ApiKeyUsageStatSummary,
    RequestLogAggregateApiAttemptFailure, RequestLogFilterSummaryResult,
    RequestLogImageResult, RequestLogListParams, RequestLogListResult, RequestLogSummary,
};

/// 函数 `account_summary_serialization_matches_compact_contract`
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
fn account_summary_serialization_matches_compact_contract() {
    let summary = AccountSummary {
        id: "acc-1".to_string(),
        label: "主账号".to_string(),
        group_name: Some("TEAM".to_string()),
        sort: 10,
        status: "active".to_string(),
        status_reason: Some("account_deactivated".to_string()),
        plan_type: Some("team".to_string()),
        plan_type_raw: None,
        note: Some("主账号".to_string()),
        tags: Some("高频,团队A".to_string()),
    };

    let value = serde_json::to_value(summary).expect("serialize account summary");
    let obj = value.as_object().expect("account summary object");

    for key in [
        "id",
        "label",
        "groupName",
        "sort",
        "status",
        "statusReason",
        "note",
        "tags",
    ] {
        assert!(obj.contains_key(key), "missing key: {key}");
    }

    for key in ["workspaceId", "workspaceName", "updatedAt"] {
        assert!(!obj.contains_key(key), "unexpected key: {key}");
    }
}

/// 函数 `account_list_params_default_to_first_page_with_five_items`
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
fn account_list_params_default_to_first_page_with_five_items() {
    let params: AccountListParams =
        serde_json::from_value(serde_json::json!({})).expect("deserialize params");
    let normalized = params.normalized();

    assert_eq!(normalized.page, 1);
    assert_eq!(normalized.page_size, 5);
}

/// 函数 `account_list_result_serialization_includes_pagination_fields`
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
fn account_list_result_serialization_includes_pagination_fields() {
    let result = AccountListResult {
        items: vec![AccountSummary {
            id: "acc-1".to_string(),
            label: "主账号".to_string(),
            group_name: Some("TEAM".to_string()),
            sort: 10,
            status: "active".to_string(),
            status_reason: Some("account_deactivated".to_string()),
            plan_type: Some("team".to_string()),
            plan_type_raw: None,
            note: Some("主账号".to_string()),
            tags: Some("高频,团队A".to_string()),
        }],
        total: 9,
        page: 2,
        page_size: 3,
    };

    let value = serde_json::to_value(result).expect("serialize account list result");
    let obj = value.as_object().expect("account list result object");
    for key in ["items", "total", "page", "pageSize"] {
        assert!(obj.contains_key(key), "missing key: {key}");
    }
}

#[test]
fn aggregate_api_summary_serialization_includes_supported_models() {
    let summary = AggregateApiSummary {
        id: "agg_1".to_string(),
        provider_type: "codex".to_string(),
        supported_models: vec!["gpt-5.6-terra".to_string(), "gpt-image2".to_string()],
        model_mapping: vec![crate::storage::AggregateModelMapping {
            upstream: "deepseek41flash1017".to_string(),
            exposed: "deepseek-flash".to_string(),
            show_original: true,
        }],
        supplier_name: Some("aggregate".to_string()),
        sort: 10,
        url: "https://aggregate.example.com/v1".to_string(),
        auth_type: "apikey".to_string(),
        auth_params: None,
        request_compression: None,
        action: None,
        status: "active".to_string(),
        created_at: 1,
        updated_at: 2,
        last_test_at: None,
        last_test_status: None,
        last_test_error: None,
        usage_sync_configured: false,
        usage_last_sync_at: None,
        usage_last_sync_status: None,
        usage_last_sync_error: None,
        sub2api_account_id: None,
        today_input_tokens: 1234,
        today_cached_input_tokens: 567,
        today_cache_hit_rate: Some(0.459),
        active_time_start: None,
        active_time_end: None,
        allowed_api_key_ids: vec!["gk_1".to_string()],
    };

    let value = serde_json::to_value(summary).expect("serialize aggregate api summary");
    let obj = value.as_object().expect("aggregate api summary object");
    assert_eq!(
        obj.get("supportedModels"),
        Some(&serde_json::json!(["gpt-5.6-terra", "gpt-image2"]))
    );
    assert_eq!(
        obj.get("modelMapping"),
        Some(&serde_json::json!([
            {
                "upstream": "deepseek41flash1017",
                "exposed": "deepseek-flash",
                "showOriginal": true
            }
        ]))
    );
    assert_eq!(obj.get("todayInputTokens"), Some(&serde_json::Value::from(1234)));
    assert_eq!(
        obj.get("todayCachedInputTokens"),
        Some(&serde_json::Value::from(567))
    );
    assert_eq!(
        obj.get("todayCacheHitRate"),
        Some(&serde_json::Value::from(0.459))
    );
    assert_eq!(
        obj.get("allowedApiKeyIds"),
        Some(&serde_json::json!(["gk_1"]))
    );
}

#[test]
fn api_key_summary_serialization_uses_group_name_camel_case() {
    let summary = ApiKeySummary {
        id: "gk_1".to_string(),
        name: Some("主密钥".to_string()),
        group_name: Some("生产".to_string()),
        model_slug: Some("gpt-5".to_string()),
        reasoning_effort: Some("high".to_string()),
        service_tier: Some("fast".to_string()),
        rotation_strategy: "account_rotation".to_string(),
        aggregate_api_id: None,
        aggregate_api_url: None,
        client_type: "codex".to_string(),
        protocol_type: "openai_compat".to_string(),
        auth_scheme: "authorization_bearer".to_string(),
        upstream_base_url: None,
        static_headers_json: None,
        allowed_models: vec!["gpt-5".to_string()],
        excluded_aggregate_api_ids: vec!["agg_1".to_string()],
        status: "active".to_string(),
        created_at: 1,
        last_used_at: None,
    };

    let value = serde_json::to_value(summary).expect("serialize api key summary");
    let obj = value.as_object().expect("api key summary object");
    assert_eq!(obj.get("groupName"), Some(&serde_json::Value::from("生产")));
    assert_eq!(
        obj.get("allowedModels"),
        Some(&serde_json::Value::from(vec!["gpt-5"]))
    );
    assert_eq!(
        obj.get("excludedAggregateApiIds"),
        Some(&serde_json::Value::from(vec!["agg_1"]))
    );
}

/// 函数 `request_log_summary_serialization_includes_trace_route_fields`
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
fn request_log_summary_serialization_includes_trace_route_fields() {
    let summary = RequestLogSummary {
        trace_id: Some("trc_1".to_string()),
        key_id: Some("gk_1".to_string()),
        account_id: Some("acc_1".to_string()),
        initial_account_id: Some("acc_free".to_string()),
        attempted_account_ids: vec!["acc_free".to_string(), "acc_1".to_string()],
        initial_aggregate_api_id: Some("agg_primary".to_string()),
        attempted_aggregate_api_ids: vec!["agg_primary".to_string(), "agg_backup".to_string()],
        aggregate_api_attempt_failures: vec![RequestLogAggregateApiAttemptFailure {
            aggregate_api_id: Some("agg_primary".to_string()),
            supplier_name: Some("Xcode".to_string()),
            status_code: Some(409),
            error: "concurrency limit".to_string(),
        }],
        request_path: "/v1/responses".to_string(),
        original_path: Some("/v1/chat/completions".to_string()),
        adapted_path: Some("/v1/responses".to_string()),
        method: "POST".to_string(),
        model: Some("gpt-5.3-codex".to_string()),
        model_type: "image".to_string(),
        image_count: Some(2),
        image_size: Some("4K".to_string()),
        image_results: vec![RequestLogImageResult {
            storage_key: "trc_1/0.png".to_string(),
            mime_type: "image/png".to_string(),
            byte_length: 12,
        }],
        reasoning_effort: Some("high".to_string()),
        effective_service_tier: Some("fast".to_string()),
        response_adapter: Some("OpenAIChatCompletionsJson".to_string()),
        upstream_url: Some("https://api.openai.com/v1".to_string()),
        aggregate_api_supplier_name: Some("方木木提供".to_string()),
        aggregate_api_url: Some("https://api.example.com/v1".to_string()),
        status_code: Some(502),
        duration_ms: Some(1450),
        first_response_ms: Some(340),
        queue_wait_ms: Some(180),
        input_tokens: Some(10),
        cached_input_tokens: Some(0),
        output_tokens: Some(3),
        total_tokens: Some(13),
        reasoning_output_tokens: Some(1),
        error: Some("internal_error".to_string()),
        created_at: 1,
        ..Default::default()
    };

    let value = serde_json::to_value(summary).expect("serialize request log summary");
    let obj = value.as_object().expect("request log summary object");
    for key in [
        "traceId",
        "initialAccountId",
        "attemptedAccountIds",
        "attemptedAggregateApiIds",
        "aggregateApiAttemptFailures",
        "originalPath",
        "adaptedPath",
        "responseAdapter",
        "effectiveServiceTier",
        "requestPath",
        "upstreamUrl",
        "durationMs",
        "firstResponseMs",
        "queueWaitMs",
        "modelType",
        "imageCount",
        "imageSize",
        "imageResults",
        "hasRequestBody",
        "hasResponseBody",
    ] {
        assert!(obj.contains_key(key), "missing key: {key}");
    }
    assert_eq!(value["imageResults"][0]["storageKey"], "trc_1/0.png");
    assert_eq!(value["imageResults"][0]["mimeType"], "image/png");
    assert_eq!(value["imageResults"][0]["byteLength"], 12);
}

/// 函数 `request_log_list_params_default_to_first_page_with_twenty_items`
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
fn request_log_list_params_default_to_first_page_with_twenty_items() {
    let params: RequestLogListParams =
        serde_json::from_value(serde_json::json!({})).expect("deserialize params");
    let normalized = params.normalized();

    assert_eq!(normalized.page, 1);
    assert_eq!(normalized.page_size, 20);
    assert_eq!(normalized.model_type, None);

    let image_params: RequestLogListParams = serde_json::from_value(serde_json::json!({
        "modelType": "image"
    }))
    .expect("deserialize image params");
    assert_eq!(image_params.normalized().model_type.as_deref(), Some("image"));
}

/// 函数 `request_log_list_result_serialization_includes_pagination_fields`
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
fn request_log_list_result_serialization_includes_pagination_fields() {
    let result = RequestLogListResult {
        items: vec![RequestLogSummary {
            trace_id: Some("trc_1".to_string()),
            key_id: Some("gk_1".to_string()),
            account_id: Some("acc_1".to_string()),
            initial_account_id: Some("acc_free".to_string()),
            attempted_account_ids: vec!["acc_free".to_string(), "acc_1".to_string()],
            initial_aggregate_api_id: Some("agg_primary".to_string()),
            attempted_aggregate_api_ids: vec![
                "agg_primary".to_string(),
                "agg_backup".to_string(),
            ],
            aggregate_api_attempt_failures: vec![RequestLogAggregateApiAttemptFailure {
                aggregate_api_id: Some("agg_primary".to_string()),
                supplier_name: Some("Xcode".to_string()),
                status_code: Some(502),
                error: "upstream timeout".to_string(),
            }],
            request_path: "/v1/responses".to_string(),
            original_path: Some("/v1/chat/completions".to_string()),
            adapted_path: Some("/v1/responses".to_string()),
            method: "POST".to_string(),
            model: Some("gpt-5.3-codex".to_string()),
            reasoning_effort: Some("high".to_string()),
            effective_service_tier: Some("fast".to_string()),
            response_adapter: Some("OpenAIChatCompletionsJson".to_string()),
            upstream_url: Some("https://api.openai.com/v1".to_string()),
            aggregate_api_supplier_name: Some("方木木提供".to_string()),
            aggregate_api_url: Some("https://api.example.com/v1".to_string()),
            status_code: Some(200),
            duration_ms: Some(1200),
            first_response_ms: Some(260),
            queue_wait_ms: Some(95),
            input_tokens: Some(10),
            cached_input_tokens: Some(1),
            output_tokens: Some(2),
            total_tokens: Some(12),
            reasoning_output_tokens: Some(1),
            error: None,
            created_at: 1,
            ..Default::default()
        }],
        total: 88,
        page: 3,
        page_size: 25,
    };

    let value = serde_json::to_value(result).expect("serialize request log list result");
    let obj = value.as_object().expect("request log list result object");
    for key in ["items", "total", "page", "pageSize"] {
        assert!(obj.contains_key(key), "missing key: {key}");
    }
}

/// 函数 `request_log_filter_summary_serialization_uses_camel_case`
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
fn request_log_filter_summary_serialization_uses_camel_case() {
    let result = RequestLogFilterSummaryResult {
        total_count: 120,
        filtered_count: 33,
        success_count: 30,
        error_count: 3,
        total_tokens: 123456,
        total_cost_usd: 12.34,
    };

    let value = serde_json::to_value(result).expect("serialize request log filter summary");
    let obj = value
        .as_object()
        .expect("request log filter summary object");
    for key in [
        "totalCount",
        "filteredCount",
        "successCount",
        "errorCount",
        "totalTokens",
        "totalCostUsd",
    ] {
        assert!(obj.contains_key(key), "missing key: {key}");
    }
}

/// 函数 `api_key_usage_stat_summary_serialization_uses_camel_case`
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
fn api_key_usage_stat_summary_serialization_uses_camel_case() {
    let result = ApiKeyUsageStatSummary {
        key_id: "gk_test".to_string(),
        today_tokens: 12,
        total_tokens: 123,
        today_actual_cost_usd: 0.45,
        actual_cost_usd: 4.56,
        today_deepseek_tokens: 7,
        total_deepseek_tokens: 78,
        today_deepseek_cost_cny: 0.12,
        today_billable_tokens: 5,
        today_billable_cost_usd: 0.33,
        today_image_cost_usd: 0.18,
        today_image_count: 3,
    };

    let value = serde_json::to_value(result).expect("serialize api key usage stat summary");
    let obj = value
        .as_object()
        .expect("api key usage stat summary object");
    for key in [
        "keyId",
        "todayTokens",
        "totalTokens",
        "todayActualCostUsd",
        "actualCostUsd",
        "todayDeepseekTokens",
        "totalDeepseekTokens",
        "todayDeepseekCostCny",
        "todayBillableTokens",
        "todayBillableCostUsd",
        "todayImageCostUsd",
        "todayImageCount",
    ] {
        assert!(obj.contains_key(key), "missing key: {key}");
    }
}
