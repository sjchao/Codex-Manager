use crate::storage::{QoderMember, QoderSyncState, QoderUsageEvent, Storage};

fn usage_event(event_id: &str, model_tier: &str, credits: f64) -> QoderUsageEvent {
    QoderUsageEvent {
        event_id: event_id.to_string(),
        member_id: Some("mem_1".to_string()),
        user_id: Some("u_1".to_string()),
        user_email: Some("member@example.com".to_string()),
        source: Some("Qoder".to_string()),
        operation: Some("Agent".to_string()),
        model_tier: Some(model_tier.to_string()),
        credits,
        cost: Some(0.1),
        occurred_at: 1_790_000_000_000,
        day: "2026-10-10".to_string(),
        synced_at: 1_790_000_000,
        resource_sources: Some("seat_subscription".to_string()),
    }
}

fn member(member_id: &str, name: &str) -> QoderMember {
    QoderMember {
        member_id: member_id.to_string(),
        user_id: None,
        name: Some(name.to_string()),
        email: None,
        role: Some("org_member".to_string()),
        status: Some("ENABLED".to_string()),
        joined_at: None,
        deleted_at: None,
        synced_at: 1_790_000_000,
        plan_used: None,
        plan_limit: None,
        resource_package_used: None,
        resource_package_limit: None,
        total_used: None,
        total_limit: None,
        shared_used: None,
        shared_limit: None,
        quota_unit: None,
        quota_status: None,
        last_reset_at: None,
        next_reset_at: None,
        quota_synced_at: None,
    }
}

#[test]
fn prune_removes_members_absent_from_latest_sync() {
    let storage = Storage::open_in_memory().expect("open");
    storage.init().expect("init");

    storage
        .upsert_qoder_members(&[member("mem_1", "在职"), member("mem_2", "已删除")])
        .expect("upsert");
    assert_eq!(storage.count_qoder_members().expect("count"), 2);

    let removed = storage
        .prune_qoder_members(&["mem_1".to_string()])
        .expect("prune");
    assert_eq!(removed, 1);
    assert_eq!(storage.count_qoder_members().expect("count"), 1);
    let names = storage
        .list_qoder_members()
        .expect("list")
        .into_iter()
        .map(|item| item.name.unwrap_or_default())
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["在职".to_string()]);
}

#[test]
fn cycle_usage_is_not_capped_by_quota_limits() {
    let storage = Storage::open_in_memory().expect("open");
    storage.init().expect("init");

    let mut seat = usage_event("evt_seat", "Ultimate", 3000.0);
    seat.resource_sources = Some("seat_subscription".to_string());
    let mut shared = usage_event("evt_shared", "Ultimate", 4399.02);
    shared.resource_sources = Some("organization_shared".to_string());
    let mut outside = usage_event("evt_old", "Ultimate", 999.0);
    outside.occurred_at = 1_700_000_000_000;
    storage
        .upsert_qoder_usage_events(&[seat, shared, outside])
        .expect("upsert");

    let rows = storage
        .qoder_member_cycle_usage(&[("mem_1".to_string(), 1_780_000_000_000)], 1_800_000_000_000)
        .expect("cycle usage");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].member_id, "mem_1");
    // 共享资源包限额调到 100 后，官方额度接口只报 100；事件聚合应还原真实消耗
    assert!((rows[0].credits - 7399.02).abs() < 1e-6);
    assert!((rows[0].shared_credits - 4399.02).abs() < 1e-6);
    assert_eq!(rows[0].events, 2);

    // 周期起点晚于事件时不应计入
    let rows = storage
        .qoder_member_cycle_usage(&[("mem_1".to_string(), 1_795_000_000_000)], 1_800_000_000_000)
        .expect("cycle usage");
    assert!(rows.is_empty());
}

#[test]
fn upsert_usage_events_overwrites_revised_values() {
    let storage = Storage::open_in_memory().expect("open");
    storage.init().expect("init");

    let written = storage
        .upsert_qoder_usage_events(&[usage_event("evt_1", "Auto", 1.0)])
        .expect("first upsert");
    assert_eq!(written, 1);

    // 模拟官方事后修正：同一事件被重归类为具体模型并重算积分
    let written = storage
        .upsert_qoder_usage_events(&[usage_event("evt_1", "DeepSeek-Flash", 9.5)])
        .expect("second upsert");
    assert_eq!(written, 1);
    assert_eq!(storage.count_qoder_usage_events().expect("count"), 1);
    assert_eq!(
        storage
            .qoder_usage_totals("2026-10-10", "2026-10-10", None)
            .expect("totals"),
        (9.5, 1)
    );

    let models = storage
        .qoder_model_usage("2026-10-10", "2026-10-10", None)
        .expect("model usage");
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].model_tier.as_deref(), Some("DeepSeek-Flash"));
    assert_eq!(models[0].credits, 9.5);
}

#[test]
fn sync_state_roundtrips_shared_package_totals() {
    let storage = Storage::open_in_memory().expect("open");
    storage.init().expect("init");

    storage
        .save_qoder_sync_state(&QoderSyncState {
            last_sync_at: Some(1_790_000_000),
            last_sync_status: Some("success".to_string()),
            last_sync_error: None,
            covered_until: Some(1_790_000_000_000),
            backfill_from: Some(1_780_000_000_000),
            last_event_at: Some(1_790_000_000_000),
            updated_at: 1_790_000_000,
            shared_package_limit: Some(3000.0),
            shared_package_remaining: Some(2200.0),
            shared_package_synced_at: Some(1_790_000_001),
        })
        .expect("save sync state");

    let state = storage
        .get_qoder_sync_state()
        .expect("get sync state")
        .expect("state exists");
    assert_eq!(state.shared_package_limit, Some(3000.0));
    assert_eq!(state.shared_package_remaining, Some(2200.0));
    assert_eq!(state.shared_package_synced_at, Some(1_790_000_001));
}
