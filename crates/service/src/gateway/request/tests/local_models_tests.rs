use super::*;
use serde_json::Value;

/// 函数 `build_openai_models_list_outputs_expected_shape`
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
fn build_openai_models_list_outputs_expected_shape() {
    let items = vec![
        ModelOption {
            slug: "gpt-5.3-codex".to_string(),
            display_name: "GPT-5.3 Codex".to_string(),
        },
        ModelOption {
            slug: "gpt-4o".to_string(),
            display_name: "GPT-4o".to_string(),
        },
    ];
    let output = build_openai_models_list(&items);
    let value: Value = serde_json::from_str(&output).expect("valid json");
    assert_eq!(value.get("object").and_then(Value::as_str), Some("list"));
    let data = value
        .get("data")
        .and_then(Value::as_array)
        .expect("data array");
    assert_eq!(data.len(), 2);
    assert_eq!(data[0].get("id").and_then(Value::as_str), Some("gpt-4o"));
    assert_eq!(
        data[1].get("id").and_then(Value::as_str),
        Some("gpt-5.3-codex")
    );
    assert_eq!(
        data[0].get("created").and_then(Value::as_i64),
        Some(1715558400)
    );
    assert_eq!(
        data[1].get("created").and_then(Value::as_i64),
        Some(1770249600)
    );
    for item in data {
        assert_eq!(item.get("object").and_then(Value::as_str), Some("model"));
        assert!(item.get("id").and_then(Value::as_str).is_some());
        assert_eq!(item.get("owned_by").and_then(Value::as_str), Some("openai"));
    }
}

#[test]
fn collect_aggregate_api_model_options_respects_allowed_platform_keys() {
    use codexmanager_core::storage::{AggregateApi, Storage};

    let storage = Storage::open_in_memory().expect("open storage");
    storage.init().expect("init storage");

    let make_api = |id: &str, model: &str, allowed_api_key_ids: Vec<String>| AggregateApi {
        id: id.to_string(),
        provider_type: "codex".to_string(),
        supported_models: vec![model.to_string()],
        model_mapping: Default::default(),
        supplier_name: Some(id.to_string()),
        sort: 0,
        url: "https://aggregate.example.com/v1".to_string(),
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
        allowed_api_key_ids,
    };

    storage
        .insert_aggregate_api(&make_api("agg-open", "gpt-open", Vec::new()))
        .expect("insert open supplier");
    storage
        .insert_aggregate_api(&make_api(
            "agg-restricted",
            "gpt-restricted",
            vec!["gk-allowed".to_string()],
        ))
        .expect("insert restricted supplier");

    let other_key_models = collect_aggregate_api_model_options(
        &storage,
        Some("codex"),
        &[],
        Some("gk-other"),
    );
    assert_eq!(
        other_key_models
            .iter()
            .map(|item| item.slug.as_str())
            .collect::<Vec<_>>(),
        vec!["gpt-open"]
    );

    let mut allowed_key_models = collect_aggregate_api_model_options(
        &storage,
        Some("codex"),
        &[],
        Some("gk-allowed"),
    );
    allowed_key_models.sort_by(|left, right| left.slug.cmp(&right.slug));
    assert_eq!(
        allowed_key_models
            .iter()
            .map(|item| item.slug.as_str())
            .collect::<Vec<_>>(),
        vec!["gpt-open", "gpt-restricted"]
    );

    let mut all_models = aggregate_api_model_options_all(&storage);
    all_models.sort_by(|left, right| left.slug.cmp(&right.slug));
    assert_eq!(
        all_models
            .iter()
            .map(|item| item.slug.as_str())
            .collect::<Vec<_>>(),
        vec!["gpt-open", "gpt-restricted"]
    );
}

#[test]
fn collect_aggregate_api_model_options_applies_mapping_and_show_original() {
    use codexmanager_core::storage::{AggregateApi, AggregateModelMapping, Storage};

    let storage = Storage::open_in_memory().expect("open storage");
    storage.init().expect("init storage");

    storage
        .insert_aggregate_api(&AggregateApi {
            id: "agg-mapping-list".to_string(),
            provider_type: "codex".to_string(),
            supported_models: vec![
                "DeepSeek-V4.1-Flash-1017".to_string(),
                "Hidden-Raw-Model".to_string(),
                "lower-model".to_string(),
                "LOWER-MODEL".to_string(),
            ],
            model_mapping: vec![
                AggregateModelMapping {
                    upstream: "DeepSeek-V4.1-Flash-1017".to_string(),
                    exposed: "deepseek-flash".to_string(),
                    show_original: true,
                },
                AggregateModelMapping {
                    upstream: "DeepSeek-V4.1-Flash-1017".to_string(),
                    exposed: "deepseek-chat".to_string(),
                    show_original: false,
                },
                AggregateModelMapping {
                    upstream: "Hidden-Raw-Model".to_string(),
                    exposed: "hidden-alias".to_string(),
                    show_original: false,
                },
            ],
            supplier_name: Some("mapping".to_string()),
            sort: 0,
            url: "https://aggregate.example.com/v1".to_string(),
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
        .expect("insert mapped supplier");

    let models = collect_aggregate_api_model_options(&storage, Some("codex"), &[], None);
    assert_eq!(
        models
            .iter()
            .map(|item| item.slug.as_str())
            .collect::<Vec<_>>(),
        vec![
            "deepseek-flash",
            "deepseek-chat",
            "DeepSeek-V4.1-Flash-1017",
            "hidden-alias",
            "lower-model",
            "LOWER-MODEL",
        ]
    );
}
