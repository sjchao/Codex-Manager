use codexmanager_core::storage::{
    now_ts, Account, AggregateApi, AggregateModelMapping, ApiKey, Event, RequestLog,
    RequestTokenStat, Storage, Sub2ApiUsageUpdate, Token, UsageSnapshotRecord,
};

/// 函数 `storage_can_insert_account_and_token`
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
fn storage_can_insert_account_and_token() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let account = Account {
        id: "acc-1".to_string(),
        label: "main".to_string(),
        issuer: "https://auth.openai.com".to_string(),
        chatgpt_account_id: Some("acct_123".to_string()),
        workspace_id: Some("org_123".to_string()),
        group_name: None,
        sort: 0,
        status: "healthy".to_string(),
        created_at: now_ts(),
        updated_at: now_ts(),
    };
    storage.insert_account(&account).expect("insert account");

    let token = Token {
        account_id: "acc-1".to_string(),
        id_token: "id".to_string(),
        access_token: "access".to_string(),
        refresh_token: "refresh".to_string(),
        api_key_access_token: None,
        last_refresh: now_ts(),
    };
    storage.insert_token(&token).expect("insert token");

    assert_eq!(storage.account_count().expect("count accounts"), 1);
    assert_eq!(storage.token_count().expect("count tokens"), 1);
}

/// 函数 `storage_can_find_token_and_account_by_account_id`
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
fn storage_can_find_token_and_account_by_account_id() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let account = Account {
        id: "acc-find-1".to_string(),
        label: "main".to_string(),
        issuer: "https://auth.openai.com".to_string(),
        chatgpt_account_id: Some("acct_find".to_string()),
        workspace_id: Some("org_find".to_string()),
        group_name: None,
        sort: 0,
        status: "active".to_string(),
        created_at: now_ts(),
        updated_at: now_ts(),
    };
    storage.insert_account(&account).expect("insert account");

    let token = Token {
        account_id: "acc-find-1".to_string(),
        id_token: "id-find".to_string(),
        access_token: "access-find".to_string(),
        refresh_token: "refresh-find".to_string(),
        api_key_access_token: Some("api-key-find".to_string()),
        last_refresh: now_ts(),
    };
    storage.insert_token(&token).expect("insert token");

    let found_account = storage
        .find_account_by_id("acc-find-1")
        .expect("find account")
        .expect("account exists");
    assert_eq!(found_account.id, "acc-find-1");

    let found_token = storage
        .find_token_by_account_id("acc-find-1")
        .expect("find token")
        .expect("token exists");
    assert_eq!(found_token.account_id, "acc-find-1");
    assert_eq!(
        found_token.api_key_access_token.as_deref(),
        Some("api-key-find")
    );

    assert!(storage
        .find_account_by_id("missing-account")
        .expect("find missing account")
        .is_none());
    assert!(storage
        .find_token_by_account_id("missing-account")
        .expect("find missing token")
        .is_none());
}

#[test]
fn storage_aggregate_api_supported_models_roundtrip() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let aggregate_api = AggregateApi {
        id: "agg-models-1".to_string(),
        provider_type: "codex".to_string(),
        supported_models: vec![
            " gpt-5 ".to_string(),
            "GPT-5".to_string(),
            "gpt-image2".to_string(),
            " ".to_string(),
        ],
        model_mapping: vec![AggregateModelMapping {
            upstream: "deepseek41flash1017".to_string(),
            exposed: "deepseek-flash".to_string(),
            show_original: true,
        }],
        supplier_name: Some("aggregate".to_string()),
        sort: 10,
        url: "https://aggregate.example.com/v1".to_string(),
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
    };
    storage
        .insert_aggregate_api(&aggregate_api)
        .expect("insert aggregate api");

    let loaded = storage
        .find_aggregate_api_by_id("agg-models-1")
        .expect("find aggregate api")
        .expect("aggregate api exists");
    assert_eq!(
        loaded.supported_models,
        vec!["gpt-5", "GPT-5", "gpt-image2"],
        "支持模型去重严格区分大小写"
    );
    assert_eq!(
        loaded.model_mapping,
        vec![AggregateModelMapping {
            upstream: "deepseek41flash1017".to_string(),
            exposed: "deepseek-flash".to_string(),
            show_original: true,
        }]
    );

    storage
        .update_aggregate_api_model_mapping(
            "agg-models-1",
            &[AggregateModelMapping {
                upstream: "glm-4.6".to_string(),
                exposed: "glm".to_string(),
                show_original: false,
            }],
        )
        .expect("update aggregate api model mapping");
    let updated_mapping = storage
        .find_aggregate_api_by_id("agg-models-1")
        .expect("find aggregate api after mapping update")
        .expect("aggregate api exists after mapping update");
    assert_eq!(
        updated_mapping.model_mapping,
        vec![AggregateModelMapping {
            upstream: "glm-4.6".to_string(),
            exposed: "glm".to_string(),
            show_original: false,
        }]
    );

    storage
        .update_aggregate_api_supported_models(
            "agg-models-1",
            &[" gpt-video ".to_string(), "GPT-VIDEO".to_string()],
        )
        .expect("update aggregate api supported models");
    let updated_models = storage
        .find_aggregate_api_by_id("agg-models-1")
        .expect("find aggregate api after model update")
        .expect("aggregate api exists after model update");
    assert_eq!(
        updated_models.supported_models,
        vec!["gpt-video", "GPT-VIDEO"]
    );

    storage
        .update_aggregate_api_active_time("agg-models-1", Some("23:00"), Some("07:30"))
        .expect("update aggregate api active time");
    let updated_time = storage
        .find_aggregate_api_by_id("agg-models-1")
        .expect("find aggregate api after time update")
        .expect("aggregate api exists after time update");
    assert_eq!(updated_time.active_time_start.as_deref(), Some("23:00"));
    assert_eq!(updated_time.active_time_end.as_deref(), Some("07:30"));

    storage
        .update_aggregate_api_active_time("agg-models-1", None, None)
        .expect("clear aggregate api active time");
    let cleared_time = storage
        .find_aggregate_api_by_id("agg-models-1")
        .expect("find aggregate api after clearing time")
        .expect("aggregate api exists after clearing time");
    assert_eq!(cleared_time.active_time_start, None);
    assert_eq!(cleared_time.active_time_end, None);

    assert!(cleared_time.allowed_api_key_ids.is_empty());
    storage
        .update_aggregate_api_allowed_api_key_ids(
            "agg-models-1",
            &[
                "gk_1".to_string(),
                " gk_1 ".to_string(),
                "gk_2".to_string(),
            ],
        )
        .expect("update aggregate api allowed api key ids");
    let updated_keys = storage
        .find_aggregate_api_by_id("agg-models-1")
        .expect("find aggregate api after allowed keys update")
        .expect("aggregate api exists after allowed keys update");
    assert_eq!(updated_keys.allowed_api_key_ids, vec!["gk_1", "gk_2"]);

    storage
        .update_aggregate_api_allowed_api_key_ids("agg-models-1", &[])
        .expect("clear aggregate api allowed api key ids");
    let cleared_keys = storage
        .find_aggregate_api_by_id("agg-models-1")
        .expect("find aggregate api after cleared keys update")
        .expect("aggregate api exists after cleared keys update");
    assert!(cleared_keys.allowed_api_key_ids.is_empty());
}

#[test]
fn storage_aggregate_api_multi_secrets_roundtrip() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    storage
        .insert_aggregate_api(&AggregateApi {
            id: "agg-keys-1".to_string(),
            provider_type: "codex".to_string(),
            supported_models: vec![],
            model_mapping: Default::default(),
            supplier_name: Some("multi-key".to_string()),
            sort: 0,
            url: "https://aggregate.example.com/v1".to_string(),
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
            "agg-keys-1",
            &["key-a".to_string(), "key-b".to_string()],
        )
        .expect("replace secrets");
    assert_eq!(
        storage.list_aggregate_api_secrets("agg-keys-1").expect("list secrets"),
        vec!["key-a".to_string(), "key-b".to_string()]
    );
    assert_eq!(
        storage
            .find_aggregate_api_secret_by_id("agg-keys-1")
            .expect("legacy mirror"),
        Some("key-a".to_string())
    );

    storage
        .replace_aggregate_api_secrets("agg-keys-1", &["key-c".to_string()])
        .expect("replace with single secret");
    assert_eq!(
        storage.list_aggregate_api_secrets("agg-keys-1").expect("list secrets"),
        vec!["key-c".to_string()]
    );

    // 仅旧版单密钥表存在数据时作为兜底返回。
    storage
        .insert_aggregate_api(&AggregateApi {
            id: "agg-legacy-only".to_string(),
            provider_type: "codex".to_string(),
            supported_models: vec![],
            model_mapping: Default::default(),
            supplier_name: None,
            sort: 0,
            url: "https://legacy.example.com/v1".to_string(),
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
        .expect("insert legacy aggregate api");
    storage
        .upsert_aggregate_api_secret("agg-legacy-only", "legacy-key")
        .expect("upsert legacy secret");
    assert_eq!(
        storage
            .list_aggregate_api_secrets("agg-legacy-only")
            .expect("fallback legacy secret"),
        vec!["legacy-key".to_string()]
    );
}

#[test]
fn storage_aggregate_api_list_uses_created_at_as_tiebreaker() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    storage
        .insert_aggregate_api(&AggregateApi {
            id: "agg-created-old".to_string(),
            provider_type: "codex".to_string(),
            supported_models: vec![],
            model_mapping: Default::default(),
            supplier_name: Some("older-created".to_string()),
            sort: 10,
            url: "https://aggregate.example.com/old".to_string(),
            auth_type: "apikey".to_string(),
            auth_params_json: None,
            request_compression: None,
            action: None,
            status: "active".to_string(),
            created_at: 100,
            updated_at: 500,
            last_test_at: None,
            last_test_status: None,
            last_test_error: None,
            sub2api_account_id: None,
            active_time_start: None,
            active_time_end: None,
            allowed_api_key_ids: Vec::new(),
        })
        .expect("insert older aggregate api");

    storage
        .insert_aggregate_api(&AggregateApi {
            id: "agg-created-new".to_string(),
            provider_type: "codex".to_string(),
            supported_models: vec![],
            model_mapping: Default::default(),
            supplier_name: Some("newer-created".to_string()),
            sort: 10,
            url: "https://aggregate.example.com/new".to_string(),
            auth_type: "apikey".to_string(),
            auth_params_json: None,
            request_compression: None,
            action: None,
            status: "active".to_string(),
            created_at: 200,
            updated_at: 200,
            last_test_at: None,
            last_test_status: None,
            last_test_error: None,
            sub2api_account_id: None,
            active_time_start: None,
            active_time_end: None,
            allowed_api_key_ids: Vec::new(),
        })
        .expect("insert newer aggregate api");

    let ids = storage
        .list_aggregate_apis()
        .expect("list aggregate apis")
        .into_iter()
        .map(|item| item.id)
        .collect::<Vec<_>>();

    assert_eq!(ids, vec!["agg-created-new".to_string(), "agg-created-old".to_string()]);
}

/// 函数 `token_upsert_keeps_refresh_schedule_columns`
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
fn token_upsert_keeps_refresh_schedule_columns() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let account = Account {
        id: "acc-schedule-1".to_string(),
        label: "main".to_string(),
        issuer: "https://auth.openai.com".to_string(),
        chatgpt_account_id: None,
        workspace_id: None,
        group_name: None,
        sort: 0,
        status: "active".to_string(),
        created_at: now_ts(),
        updated_at: now_ts(),
    };
    storage.insert_account(&account).expect("insert account");

    let token = Token {
        account_id: "acc-schedule-1".to_string(),
        id_token: "id-1".to_string(),
        access_token: "access-1".to_string(),
        refresh_token: "refresh-1".to_string(),
        api_key_access_token: None,
        last_refresh: now_ts(),
    };
    storage.insert_token(&token).expect("insert token");
    storage
        .update_token_refresh_schedule("acc-schedule-1", Some(4_102_444_800), Some(4_102_444_200))
        .expect("set schedule");

    let token2 = Token {
        account_id: "acc-schedule-1".to_string(),
        id_token: "id-2".to_string(),
        access_token: "access-2".to_string(),
        refresh_token: "refresh-2".to_string(),
        api_key_access_token: Some("api-key".to_string()),
        last_refresh: now_ts(),
    };
    storage.insert_token(&token2).expect("upsert token");

    let due = storage
        .list_tokens_due_for_refresh(4_102_444_100, 10)
        .expect("list due");
    assert!(due.is_empty());
    let due2 = storage
        .list_tokens_due_for_refresh(4_102_444_300, 10)
        .expect("list due2");
    assert_eq!(due2.len(), 1);
    assert_eq!(due2[0].account_id, "acc-schedule-1");
}

/// 函数 `tokens_due_for_refresh_include_other_unavailable_accounts_but_skip_deactivated`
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
fn tokens_due_for_refresh_include_other_unavailable_accounts_but_skip_deactivated() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let now = now_ts();

    for (id, status) in [
        ("acc-active-refresh", "active"),
        ("acc-unavailable-refresh", "unavailable"),
        ("acc-deactivated-refresh", "banned"),
    ] {
        storage
            .insert_account(&Account {
                id: id.to_string(),
                label: id.to_string(),
                issuer: "https://auth.openai.com".to_string(),
                chatgpt_account_id: None,
                workspace_id: None,
                group_name: None,
                sort: 0,
                status: status.to_string(),
                created_at: now,
                updated_at: now,
            })
            .expect("insert account");
        storage
            .insert_token(&Token {
                account_id: id.to_string(),
                id_token: format!("id-{id}"),
                access_token: format!("access-{id}"),
                refresh_token: format!("refresh-{id}"),
                api_key_access_token: None,
                last_refresh: now,
            })
            .expect("insert token");
        storage
            .update_token_refresh_schedule(id, Some(4_102_444_800), Some(4_102_444_200))
            .expect("set schedule");
    }
    storage
        .insert_event(&Event {
            account_id: Some("acc-deactivated-refresh".to_string()),
            event_type: "account_status_update".to_string(),
            message: "status=banned reason=account_deactivated".to_string(),
            created_at: now + 1,
        })
        .expect("insert deactivated event");

    let due = storage
        .list_tokens_due_for_refresh(4_102_444_300, 10)
        .expect("list due");
    let account_ids = due
        .into_iter()
        .map(|token| token.account_id)
        .collect::<Vec<_>>();
    assert_eq!(
        account_ids,
        vec![
            "acc-active-refresh".to_string(),
            "acc-unavailable-refresh".to_string()
        ]
    );
}

/// 函数 `storage_login_session_roundtrip`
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
fn storage_login_session_roundtrip() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let session = codexmanager_core::storage::LoginSession {
        login_id: "login-1".to_string(),
        code_verifier: "verifier".to_string(),
        state: "state".to_string(),
        status: "pending".to_string(),
        error: None,
        workspace_id: Some("org_123".to_string()),
        note: None,
        tags: None,
        group_name: None,
        created_at: now_ts(),
        updated_at: now_ts(),
    };
    storage
        .insert_login_session(&session)
        .expect("insert session");
    let loaded = storage
        .get_login_session("login-1")
        .expect("load session")
        .expect("session exists");
    assert_eq!(loaded.status, "pending");
    assert_eq!(loaded.workspace_id.as_deref(), Some("org_123"));
}

/// 函数 `storage_account_metadata_roundtrip_and_delete_cleanup`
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
fn storage_account_metadata_roundtrip_and_delete_cleanup() {
    let mut storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let account = Account {
        id: "acc-meta-1".to_string(),
        label: "metadata account".to_string(),
        issuer: "https://auth.openai.com".to_string(),
        chatgpt_account_id: None,
        workspace_id: None,
        group_name: None,
        sort: 0,
        status: "active".to_string(),
        created_at: now_ts(),
        updated_at: now_ts(),
    };
    storage.insert_account(&account).expect("insert account");
    storage
        .upsert_account_metadata("acc-meta-1", Some("主账号"), Some("高频,团队A"))
        .expect("upsert metadata");

    let metadata = storage
        .find_account_metadata("acc-meta-1")
        .expect("find metadata")
        .expect("metadata exists");
    assert_eq!(metadata.note.as_deref(), Some("主账号"));
    assert_eq!(metadata.tags.as_deref(), Some("高频,团队A"));

    storage
        .delete_account("acc-meta-1")
        .expect("delete account");
    assert!(storage
        .find_account_metadata("acc-meta-1")
        .expect("find metadata after delete")
        .is_none());
}

/// 函数 `storage_can_update_account_status`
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
fn storage_can_update_account_status() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let account = Account {
        id: "acc-1".to_string(),
        label: "main".to_string(),
        issuer: "https://auth.openai.com".to_string(),
        chatgpt_account_id: Some("acct_123".to_string()),
        workspace_id: Some("org_123".to_string()),
        group_name: None,
        sort: 0,
        status: "active".to_string(),
        created_at: now_ts(),
        updated_at: now_ts(),
    };
    storage.insert_account(&account).expect("insert account");

    storage
        .update_account_status("acc-1", "inactive")
        .expect("update status");

    let loaded = storage
        .list_accounts()
        .expect("list accounts")
        .into_iter()
        .find(|acc| acc.id == "acc-1")
        .expect("account exists");

    assert_eq!(loaded.status, "inactive");
}

/// 函数 `storage_updates_account_status_only_when_changed`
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
fn storage_updates_account_status_only_when_changed() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let account = Account {
        id: "acc-conditional-1".to_string(),
        label: "main".to_string(),
        issuer: "https://auth.openai.com".to_string(),
        chatgpt_account_id: Some("acct_123".to_string()),
        workspace_id: Some("org_123".to_string()),
        group_name: None,
        sort: 0,
        status: "active".to_string(),
        created_at: now_ts(),
        updated_at: now_ts(),
    };
    storage.insert_account(&account).expect("insert account");

    let unchanged = storage
        .update_account_status_if_changed("acc-conditional-1", "active")
        .expect("conditional update unchanged");
    assert!(!unchanged);

    let changed = storage
        .update_account_status_if_changed("acc-conditional-1", "inactive")
        .expect("conditional update changed");
    assert!(changed);

    let loaded = storage
        .find_account_by_id("acc-conditional-1")
        .expect("find account")
        .expect("account exists");
    assert_eq!(loaded.status, "inactive");
}

/// 函数 `storage_account_usage_filters_support_sql_pagination`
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
fn storage_account_usage_filters_support_sql_pagination() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let now = now_ts();

    let accounts = [
        ("acc-active-1", "active", Some(10.0), Some(10.0)),
        ("acc-low-1", "active", Some(85.0), Some(85.0)),
        ("acc-inactive-low", "inactive", Some(90.0), Some(90.0)),
        ("acc-healthy-1", "healthy", Some(30.0), Some(30.0)),
        ("acc-no-snapshot", "active", None, None),
    ];

    for (idx, (id, status, primary_used, low_used)) in accounts.iter().enumerate() {
        storage
            .insert_account(&Account {
                id: (*id).to_string(),
                label: format!("Account {idx}"),
                issuer: "https://auth.openai.com".to_string(),
                chatgpt_account_id: None,
                workspace_id: None,
                group_name: None,
                sort: idx as i64,
                status: (*status).to_string(),
                created_at: now + idx as i64,
                updated_at: now + idx as i64,
            })
            .expect("insert account");

        if let Some(used_percent) = primary_used {
            storage
                .insert_usage_snapshot(&UsageSnapshotRecord {
                    account_id: (*id).to_string(),
                    used_percent: Some(*used_percent),
                    window_minutes: Some(300),
                    resets_at: None,
                    secondary_used_percent: Some(low_used.expect("secondary used")),
                    secondary_window_minutes: Some(120),
                    secondary_resets_at: None,
                    credits_json: None,
                    captured_at: now + idx as i64,
                })
                .expect("insert usage snapshot");
        }
    }

    assert_eq!(
        storage
            .account_count_active_available(None, None)
            .expect("count active available"),
        3
    );
    assert_eq!(
        storage
            .account_count_low_quota(None, None)
            .expect("count low quota"),
        2
    );

    let active_page = storage
        .list_accounts_active_available(None, None, Some((0, 2)))
        .expect("list active page");
    let active_ids = active_page
        .iter()
        .map(|account| account.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(active_ids, vec!["acc-active-1", "acc-low-1"]);

    let low_quota_accounts = storage
        .list_accounts_low_quota(None, None, None)
        .expect("list low quota accounts");
    let low_quota_ids = low_quota_accounts
        .iter()
        .map(|account| account.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(low_quota_ids, vec!["acc-low-1", "acc-inactive-low"]);
}

/// 函数 `storage_gateway_candidates_exclude_unavailable_or_missing_token_accounts`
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
fn storage_gateway_candidates_exclude_unavailable_or_missing_token_accounts() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let now = now_ts();

    let accounts = [
        ("acc-ready", "active", 0_i64),
        ("acc-no-snapshot", "active", 1_i64),
        ("acc-exhausted", "active", 2_i64),
        ("acc-partial", "active", 3_i64),
        ("acc-inactive", "inactive", 4_i64),
        ("acc-no-token", "active", 5_i64),
    ];
    for (id, status, sort) in accounts {
        storage
            .insert_account(&Account {
                id: id.to_string(),
                label: id.to_string(),
                issuer: "https://auth.openai.com".to_string(),
                chatgpt_account_id: None,
                workspace_id: None,
                group_name: None,
                sort,
                status: status.to_string(),
                created_at: now + sort,
                updated_at: now + sort,
            })
            .expect("insert account");
    }

    for id in [
        "acc-ready",
        "acc-no-snapshot",
        "acc-exhausted",
        "acc-partial",
        "acc-inactive",
    ] {
        storage
            .insert_token(&Token {
                account_id: id.to_string(),
                id_token: format!("id-{id}"),
                access_token: format!("access-{id}"),
                refresh_token: format!("refresh-{id}"),
                api_key_access_token: None,
                last_refresh: now,
            })
            .expect("insert token");
    }

    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-ready".to_string(),
            used_percent: Some(12.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: None,
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: None,
            captured_at: now,
        })
        .expect("insert ready usage");
    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-exhausted".to_string(),
            used_percent: Some(100.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: None,
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: None,
            captured_at: now,
        })
        .expect("insert exhausted usage");
    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-partial".to_string(),
            used_percent: Some(20.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: Some(10.0),
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: None,
            captured_at: now,
        })
        .expect("insert partial usage");
    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-inactive".to_string(),
            used_percent: Some(10.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: None,
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: None,
            captured_at: now,
        })
        .expect("insert inactive usage");

    let candidates = storage
        .list_gateway_candidates()
        .expect("list gateway candidates");
    let candidate_ids = candidates
        .iter()
        .map(|(account, _)| account.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(candidate_ids, vec!["acc-ready"]);
}

/// 函数 `latest_usage_snapshots_break_ties_by_latest_id`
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
fn latest_usage_snapshots_break_ties_by_latest_id() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let tie_ts = now_ts();

    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-1".to_string(),
            used_percent: Some(10.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: None,
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: None,
            captured_at: tie_ts,
        })
        .expect("insert first snapshot");

    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-1".to_string(),
            used_percent: Some(30.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: None,
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: None,
            captured_at: tie_ts,
        })
        .expect("insert second snapshot with same timestamp");

    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-2".to_string(),
            used_percent: Some(50.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: None,
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: None,
            captured_at: tie_ts - 10,
        })
        .expect("insert snapshot for acc-2");

    let latest = storage
        .latest_usage_snapshots_by_account()
        .expect("read latest snapshots");

    assert_eq!(latest.len(), 2);
    assert_eq!(latest[0].account_id, "acc-1");

    let acc1 = latest
        .iter()
        .find(|item| item.account_id == "acc-1")
        .expect("acc-1 exists");
    assert_eq!(acc1.used_percent, Some(30.0));
}

/// 函数 `request_logs_support_prefixed_query_filters`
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
fn request_logs_support_prefixed_query_filters() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-alpha-extra".to_string()),
            key_id: Some("key-alpha-extra".to_string()),
            account_id: Some("acc-1".to_string()),
            initial_account_id: Some("acc-1".to_string()),
            attempted_account_ids_json: Some(r#"["acc-1"]"#.to_string()),
            request_path: "/v1/responses".to_string(),
            original_path: Some("/v1/chat/completions".to_string()),
            adapted_path: Some("/v1/responses".to_string()),
            method: "POST".to_string(),
            model: Some("gpt-5.1".to_string()),
            reasoning_effort: Some("low".to_string()),
            effective_service_tier: Some("priority".to_string()),
            response_adapter: Some("OpenAIChatCompletionsJson".to_string()),
            upstream_url: Some("https://chatgpt.com/backend-api/codex/v1/responses".to_string()),
            aggregate_api_supplier_name: None,
            aggregate_api_url: None,
            status_code: Some(201),
            duration_ms: Some(320),
            input_tokens: Some(11),
            cached_input_tokens: Some(3),
            output_tokens: Some(7),
            total_tokens: Some(18),
            reasoning_output_tokens: Some(2),
            error: None,
            created_at: now_ts() - 2,
            ..Default::default()
        })
        .expect("insert request log 0");

    storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-alpha".to_string()),
            key_id: Some("key-alpha".to_string()),
            account_id: Some("acc-1".to_string()),
            initial_account_id: Some("acc-1".to_string()),
            attempted_account_ids_json: Some(r#"["acc-1"]"#.to_string()),
            request_path: "/v1/responses".to_string(),
            original_path: Some("/v1/responses".to_string()),
            adapted_path: Some("/v1/responses".to_string()),
            method: "POST".to_string(),
            model: Some("gpt-5.1".to_string()),
            reasoning_effort: Some("low".to_string()),
            response_adapter: Some("Passthrough".to_string()),
            upstream_url: Some("https://chatgpt.com/backend-api/codex/v1/responses".to_string()),
            aggregate_api_supplier_name: None,
            aggregate_api_url: None,
            status_code: Some(200),
            duration_ms: Some(210),
            input_tokens: Some(9),
            cached_input_tokens: Some(1),
            output_tokens: Some(5),
            total_tokens: Some(14),
            reasoning_output_tokens: Some(1),
            error: None,
            created_at: now_ts() - 1,
            ..Default::default()
        })
        .expect("insert request log 1");

    storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-beta".to_string()),
            key_id: Some("key-beta".to_string()),
            account_id: Some("acc-2".to_string()),
            initial_account_id: Some("acc-2".to_string()),
            attempted_account_ids_json: Some(r#"["acc-2"]"#.to_string()),
            request_path: "/v1/models".to_string(),
            original_path: Some("/v1/models".to_string()),
            adapted_path: Some("/v1/models".to_string()),
            method: "GET".to_string(),
            model: Some("gpt-4.1".to_string()),
            reasoning_effort: Some("xhigh".to_string()),
            response_adapter: None,
            upstream_url: Some("https://api.openai.com/v1/models".to_string()),
            aggregate_api_supplier_name: None,
            aggregate_api_url: None,
            status_code: Some(503),
            duration_ms: Some(1800),
            input_tokens: None,
            cached_input_tokens: None,
            output_tokens: None,
            total_tokens: None,
            reasoning_output_tokens: None,
            error: Some("upstream timeout".to_string()),
            created_at: now_ts(),
            ..Default::default()
        })
        .expect("insert request log 2");

    let method_filtered = storage
        .list_request_logs(Some("method:GET"), 100)
        .expect("filter by method");
    assert_eq!(method_filtered.len(), 1);
    assert_eq!(method_filtered[0].method, "GET");

    let status_filtered = storage
        .list_request_logs(Some("status:5xx"), 100)
        .expect("filter by status range");
    assert_eq!(status_filtered.len(), 1);
    assert_eq!(status_filtered[0].status_code, Some(503));

    let key_filtered = storage
        .list_request_logs(Some("key:key-alpha"), 100)
        .expect("filter by key id");
    assert_eq!(key_filtered.len(), 2);

    let key_exact_filtered = storage
        .list_request_logs(Some("key:=key-alpha"), 100)
        .expect("filter by exact key id");
    assert_eq!(key_exact_filtered.len(), 1);
    assert_eq!(key_exact_filtered[0].key_id.as_deref(), Some("key-alpha"));

    let trace_filtered = storage
        .list_request_logs(Some("trace:=trc-alpha"), 100)
        .expect("filter by trace id");
    assert_eq!(trace_filtered.len(), 1);
    assert_eq!(trace_filtered[0].trace_id.as_deref(), Some("trc-alpha"));

    let original_path_filtered = storage
        .list_request_logs(Some("original:=/v1/chat/completions"), 100)
        .expect("filter by original path");
    assert_eq!(original_path_filtered.len(), 1);
    assert_eq!(
        original_path_filtered[0].original_path.as_deref(),
        Some("/v1/chat/completions")
    );

    let adapter_filtered = storage
        .list_request_logs(Some("adapter:=OpenAIChatCompletionsJson"), 100)
        .expect("filter by response adapter");
    assert_eq!(adapter_filtered.len(), 1);
    assert_eq!(
        adapter_filtered[0].response_adapter.as_deref(),
        Some("OpenAIChatCompletionsJson")
    );

    let effective_tier_filtered = storage
        .list_request_logs(Some("effective_tier:=priority"), 100)
        .expect("filter by effective service tier");
    assert_eq!(effective_tier_filtered.len(), 1);
    assert_eq!(
        effective_tier_filtered[0].effective_service_tier.as_deref(),
        Some("priority")
    );

    let fallback_filtered = storage
        .list_request_logs(Some("timeout"), 100)
        .expect("fallback fuzzy query");
    assert_eq!(fallback_filtered.len(), 1);
    assert_eq!(
        fallback_filtered[0].error.as_deref(),
        Some("upstream timeout")
    );
}

/// 函数 `request_log_today_summary_reads_from_token_stats_table`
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
fn request_log_today_summary_reads_from_token_stats_table() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();
    let request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-summary".to_string()),
            key_id: Some("key-summary".to_string()),
            account_id: Some("acc-summary".to_string()),
            initial_account_id: Some("acc-summary".to_string()),
            attempted_account_ids_json: Some(r#"["acc-summary"]"#.to_string()),
            request_path: "/v1/responses".to_string(),
            original_path: Some("/v1/responses".to_string()),
            adapted_path: Some("/v1/responses".to_string()),
            method: "POST".to_string(),
            model: Some("gpt-5.3-codex".to_string()),
            reasoning_effort: Some("high".to_string()),
            response_adapter: Some("Passthrough".to_string()),
            upstream_url: Some("https://chatgpt.com/backend-api/codex/responses".to_string()),
            aggregate_api_supplier_name: None,
            aggregate_api_url: None,
            status_code: Some(200),
            duration_ms: Some(1450),
            input_tokens: None,
            cached_input_tokens: None,
            output_tokens: None,
            total_tokens: None,
            reasoning_output_tokens: None,
            upstream_actual_cost: Some(0.33),
            error: None,
            created_at,
            ..Default::default()
        })
        .expect("insert request log");

    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id,
            key_id: Some("key-summary".to_string()),
            account_id: Some("acc-summary".to_string()),
            model: Some("gpt-5.3-codex".to_string()),
            input_tokens: Some(120),
            cached_input_tokens: Some(80),
            output_tokens: Some(22),
            total_tokens: Some(142),
            reasoning_output_tokens: Some(9),
            created_at,
        })
        .expect("insert token stat");

    let summary = storage
        .summarize_request_logs_between(created_at - 1, created_at + 1)
        .expect("summarize");
    assert_eq!(summary.input_tokens, 120);
    assert_eq!(summary.cached_input_tokens, 80);
    assert_eq!(summary.output_tokens, 22);
    assert_eq!(summary.reasoning_output_tokens, 9);
    assert!((summary.actual_cost_usd - 0.33).abs() < f64::EPSILON);
}

/// 函数 `insert_request_log_with_token_stat_writes_both_tables_in_one_call`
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
fn insert_request_log_with_token_stat_writes_both_tables_in_one_call() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();

    let (request_log_id, token_stat_error) = storage
        .insert_request_log_with_token_stat(
            &RequestLog {
                trace_id: Some("trc-atomic".to_string()),
                key_id: Some("key-atomic".to_string()),
                account_id: Some("acc-atomic".to_string()),
                initial_account_id: Some("acc-atomic".to_string()),
                attempted_account_ids_json: Some(r#"["acc-atomic"]"#.to_string()),
                request_path: "/v1/responses".to_string(),
                original_path: Some("/v1/responses".to_string()),
                adapted_path: Some("/v1/responses".to_string()),
                method: "POST".to_string(),
                model: Some("gpt-5.3-codex".to_string()),
                reasoning_effort: Some("high".to_string()),
                response_adapter: Some("Passthrough".to_string()),
                upstream_url: Some("https://chatgpt.com/backend-api/codex/responses".to_string()),
                aggregate_api_supplier_name: None,
                aggregate_api_url: None,
                status_code: Some(200),
                duration_ms: Some(980),
                input_tokens: None,
                cached_input_tokens: None,
                output_tokens: None,
                total_tokens: None,
                reasoning_output_tokens: None,
                upstream_actual_cost: Some(0.01),
                error: None,
                created_at,
                ..Default::default()
            },
            &RequestTokenStat {
                request_log_id: 0,
                key_id: Some("key-atomic".to_string()),
                account_id: Some("acc-atomic".to_string()),
                model: Some("gpt-5.3-codex".to_string()),
                input_tokens: Some(10),
                cached_input_tokens: Some(2),
                output_tokens: Some(5),
                total_tokens: Some(15),
                reasoning_output_tokens: Some(1),
                created_at,
            },
        )
        .expect("insert request log with token stat");

    assert!(request_log_id > 0);
    assert!(
        token_stat_error.is_none(),
        "token stat insert should succeed: {:?}",
        token_stat_error
    );

    let logs = storage
        .list_request_logs(Some("key:=key-atomic"), 10)
        .expect("list logs");
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].key_id.as_deref(), Some("key-atomic"));
    assert_eq!(logs[0].input_tokens, Some(10));
    assert_eq!(logs[0].cached_input_tokens, Some(2));
    assert_eq!(logs[0].output_tokens, Some(5));
    assert_eq!(logs[0].total_tokens, Some(15));
    assert_eq!(logs[0].reasoning_output_tokens, Some(1));
    assert_eq!(logs[0].upstream_actual_cost, Some(0.01));
}

/// 函数 `clear_request_logs_keeps_token_stats_for_usage_summary`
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
fn clear_request_logs_keeps_token_stats_for_usage_summary() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();
    let request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-clear".to_string()),
            key_id: Some("key-clear".to_string()),
            account_id: Some("acc-clear".to_string()),
            initial_account_id: Some("acc-clear".to_string()),
            attempted_account_ids_json: Some(r#"["acc-clear"]"#.to_string()),
            request_path: "/v1/responses".to_string(),
            original_path: Some("/v1/responses".to_string()),
            adapted_path: Some("/v1/responses".to_string()),
            method: "POST".to_string(),
            model: Some("gpt-5.3-codex".to_string()),
            reasoning_effort: Some("high".to_string()),
            response_adapter: Some("Passthrough".to_string()),
            upstream_url: Some("https://chatgpt.com/backend-api/codex/responses".to_string()),
            aggregate_api_supplier_name: None,
            aggregate_api_url: None,
            status_code: Some(200),
            duration_ms: Some(760),
            input_tokens: None,
            cached_input_tokens: None,
            output_tokens: None,
            total_tokens: None,
            reasoning_output_tokens: None,
            upstream_actual_cost: Some(0.12),
            error: None,
            created_at,
            ..Default::default()
        })
        .expect("insert request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id,
            key_id: Some("key-clear".to_string()),
            account_id: Some("acc-clear".to_string()),
            model: Some("gpt-5.3-codex".to_string()),
            input_tokens: Some(100),
            cached_input_tokens: Some(30),
            output_tokens: Some(20),
            total_tokens: Some(120),
            reasoning_output_tokens: Some(5),
            created_at,
        })
        .expect("insert token stat");

    storage.clear_request_logs().expect("clear request logs");

    let logs = storage.list_request_logs(None, 100).expect("list logs");
    assert!(logs.is_empty(), "request logs should be cleared");

    let summary = storage
        .summarize_request_logs_between(created_at - 1, created_at + 1)
        .expect("summarize");
    assert_eq!(summary.input_tokens, 100);
    assert_eq!(summary.cached_input_tokens, 30);
    assert_eq!(summary.output_tokens, 20);
    assert_eq!(summary.reasoning_output_tokens, 5);
    assert_eq!(summary.actual_cost_usd, 0.0);
}

/// 函数 `request_token_stats_can_summarize_total_tokens_by_key`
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
fn request_token_stats_can_summarize_total_tokens_by_key() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();
    let today_start = created_at - 1;
    let today_end = created_at + 2;

    for (
        index,
        (
            key_id,
            total_tokens,
            input_tokens,
            cached_input_tokens,
            output_tokens,
            upstream_actual_cost,
            current_created_at,
        ),
    ) in [
        (
            "gk_alpha",
            Some(120_i64),
            None,
            None,
            None,
            Some(0.12),
            created_at,
        ),
        (
            "gk_alpha",
            None,
            Some(90_i64),
            Some(30_i64),
            Some(25_i64),
            Some(0.34),
            created_at - 86_400,
        ),
        (
            "gk_beta",
            Some(75_i64),
            None,
            None,
            None,
            Some(0.78),
            created_at,
        ),
        ("", Some(999_i64), None, None, None, Some(9.99), created_at),
    ]
    .into_iter()
    .enumerate()
    {
        let trace_id = format!("trc-by-key-{index}");
        let request_log_id = storage
            .insert_request_log(&RequestLog {
                trace_id: Some(trace_id.clone()),
                aggregate_api_id: Some("agg-by-key".to_string()),
                key_id: if key_id.is_empty() {
                    None
                } else {
                    Some(key_id.to_string())
                },
                request_path: "/v1/responses".to_string(),
                method: "POST".to_string(),
                created_at: current_created_at,
                ..Default::default()
            })
            .expect("insert request log");
        storage
            .insert_request_token_stat(&RequestTokenStat {
                request_log_id,
                key_id: if key_id.is_empty() {
                    None
                } else {
                    Some(key_id.to_string())
                },
                account_id: Some("acc-summary".to_string()),
                model: Some("gpt-5.3-codex".to_string()),
                input_tokens,
                cached_input_tokens,
                output_tokens,
                total_tokens,
                reasoning_output_tokens: Some(0),
                created_at: current_created_at,
            })
            .expect("insert token stat");
        storage
            .update_request_log_sub2api_usage_by_trace_id(
                "agg-by-key",
                trace_id.as_str(),
                upstream_actual_cost,
                None,
                None,
                None,
                current_created_at,
            )
            .expect("sync sub2api usage");
    }

    let summary = storage
        .summarize_request_token_stats_by_key(today_start, today_end)
        .expect("summarize by key");

    assert_eq!(summary.len(), 2);
    assert_eq!(summary[0].key_id, "gk_alpha");
    assert_eq!(summary[0].today_tokens, 120);
    assert_eq!(summary[0].total_tokens, 205);
    assert!((summary[0].today_actual_cost_usd - 0.12).abs() < f64::EPSILON);
    assert!((summary[0].actual_cost_usd - 0.46).abs() < f64::EPSILON);
    assert_eq!(summary[1].key_id, "gk_beta");
    assert_eq!(summary[1].today_tokens, 75);
    assert_eq!(summary[1].total_tokens, 75);
    assert!((summary[1].today_actual_cost_usd - 0.78).abs() < f64::EPSILON);
    assert!((summary[1].actual_cost_usd - 0.78).abs() < f64::EPSILON);
}

#[test]
fn request_token_billable_usage_by_key_excludes_deepseek_and_image() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();

    let cases = [
        (
            "gk_split",
            "gpt-5.6-terra",
            "text",
            None,
            Some(100_i64),
            None,
            None,
            None,
            Some(1.0_f64),
        ),
        (
            "gk_split",
            "DeepSeek-V3",
            "text",
            None,
            Some(50_i64),
            None,
            None,
            None,
            Some(0.5),
        ),
        (
            "gk_split",
            "gpt-image2",
            "image",
            Some(3_i64),
            Some(20_i64),
            None,
            None,
            None,
            Some(0.9),
        ),
        (
            "gk_split",
            "sora-2",
            "video",
            None,
            Some(40_i64),
            None,
            None,
            None,
            Some(0.7),
        ),
        // 中文注释：total_tokens 缺失时按 输入 - 缓存 + 输出 折算，与日统计表口径一致。
        (
            "gk_split",
            "gpt-5.6-terra",
            "text",
            None,
            None,
            Some(40_i64),
            Some(10_i64),
            Some(5_i64),
            Some(0.25),
        ),
        // 中文注释：未记录张数的生图请求按 1 张兜底。
        (
            "gk_other",
            "gpt-image2",
            "image",
            None,
            Some(8_i64),
            None,
            None,
            None,
            Some(0.4),
        ),
    ];

    for (
        index,
        (
            key_id,
            model,
            model_type,
            image_count,
            total_tokens,
            input_tokens,
            cached_input_tokens,
            output_tokens,
            cost,
        ),
    ) in cases.into_iter().enumerate()
    {
        let request_log_id = storage
            .insert_request_log(&RequestLog {
                trace_id: Some(format!("trc-split-{index}")),
                key_id: Some(key_id.to_string()),
                request_path: if model_type == "image" {
                    "/v1/images/generations".to_string()
                } else {
                    "/v1/responses".to_string()
                },
                method: "POST".to_string(),
                model: Some(model.to_string()),
                model_type: Some(model_type.to_string()),
                image_count,
                upstream_actual_cost: cost,
                created_at,
                ..Default::default()
            })
            .expect("insert request log");
        storage
            .insert_request_token_stat(&RequestTokenStat {
                request_log_id,
                key_id: Some(key_id.to_string()),
                account_id: Some("acc-split".to_string()),
                model: Some(model.to_string()),
                input_tokens,
                cached_input_tokens,
                output_tokens,
                total_tokens,
                reasoning_output_tokens: Some(0),
                created_at,
            })
            .expect("insert token stat");
    }

    let splits = storage
        .summarize_request_token_billable_usage_by_key(created_at - 1, created_at + 1)
        .expect("summarize billable usage");
    let split = splits
        .iter()
        .find(|item| item.key_id == "gk_split")
        .expect("gk_split present");
    assert_eq!(split.billable_tokens, 135);
    assert!((split.billable_cost_usd - 1.25).abs() < f64::EPSILON);
    assert!((split.image_cost_usd - 0.9).abs() < f64::EPSILON);
    assert_eq!(split.image_count, 3);

    let other = splits
        .iter()
        .find(|item| item.key_id == "gk_other")
        .expect("gk_other present");
    assert_eq!(other.billable_tokens, 0);
    assert!((other.image_cost_usd - 0.4).abs() < f64::EPSILON);
    assert_eq!(other.image_count, 1);
}

#[test]
fn request_token_daily_stats_updates_with_raw_insert() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();

    let request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-daily-raw".to_string()),
            aggregate_api_id: Some("agg-daily".to_string()),
            key_id: Some("gk_daily".to_string()),
            request_path: "/v1/responses".to_string(),
            method: "POST".to_string(),
            created_at,
            ..Default::default()
        })
        .expect("insert request log");

    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id,
            key_id: Some("gk_daily".to_string()),
            account_id: Some("acc-daily".to_string()),
            model: Some("gpt-5.3-codex".to_string()),
            input_tokens: Some(50),
            cached_input_tokens: Some(10),
            output_tokens: Some(20),
            total_tokens: None,
            reasoning_output_tokens: Some(4),
            created_at,
        })
        .expect("insert raw token stat");

    storage
        .update_request_log_sub2api_usage_by_trace_id(
            "agg-daily",
            "trc-daily-raw",
            Some(0.21),
            None,
            None,
            None,
            created_at,
        )
        .expect("sync sub2api usage");

    let summary = storage
        .summarize_request_token_stats_by_key(created_at - 1, created_at + 1)
        .expect("summarize inserted daily stats");
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].key_id, "gk_daily");
    assert_eq!(summary[0].today_tokens, 60);
    assert_eq!(summary[0].total_tokens, 60);
    assert!((summary[0].today_actual_cost_usd - 0.21).abs() < f64::EPSILON);
    assert!((summary[0].actual_cost_usd - 0.21).abs() < f64::EPSILON);
}

#[test]
fn request_token_daily_model_stats_track_deepseek_tokens() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();
    let yesterday = created_at - 86_400;

    // 中文注释：deepseek 前缀（忽略大小写）都计入 DeepSeek 用量，其他模型不计入。
    let cases = [
        ("deepseek-chat", 100_i64, created_at, "gk_ds"),
        ("DeepSeek-V3", 50_i64, created_at, "gk_ds"),
        ("deepseek-reasoner", 30_i64, yesterday, "gk_ds"),
        ("gpt-5.3-codex", 999_i64, created_at, "gk_other"),
        ("deepseek-coder", 20_i64, created_at, "gk_other"),
    ];
    for (index, (model, total_tokens, stat_created_at, key_id)) in cases.iter().enumerate() {
        let request_log_id = storage
            .insert_request_log(&RequestLog {
                trace_id: Some(format!("trc-model-{index}")),
                aggregate_api_id: Some("agg-model".to_string()),
                key_id: Some(key_id.to_string()),
                request_path: "/v1/responses".to_string(),
                method: "POST".to_string(),
                created_at: *stat_created_at,
                ..Default::default()
            })
            .expect("insert request log");
        storage
            .insert_request_token_stat(&RequestTokenStat {
                request_log_id,
                key_id: Some(key_id.to_string()),
                account_id: Some("acc-model".to_string()),
                model: Some(model.to_string()),
                input_tokens: Some(*total_tokens),
                cached_input_tokens: Some(0),
                output_tokens: Some(0),
                total_tokens: Some(*total_tokens),
                reasoning_output_tokens: Some(0),
                created_at: *stat_created_at,
            })
            .expect("insert token stat");
    }

    let summary = storage
        .summarize_request_token_stats_by_key(created_at - 1, created_at + 1)
        .expect("summarize by key");
    let ds = summary
        .iter()
        .find(|item| item.key_id == "gk_ds")
        .expect("deepseek key summary");
    assert_eq!(ds.today_tokens, 150);
    assert_eq!(ds.total_tokens, 180);
    assert_eq!(ds.today_deepseek_tokens, 150);
    assert_eq!(ds.total_deepseek_tokens, 180);
    let other = summary
        .iter()
        .find(|item| item.key_id == "gk_other")
        .expect("other key summary");
    assert_eq!(other.today_tokens, 1019);
    assert_eq!(other.today_deepseek_tokens, 20);
    assert_eq!(other.total_deepseek_tokens, 20);
}

#[test]
fn sub2api_usage_sync_matches_upstream_client_request_id() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();

    let request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-panel-uuid".to_string()),
            aggregate_api_id: Some("agg-uuid".to_string()),
            key_id: Some("gk_uuid".to_string()),
            request_path: "/v1/chat/completions".to_string(),
            method: "POST".to_string(),
            upstream_client_request_id: Some(
                "d6f0c8a0-1f2e-4b3c-9d4e-5a6b7c8d9e0f".to_string(),
            ),
            created_at,
            ..Default::default()
        })
        .expect("insert request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id,
            key_id: Some("gk_uuid".to_string()),
            account_id: Some("acc-uuid".to_string()),
            model: Some("gpt-5.3-codex".to_string()),
            input_tokens: Some(30),
            cached_input_tokens: None,
            output_tokens: Some(30),
            total_tokens: None,
            reasoning_output_tokens: None,
            created_at,
        })
        .expect("insert token stat");

    // 中文注释：面板自造的 request_id 形如 client:<uuid>，同步剥离前缀后应命中 upstream_client_request_id。
    let matched = storage
        .update_request_log_sub2api_usage_by_trace_id(
            "agg-uuid",
            "d6f0c8a0-1f2e-4b3c-9d4e-5a6b7c8d9e0f",
            Some(0.33),
            Some(0.4),
            Some(1200),
            Some(300),
            created_at,
        )
        .expect("sync by upstream client request id");
    assert_eq!(matched, 1);

    let summary = storage
        .summarize_request_token_stats_by_key(created_at - 1, created_at + 1)
        .expect("summarize by key");
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].key_id, "gk_uuid");
    assert!((summary[0].today_actual_cost_usd - 0.33).abs() < f64::EPSILON);
    assert!((summary[0].actual_cost_usd - 0.33).abs() < f64::EPSILON);
}

#[test]
fn request_token_stats_prune_old_raw_rows_keeps_daily_summary_totals() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    let now = 200_i64 * 24 * 60 * 60;
    let old_created_at = now - 100 * 24 * 60 * 60;
    let recent_created_at = now - 10 * 24 * 60 * 60;

    let old_request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-retained-old".to_string()),
            aggregate_api_id: Some("agg-retained".to_string()),
            key_id: Some("gk_retained".to_string()),
            request_path: "/v1/responses".to_string(),
            method: "POST".to_string(),
            created_at: old_created_at,
            ..Default::default()
        })
        .expect("insert old request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id: old_request_log_id,
            key_id: Some("gk_retained".to_string()),
            account_id: Some("acc-retained".to_string()),
            model: Some("gpt-5.3-codex".to_string()),
            input_tokens: None,
            cached_input_tokens: None,
            output_tokens: None,
            total_tokens: Some(120),
            reasoning_output_tokens: Some(2),
            created_at: old_created_at,
        })
        .expect("insert old token stat");
    storage
        .update_request_log_sub2api_usage_by_trace_id(
            "agg-retained",
            "trc-retained-old",
            Some(0.12),
            None,
            None,
            None,
            old_created_at,
        )
        .expect("sync old sub2api usage");
    let recent_request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-retained-recent".to_string()),
            aggregate_api_id: Some("agg-retained".to_string()),
            key_id: Some("gk_retained".to_string()),
            request_path: "/v1/responses".to_string(),
            method: "POST".to_string(),
            created_at: recent_created_at,
            ..Default::default()
        })
        .expect("insert recent request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id: recent_request_log_id,
            key_id: Some("gk_retained".to_string()),
            account_id: Some("acc-retained".to_string()),
            model: Some("gpt-5.3-codex".to_string()),
            input_tokens: None,
            cached_input_tokens: None,
            output_tokens: None,
            total_tokens: Some(75),
            reasoning_output_tokens: Some(1),
            created_at: recent_created_at,
        })
        .expect("insert recent token stat");
    storage
        .update_request_log_sub2api_usage_by_trace_id(
            "agg-retained",
            "trc-retained-recent",
            Some(0.34),
            None,
            None,
            None,
            recent_created_at,
        )
        .expect("sync recent sub2api usage");

    let deleted = storage
        .maintain_request_token_stats(now)
        .expect("prune old token stats");
    assert_eq!(deleted, 1);

    let recent_day_start = recent_created_at - 1;
    let recent_day_end = recent_created_at + 1;
    let summary = storage
        .summarize_request_token_stats_by_key(recent_day_start, recent_day_end)
        .expect("summarize by key after prune");
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].key_id, "gk_retained");
    assert_eq!(summary[0].today_tokens, 75);
    assert_eq!(summary[0].total_tokens, 195);
    assert!((summary[0].today_actual_cost_usd - 0.34).abs() < f64::EPSILON);
    assert!((summary[0].actual_cost_usd - 0.46).abs() < f64::EPSILON);
}

#[test]
fn request_token_daily_stats_accumulates_cost_delta_on_repeated_sync() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();

    let request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-daily-delta".to_string()),
            aggregate_api_id: Some("agg-delta".to_string()),
            key_id: Some("gk_delta".to_string()),
            request_path: "/v1/responses".to_string(),
            method: "POST".to_string(),
            created_at,
            ..Default::default()
        })
        .expect("insert request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id,
            key_id: Some("gk_delta".to_string()),
            account_id: Some("acc-delta".to_string()),
            model: Some("gpt-5.3-codex".to_string()),
            input_tokens: None,
            cached_input_tokens: None,
            output_tokens: None,
            total_tokens: Some(40),
            reasoning_output_tokens: None,
            created_at,
        })
        .expect("insert token stat");

    let sync = |cost: f64| {
        storage
            .update_request_log_sub2api_usage_by_trace_id(
                "agg-delta",
                "trc-daily-delta",
                Some(cost),
                None,
                None,
                None,
                created_at,
            )
            .expect("sync sub2api usage");
    };
    let cost_for = |storage: &Storage| {
        storage
            .summarize_request_token_stats_by_key(created_at - 1, created_at + 1)
            .expect("summarize daily stats")
    };

    sync(0.5);
    let summary = cost_for(&storage);
    assert!((summary[0].actual_cost_usd - 0.5).abs() < f64::EPSILON);

    sync(0.5);
    let summary = cost_for(&storage);
    assert!((summary[0].actual_cost_usd - 0.5).abs() < f64::EPSILON);

    sync(0.8);
    let summary = cost_for(&storage);
    assert!((summary[0].actual_cost_usd - 0.8).abs() < f64::EPSILON);
    assert_eq!(summary[0].total_tokens, 40);
}

#[test]
fn request_token_daily_stats_records_cost_for_log_without_token_stat() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();

    storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-daily-no-stat".to_string()),
            aggregate_api_id: Some("agg-no-stat".to_string()),
            key_id: Some("gk_no_stat".to_string()),
            request_path: "/v1/responses".to_string(),
            method: "POST".to_string(),
            created_at,
            ..Default::default()
        })
        .expect("insert request log");

    storage
        .update_request_log_sub2api_usage_by_trace_id(
            "agg-no-stat",
            "trc-daily-no-stat",
            Some(0.25),
            None,
            None,
            None,
            created_at,
        )
        .expect("sync sub2api usage");

    let summary = storage
        .summarize_request_token_stats_by_key(created_at - 1, created_at + 1)
        .expect("summarize daily stats");
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].key_id, "gk_no_stat");
    assert_eq!(summary[0].today_tokens, 0);
    assert_eq!(summary[0].total_tokens, 0);
    assert!((summary[0].today_actual_cost_usd - 0.25).abs() < f64::EPSILON);
    assert!((summary[0].actual_cost_usd - 0.25).abs() < f64::EPSILON);
}

/// 函数 `usage_snapshots_can_prune_history_per_account`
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
fn usage_snapshots_can_prune_history_per_account() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let now = now_ts();

    for offset in 0..5 {
        storage
            .insert_usage_snapshot(&UsageSnapshotRecord {
                account_id: "acc-prune-1".to_string(),
                used_percent: Some(10.0 + offset as f64),
                window_minutes: Some(300),
                resets_at: None,
                secondary_used_percent: None,
                secondary_window_minutes: None,
                secondary_resets_at: None,
                credits_json: None,
                captured_at: now + offset,
            })
            .expect("insert acc-prune-1 snapshot");
    }

    storage
        .insert_usage_snapshot(&UsageSnapshotRecord {
            account_id: "acc-prune-2".to_string(),
            used_percent: Some(30.0),
            window_minutes: Some(300),
            resets_at: None,
            secondary_used_percent: None,
            secondary_window_minutes: None,
            secondary_resets_at: None,
            credits_json: None,
            captured_at: now,
        })
        .expect("insert acc-prune-2 snapshot");

    let deleted = storage
        .prune_usage_snapshots_for_account("acc-prune-1", 2)
        .expect("prune snapshots");
    assert_eq!(deleted, 3);

    let kept = storage
        .usage_snapshot_count_for_account("acc-prune-1")
        .expect("count kept");
    assert_eq!(kept, 2);

    let untouched = storage
        .usage_snapshot_count_for_account("acc-prune-2")
        .expect("count untouched");
    assert_eq!(untouched, 1);
}

/// 函数 `storage_api_keys_include_profile_fields`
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
fn storage_api_keys_include_profile_fields() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    storage
        .insert_api_key(&ApiKey {
            id: "key-1".to_string(),
            name: Some("main".to_string()),
            group_name: Some("生产".to_string()),
            model_slug: Some("claude-sonnet-4".to_string()),
            reasoning_effort: Some("medium".to_string()),
            service_tier: Some("fast".to_string()),
            rotation_strategy: "account_rotation".to_string(),
            aggregate_api_id: None,
            aggregate_api_url: None,
            client_type: "claude_code".to_string(),
            protocol_type: "anthropic_native".to_string(),
            auth_scheme: "x_api_key".to_string(),
            upstream_base_url: Some("https://api.anthropic.com".to_string()),
            static_headers_json: Some("{\"anthropic-version\":\"2023-06-01\"}".to_string()),
            key_hash: "hash-1".to_string(),
            allowed_models: Vec::new(),
            status: "active".to_string(),
            created_at: now_ts(),
            last_used_at: None,
        })
        .expect("insert key");

    let key = storage
        .list_api_keys()
        .expect("list keys")
        .into_iter()
        .find(|item| item.id == "key-1")
        .expect("key exists");
    assert_eq!(key.client_type, "claude_code");
    assert_eq!(key.protocol_type, "anthropic_native");
    assert_eq!(key.auth_scheme, "x_api_key");
    assert_eq!(key.model_slug.as_deref(), Some("claude-sonnet-4"));
    assert_eq!(key.service_tier.as_deref(), Some("fast"));
    assert_eq!(key.group_name.as_deref(), Some("生产"));
}

/// 函数 `storage_api_key_allowed_models_roundtrip`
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
fn storage_api_key_allowed_models_roundtrip() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    storage
        .insert_api_key(&ApiKey {
            id: "key-allowed-models".to_string(),
            name: Some("restricted".to_string()),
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
            allowed_models: vec!["gpt-5".to_string()],
            key_hash: "hash-allowed-models".to_string(),
            status: "active".to_string(),
            created_at: now_ts(),
            last_used_at: None,
        })
        .expect("insert key");

    let key = storage
        .list_api_keys()
        .expect("list keys")
        .into_iter()
        .find(|item| item.id == "key-allowed-models")
        .expect("key exists");
    assert_eq!(key.allowed_models, vec!["gpt-5".to_string()]);

    storage
        .update_api_key_allowed_models(
            "key-allowed-models",
            &["gpt-5.4".to_string(), " GPT-5.4 ".to_string(), String::new()],
        )
        .expect("update allowed models");
    let key = storage
        .find_api_key_by_id("key-allowed-models")
        .expect("find key")
        .expect("key exists");
    assert_eq!(
        key.allowed_models,
        vec!["gpt-5.4".to_string(), "GPT-5.4".to_string()]
    );

    storage
        .update_api_key_allowed_models("key-allowed-models", &[])
        .expect("clear allowed models");
    let key = storage
        .find_api_key_by_id("key-allowed-models")
        .expect("find key")
        .expect("key exists");
    assert!(key.allowed_models.is_empty());
}

/// 函数 `storage_can_roundtrip_api_key_secret`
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
fn storage_can_roundtrip_api_key_secret() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    storage
        .insert_api_key(&ApiKey {
            id: "key-secret-1".to_string(),
            name: Some("secret".to_string()),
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
            key_hash: "hash-secret-1".to_string(),
            allowed_models: Vec::new(),
            status: "active".to_string(),
            created_at: now_ts(),
            last_used_at: None,
        })
        .expect("insert key");

    storage
        .upsert_api_key_secret("key-secret-1", "sk-secret-value")
        .expect("upsert secret");

    let loaded = storage
        .find_api_key_secret_by_id("key-secret-1")
        .expect("load secret");
    assert_eq!(loaded.as_deref(), Some("sk-secret-value"));

    storage.delete_api_key("key-secret-1").expect("delete key");
    let removed = storage
        .find_api_key_secret_by_id("key-secret-1")
        .expect("load removed secret");
    assert!(removed.is_none());
}

/// 函数 `request_log_image_results_round_trip_through_storage`
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn request_log_image_results_round_trip_through_storage() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let image_results_json = r#"[{"storageKey":"trc-image/0.png","mimeType":"image/png","byteLength":12}]"#;

    storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-image".to_string()),
            request_path: "/v1/images/generations".to_string(),
            method: "POST".to_string(),
            model_type: Some("image".to_string()),
            image_results_json: Some(image_results_json.to_string()),
            created_at: now_ts(),
            ..Default::default()
        })
        .expect("insert image request log");

    let logs = storage
        .list_request_logs(None, 20)
        .expect("list request logs");

    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].image_results_json.as_deref(), Some(image_results_json));
}

/// 函数 `sub2api_accounts_stay_ordered_by_created_at_after_sync`
///
/// # 参数
/// 无
///
/// # 返回
/// 无
#[test]
fn sub2api_accounts_stay_ordered_by_created_at_after_sync() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let now = now_ts();
    let older_id = format!("sub2api_{}_1", now - 3600);
    let newer_id = format!("sub2api_{}_2", now);

    storage
        .upsert_sub2api_account(&older_id, "https://old.example.com", "old-token", Some("old-refresh"), None, Some("TestAgent/1.0"))
        .expect("upsert older account");
    storage
        .upsert_sub2api_account(&newer_id, "https://new.example.com", "new-token", Some("new-refresh"), None, None)
        .expect("upsert newer account");

    // 中文注释：同步与刷新会更新 updated_at，列表顺序应保持不变。
    storage
        .update_sub2api_account_sync(&older_id, Some("旧账户"), None, Some(1.0), Some(0.5), None, Some(1), "success", None)
        .expect("update older account sync");
    storage
        .update_sub2api_account_tokens(&newer_id, "rotated-token", Some("rotated-refresh"), Some(now + 7200))
        .expect("rotate newer account token");

    let accounts = storage.list_sub2api_accounts().expect("list accounts");
    assert_eq!(accounts.len(), 2);
    assert_eq!(accounts[0].id, older_id);
    assert_eq!(accounts[1].id, newer_id);
    assert!(accounts[0].created_at.is_some());
    assert!(accounts[0].created_at <= accounts[1].created_at);
    assert_eq!(accounts[0].account_name.as_deref(), Some("旧账户"));
    assert_eq!(accounts[1].auth_token, "rotated-token");
    assert_eq!(accounts[1].refresh_token.as_deref(), Some("rotated-refresh"));
    assert_eq!(accounts[1].token_expires_at, Some(now + 7200));
    assert_eq!(accounts[0].user_agent.as_deref(), Some("TestAgent/1.0"));
}

#[test]
fn sub2api_usage_batch_backfill_matches_every_record() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();

    for index in 0..5 {
        storage
            .insert_request_log(&RequestLog {
                trace_id: Some(format!("trc-batch-{index}")),
                aggregate_api_id: Some("agg-batch".to_string()),
                key_id: Some("gk_batch".to_string()),
                request_path: "/v1/responses".to_string(),
                method: "POST".to_string(),
                created_at: created_at + index as i64,
                ..Default::default()
            })
            .expect("insert request log");
    }

    let updates = (0..5)
        .map(|index| Sub2ApiUsageUpdate {
            trace_id: format!("trc-batch-{index}"),
            actual_cost: Some(0.1 * (index as f64 + 1.0)),
            total_cost: Some(0.2),
            duration_ms: Some(100),
            first_response_ms: Some(20),
            synced_at: created_at,
        })
        .collect::<Vec<_>>();

    let matched = storage
        .update_request_log_sub2api_usage_batch("agg-batch", updates.as_slice())
        .expect("batch backfill");
    assert_eq!(matched.matched, 5);
    assert_eq!(matched.newly_filled, 5);

    let summary = storage
        .summarize_request_log_upstream_actual_cost_by_key(created_at - 1, created_at + 10)
        .expect("summarize by key");
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].request_count, 5);
    assert!((summary[0].actual_cost - 1.5).abs() < 1e-9);
}

/// 批量回填必须逐条提交事务：整页共用一个事务会在 WAL 下长时间持有写锁，
/// 网关写请求日志等不到锁就会失败（曾导致线上数据库持续被锁）。
#[test]
fn sub2api_usage_batch_backfill_is_idempotent_on_repeated_sync() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");
    let created_at = now_ts();

    let request_log_id = storage
        .insert_request_log(&RequestLog {
            trace_id: Some("trc-repeat".to_string()),
            aggregate_api_id: Some("agg-repeat".to_string()),
            key_id: Some("gk_repeat".to_string()),
            request_path: "/v1/responses".to_string(),
            method: "POST".to_string(),
            created_at,
            ..Default::default()
        })
        .expect("insert request log");
    storage
        .insert_request_token_stat(&RequestTokenStat {
            request_log_id,
            key_id: Some("gk_repeat".to_string()),
            account_id: Some("acc-repeat".to_string()),
            model: Some("gpt-5.3-codex".to_string()),
            input_tokens: None,
            cached_input_tokens: None,
            output_tokens: Some(10),
            total_tokens: Some(10),
            reasoning_output_tokens: None,
            created_at,
        })
        .expect("insert token stat");

    let update = Sub2ApiUsageUpdate {
        trace_id: "trc-repeat".to_string(),
        actual_cost: Some(0.4),
        total_cost: None,
        duration_ms: None,
        first_response_ms: None,
        synced_at: created_at,
    };
    for _ in 0..3 {
        storage
            .update_request_log_sub2api_usage_batch("agg-repeat", std::slice::from_ref(&update))
            .expect("batch backfill");
    }

    // 中文注释：重复同步只按差额累加一次，不能把日统计表刷成多倍。
    let summary = storage
        .summarize_request_token_stats_by_key(created_at - 1, created_at + 1)
        .expect("summarize by key");
    assert_eq!(summary.len(), 1);
    assert!((summary[0].actual_cost_usd - 0.4).abs() < 1e-9);
}

#[test]
fn usage_sync_status_is_persisted_without_credential_row() {
    let storage = Storage::open_in_memory().expect("open in memory");
    storage.init().expect("init schema");

    // 中文注释：绑定 Sub2API 账号的供应商没有凭证行，状态必须仍能查到，否则 429 之类失败完全静默。
    storage
        .record_aggregate_api_usage_sync_status("agg-status", "failed", Some("HTTP 429"))
        .expect("record status");

    let statuses = storage
        .list_aggregate_api_usage_sync_statuses()
        .expect("list statuses");
    let status = statuses
        .iter()
        .find(|item| item.aggregate_api_id == "agg-status")
        .expect("status row");
    assert_eq!(status.last_sync_status.as_deref(), Some("failed"));
    assert_eq!(status.last_sync_error.as_deref(), Some("HTTP 429"));
    assert!(status.last_sync_at.is_some());
}
