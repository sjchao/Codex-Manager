use rusqlite::{Connection, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

mod account_metadata;
mod accounts;
mod aggregate_apis;
mod api_keys;
mod conversation_bindings;
mod events;
mod gateway_error_logs;
mod maintenance;
mod model_options;
mod plugins;
mod qoder;
mod request_log_query;
mod request_logs;
mod request_token_stats;
mod settings;
mod tokens;
mod usage;

pub use aggregate_apis::{normalize_allowed_api_key_ids, normalize_supported_models};
pub use request_logs::{Sub2ApiUsageBatchResult, Sub2ApiUsageUpdate};
pub use api_keys::{normalize_allowed_models, normalize_excluded_aggregate_api_ids};
pub use qoder::{
    QoderBucketUsageRow, QoderMember, QoderMemberCycleUsageRow, QoderMemberQuota,
    QoderMemberUsageRow, QoderModelUsageRow, QoderSyncState, QoderUsageEvent,
};

#[derive(Debug, Clone)]
pub struct Account {
    pub id: String,
    pub label: String,
    pub issuer: String,
    pub chatgpt_account_id: Option<String>,
    pub workspace_id: Option<String>,
    pub group_name: Option<String>,
    pub sort: i64,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct AccountMetadata {
    pub account_id: String,
    pub note: Option<String>,
    pub tags: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub account_id: String,
    pub id_token: String,
    pub access_token: String,
    pub refresh_token: String,
    pub api_key_access_token: Option<String>,
    pub last_refresh: i64,
}

#[derive(Debug, Clone)]
pub struct LoginSession {
    pub login_id: String,
    pub code_verifier: String,
    pub state: String,
    pub status: String,
    pub error: Option<String>,
    pub workspace_id: Option<String>,
    pub note: Option<String>,
    pub tags: Option<String>,
    pub group_name: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct UsageSnapshotRecord {
    pub account_id: String,
    pub used_percent: Option<f64>,
    pub window_minutes: Option<i64>,
    pub resets_at: Option<i64>,
    pub secondary_used_percent: Option<f64>,
    pub secondary_window_minutes: Option<i64>,
    pub secondary_resets_at: Option<i64>,
    pub credits_json: Option<String>,
    pub captured_at: i64,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub account_id: Option<String>,
    pub event_type: String,
    pub message: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct ConversationBinding {
    pub platform_key_hash: String,
    pub conversation_id: String,
    pub account_id: String,
    pub thread_epoch: i64,
    pub thread_anchor: String,
    pub status: String,
    pub last_model: Option<String>,
    pub last_switch_reason: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_used_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct RequestLog {
    pub trace_id: Option<String>,
    pub key_id: Option<String>,
    pub account_id: Option<String>,
    pub initial_account_id: Option<String>,
    pub attempted_account_ids_json: Option<String>,
    pub initial_aggregate_api_id: Option<String>,
    pub aggregate_api_id: Option<String>,
    pub attempted_aggregate_api_ids_json: Option<String>,
    pub aggregate_api_attempt_failures_json: Option<String>,
    pub request_path: String,
    pub original_path: Option<String>,
    pub adapted_path: Option<String>,
    pub method: String,
    pub request_type: Option<String>,
    pub model: Option<String>,
    pub model_type: Option<String>,
    pub image_count: Option<i64>,
    pub image_size: Option<String>,
    pub image_results_json: Option<String>,
    pub reasoning_effort: Option<String>,
    pub service_tier: Option<String>,
    pub effective_service_tier: Option<String>,
    pub response_adapter: Option<String>,
    pub upstream_url: Option<String>,
    pub aggregate_api_supplier_name: Option<String>,
    pub aggregate_api_url: Option<String>,
    pub status_code: Option<i64>,
    pub duration_ms: Option<i64>,
    pub first_response_ms: Option<i64>,
    pub queue_wait_ms: Option<i64>,
    pub upstream_actual_cost: Option<f64>,
    pub upstream_total_cost: Option<f64>,
    pub upstream_duration_ms: Option<i64>,
    pub upstream_first_response_ms: Option<i64>,
    pub upstream_usage_synced_at: Option<i64>,
    pub upstream_client_request_id: Option<String>,
    pub input_tokens: Option<i64>,
    pub cached_input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    pub reasoning_output_tokens: Option<i64>,
    pub error: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct RequestTokenStat {
    pub request_log_id: i64,
    pub key_id: Option<String>,
    pub account_id: Option<String>,
    pub model: Option<String>,
    pub input_tokens: Option<i64>,
    pub cached_input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    pub reasoning_output_tokens: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct RequestLogTodaySummary {
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub reasoning_output_tokens: i64,
    pub actual_cost_usd: f64,
}

#[derive(Debug, Clone)]
pub struct RequestLogQuerySummary {
    pub count: i64,
    pub success_count: i64,
    pub error_count: i64,
    pub total_tokens: i64,
    pub actual_cost_usd: f64,
}

#[derive(Debug, Clone, Default)]
pub struct GatewayErrorLog {
    pub trace_id: Option<String>,
    pub key_id: Option<String>,
    pub account_id: Option<String>,
    pub request_path: String,
    pub method: String,
    pub stage: String,
    pub error_kind: Option<String>,
    pub upstream_url: Option<String>,
    pub cf_ray: Option<String>,
    pub status_code: Option<i64>,
    pub compression_enabled: bool,
    pub compression_retry_attempted: bool,
    pub message: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct ApiKeyTokenUsageSummary {
    pub key_id: String,
    pub today_tokens: i64,
    pub total_tokens: i64,
    pub today_actual_cost_usd: f64,
    pub actual_cost_usd: f64,
    pub today_deepseek_tokens: i64,
    pub total_deepseek_tokens: i64,
}

/// 时间窗口内按平台密钥拆分的用量：`billable_*` 只算按 token 计费的文本请求，
/// 已排除 DeepSeek（单独按官网价估算）与生图/视频（按张数或时长计费，不按 token）。
#[derive(Debug, Clone)]
pub struct ApiKeyBillableUsageSplit {
    pub key_id: String,
    pub billable_tokens: i64,
    pub billable_cost_usd: f64,
    pub image_cost_usd: f64,
    pub image_count: i64,
}

#[derive(Debug, Clone)]
pub struct ApiKey {
    pub id: String,
    pub name: Option<String>,
    pub group_name: Option<String>,
    pub model_slug: Option<String>,
    pub reasoning_effort: Option<String>,
    pub service_tier: Option<String>,
    pub rotation_strategy: String,
    pub aggregate_api_id: Option<String>,
    pub aggregate_api_url: Option<String>,
    pub client_type: String,
    pub protocol_type: String,
    pub auth_scheme: String,
    pub upstream_base_url: Option<String>,
    pub static_headers_json: Option<String>,
    pub allowed_models: Vec<String>,
    pub key_hash: String,
    pub status: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AggregateModelMapping {
    /// 上游模型ID
    pub upstream: String,
    /// 对外模型名
    pub exposed: String,
    /// 是否在模型列表同时显示原始上游ID
    #[serde(default)]
    pub show_original: bool,
}

#[derive(Debug, Clone)]
pub struct AggregateApi {
    pub id: String,
    pub provider_type: String,
    pub supported_models: Vec<String>,
    /// 模型映射条目（上游模型ID -> 对外模型名），匹配严格区分大小写。
    pub model_mapping: Vec<AggregateModelMapping>,
    pub supplier_name: Option<String>,
    pub sort: i64,
    pub url: String,
    pub auth_type: String,
    pub auth_params_json: Option<String>,
    pub request_compression: Option<String>,
    pub action: Option<String>,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_test_at: Option<i64>,
    pub last_test_status: Option<String>,
    pub last_test_error: Option<String>,
    pub sub2api_account_id: Option<String>,
    pub active_time_start: Option<String>,
    pub active_time_end: Option<String>,
    /// 仅开放给这些平台密钥；为空表示对所有平台密钥开放。
    pub allowed_api_key_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Sub2ApiAccount {
    pub id: String,
    pub base_url: String,
    pub auth_token: String,
    pub refresh_token: Option<String>,
    pub token_expires_at: Option<i64>,
    pub user_agent: Option<String>,
    pub account_name: Option<String>,
    pub account_email: Option<String>,
    pub balance: Option<f64>,
    pub today_actual_cost: Option<f64>,
    pub today_total_cost: Option<f64>,
    pub today_request_count: Option<i64>,
    pub created_at: Option<i64>,
    pub updated_at: i64,
    pub last_sync_at: Option<i64>,
    pub last_sync_status: Option<String>,
    pub last_sync_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Sub2ApiAccountSummary {
    pub id: String,
    pub base_url: String,
    pub token_expires_at: Option<i64>,
    pub user_agent: Option<String>,
    pub account_name: Option<String>,
    pub account_email: Option<String>,
    pub balance: Option<f64>,
    pub today_actual_cost: Option<f64>,
    pub today_total_cost: Option<f64>,
    pub today_request_count: Option<i64>,
    pub updated_at: i64,
    pub last_sync_at: Option<i64>,
    pub last_sync_status: Option<String>,
    pub last_sync_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AggregateApiUsageCredential {
    pub aggregate_api_id: String,
    pub auth_token: String,
    pub refresh_token: Option<String>,
    pub token_expires_at: Option<i64>,
    pub updated_at: i64,
    pub last_sync_at: Option<i64>,
    pub last_sync_status: Option<String>,
    pub last_sync_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AggregateApiUsageSyncStatus {
    pub aggregate_api_id: String,
    pub configured: bool,
    pub last_sync_at: Option<i64>,
    pub last_sync_status: Option<String>,
    pub last_sync_error: Option<String>,
}

/// 逐条成本回填的断点：记录已成功同步到的上游时间窗，避免高负载下重复翻页。
#[derive(Debug, Clone, Default)]
pub struct AggregateApiUsageSyncCursor {
    pub aggregate_api_id: String,
    pub window_start_date: String,
    pub window_end_date: String,
    pub last_recorded_at: Option<i64>,
    pub pages_synced: i64,
    pub records_synced: i64,
    pub completed_at: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct AggregateApiDailyUsage {
    pub aggregate_api_id: String,
    pub usage_date: String,
    pub actual_cost: f64,
    pub total_cost: Option<f64>,
    pub request_count: Option<i64>,
    pub synced_at: i64,
}

#[derive(Debug, Clone)]
pub struct RequestLogUpstreamActualCostByKey {
    pub key_id: String,
    pub actual_cost: f64,
    pub request_count: i64,
}

#[derive(Debug, Clone)]
pub struct RequestTokenUsageByAggregateApi {
    pub aggregate_api_id: String,
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
}

#[derive(Debug, Clone)]
pub struct RequestTokenUsageByModel {
    pub model: String,
    pub request_count: i64,
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub total_tokens: i64,
}

#[derive(Debug, Clone)]
pub struct PluginInstall {
    pub plugin_id: String,
    pub source_url: Option<String>,
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub homepage_url: Option<String>,
    pub script_url: Option<String>,
    pub script_body: String,
    pub permissions_json: String,
    pub manifest_json: String,
    pub status: String,
    pub installed_at: i64,
    pub updated_at: i64,
    pub last_run_at: Option<i64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PluginTask {
    pub id: String,
    pub plugin_id: String,
    pub name: String,
    pub description: Option<String>,
    pub entrypoint: String,
    pub schedule_kind: String,
    pub interval_seconds: Option<i64>,
    pub enabled: bool,
    pub next_run_at: Option<i64>,
    pub last_run_at: Option<i64>,
    pub last_status: Option<String>,
    pub last_error: Option<String>,
    pub task_json: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct PluginRunLog {
    pub id: Option<i64>,
    pub plugin_id: String,
    pub task_id: Option<String>,
    pub run_type: String,
    pub status: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub duration_ms: Option<i64>,
    pub output_json: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ModelOptionsCacheRecord {
    pub scope: String,
    pub items_json: String,
    pub updated_at: i64,
}

#[derive(Debug)]
pub struct Storage {
    conn: Connection,
}

impl Storage {
    /// 函数 `open`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - path: 参数 path
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        // 中文注释：并发写入时给 SQLite 一点等待时间，避免瞬时 lock 导致请求直接失败。
        conn.busy_timeout(Duration::from_millis(3000))?;
        // 中文注释：文件库启用 WAL + NORMAL，可明显降低并发读写互斥开销；
        // 仅在 open(path) 上设置，避免影响 open_in_memory 的行为预期。
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;",
        )?;
        Ok(Self { conn })
    }

    /// 函数 `open_in_memory`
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
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.busy_timeout(Duration::from_millis(3000))?;
        Ok(Self { conn })
    }

    /// 函数 `init`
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
    pub fn init(&self) -> Result<()> {
        self.ensure_migrations_table()?;

        self.apply_sql_migration("001_init", include_str!("../../migrations/001_init.sql"))?;
        self.apply_sql_migration(
            "002_login_sessions",
            include_str!("../../migrations/002_login_sessions.sql"),
        )?;
        self.apply_sql_migration(
            "003_api_keys",
            include_str!("../../migrations/003_api_keys.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "004_api_key_model",
            include_str!("../../migrations/004_api_key_model.sql"),
            |s| s.ensure_api_key_model_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "005_request_logs",
            include_str!("../../migrations/005_request_logs.sql"),
            |s| s.ensure_request_logs_table(),
        )?;
        self.apply_sql_migration(
            "006_usage_snapshots_latest_index",
            include_str!("../../migrations/006_usage_snapshots_latest_index.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "007_usage_secondary_columns",
            include_str!("../../migrations/007_usage_secondary_columns.sql"),
            |s| s.ensure_usage_secondary_columns(),
        )?;
        self.apply_sql_or_compat_migration(
            "008_token_api_key_access_token",
            include_str!("../../migrations/008_token_api_key_access_token.sql"),
            |s| s.ensure_token_api_key_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "009_api_key_reasoning_effort",
            include_str!("../../migrations/009_api_key_reasoning_effort.sql"),
            |s| s.ensure_api_key_reasoning_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "010_request_log_reasoning_effort",
            include_str!("../../migrations/010_request_log_reasoning_effort.sql"),
            |s| s.ensure_request_log_reasoning_column(),
        )?;

        // 中文注释：先走 SQL 迁移，遇到历史库重复列冲突再回退 compat；不这样写会导致老库和新库长期两套机制并存。
        self.apply_sql_or_compat_migration(
            "011_account_meta_columns",
            include_str!("../../migrations/011_account_meta_columns.sql"),
            |s| s.ensure_account_meta_columns(),
        )?;
        self.apply_sql_migration(
            "012_request_logs_search_indexes",
            include_str!("../../migrations/012_request_logs_search_indexes.sql"),
        )?;
        self.apply_sql_migration(
            "013_drop_accounts_note_tags",
            include_str!("../../migrations/013_drop_accounts_note_tags.sql"),
        )?;
        self.apply_sql_migration(
            "014_drop_accounts_workspace_name",
            include_str!("../../migrations/014_drop_accounts_workspace_name.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "015_api_key_profiles",
            include_str!("../../migrations/015_api_key_profiles.sql"),
            |s| s.ensure_api_key_profiles_table(),
        )?;
        self.apply_sql_migration(
            "016_api_keys_key_hash_index",
            include_str!("../../migrations/016_api_keys_key_hash_index.sql"),
        )?;
        self.apply_sql_migration(
            "017_usage_snapshots_captured_id_index",
            include_str!("../../migrations/017_usage_snapshots_captured_id_index.sql"),
        )?;
        self.apply_sql_migration(
            "018_accounts_sort_updated_at_index",
            include_str!("../../migrations/018_accounts_sort_updated_at_index.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "019_api_key_secrets",
            include_str!("../../migrations/019_api_key_secrets.sql"),
            |s| s.ensure_api_key_secrets_table(),
        )?;
        self.apply_sql_or_compat_migration(
            "020_request_logs_account_tokens_cost",
            include_str!("../../migrations/020_request_logs_account_tokens_cost.sql"),
            |s| s.ensure_request_log_account_tokens_cost_columns(),
        )?;
        self.apply_sql_or_compat_migration(
            "021_request_logs_cached_reasoning_tokens",
            include_str!("../../migrations/021_request_logs_cached_reasoning_tokens.sql"),
            |s| s.ensure_request_log_cached_reasoning_columns(),
        )?;
        self.apply_sql_or_compat_migration(
            "022_request_token_stats",
            include_str!("../../migrations/022_request_token_stats.sql"),
            |s| s.ensure_request_token_stats_table(),
        )?;
        self.apply_sql_or_compat_migration(
            "023_request_token_stats_total_tokens",
            include_str!("../../migrations/023_request_token_stats_total_tokens.sql"),
            |s| s.ensure_request_token_stats_table(),
        )?;
        self.apply_sql_migration(
            "024_model_options_cache",
            include_str!("../../migrations/024_model_options_cache.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "025_tokens_refresh_schedule",
            include_str!("../../migrations/025_tokens_refresh_schedule.sql"),
            |s| s.ensure_token_refresh_schedule_columns(),
        )?;
        self.apply_sql_migration(
            "026_api_key_profiles_constraints_azure",
            include_str!("../../migrations/026_api_key_profiles_constraints_azure.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "027_request_logs_trace_context",
            include_str!("../../migrations/027_request_logs_trace_context.sql"),
            |s| s.ensure_request_log_trace_context_columns(),
        )?;
        // 中文注释：旧版 request_logs 里遗留的 token 字段，需要先回填到 request_token_stats，
        // 再做表瘦身；否则压缩后会丢失历史 token 统计。
        self.ensure_request_token_stats_table()?;
        self.apply_compat_migration("028_request_logs_drop_legacy_usage_columns", |s| {
            s.compact_request_logs_legacy_usage_columns()
        })?;
        self.apply_sql_migration(
            "029_app_settings",
            include_str!("../../migrations/029_app_settings.sql"),
        )?;
        self.apply_sql_migration(
            "030_accounts_scale_indexes",
            include_str!("../../migrations/030_accounts_scale_indexes.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "031_request_logs_duration_ms",
            include_str!("../../migrations/031_request_logs_duration_ms.sql"),
            |s| s.ensure_request_log_duration_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "032_request_logs_attempt_chain",
            include_str!("../../migrations/032_request_logs_attempt_chain.sql"),
            |s| s.ensure_request_log_attempt_chain_columns(),
        )?;
        self.apply_sql_or_compat_migration(
            "033_login_sessions_workspace_id",
            include_str!("../../migrations/033_login_sessions_workspace_id.sql"),
            |s| s.ensure_login_session_workspace_column(),
        )?;
        self.apply_sql_migration(
            "034_conversation_bindings",
            include_str!("../../migrations/034_conversation_bindings.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "035_api_key_profiles_service_tier",
            include_str!("../../migrations/035_api_key_profiles_service_tier.sql"),
            |s| s.ensure_api_key_service_tier_column(),
        )?;
        self.apply_sql_migration(
            "036_accounts_metadata_and_drop_group_name",
            include_str!("../../migrations/036_accounts_metadata_and_drop_group_name.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "037_aggregate_api_routing",
            include_str!("../../migrations/037_aggregate_api_routing.sql"),
            |s| {
                s.ensure_api_key_rotation_columns()?;
                s.ensure_aggregate_apis_table()?;
                s.ensure_aggregate_api_secrets_table()
            },
        )?;
        self.apply_sql_or_compat_migration(
            "038_request_logs_aggregate_api_context",
            include_str!("../../migrations/038_request_logs_aggregate_api_context.sql"),
            |s| s.ensure_request_log_aggregate_api_context_columns(),
        )?;
        self.apply_sql_or_compat_migration(
            "039_request_logs_aggregate_api_attempt_chain",
            include_str!("../../migrations/039_request_logs_aggregate_api_attempt_chain.sql"),
            |s| s.ensure_request_log_aggregate_api_attempt_chain_columns(),
        )?;
        self.apply_sql_migration(
            "040_plugins",
            include_str!("../../migrations/040_plugins.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "041_gateway_error_logs",
            include_str!("../../migrations/041_gateway_error_logs.sql"),
            |s| s.ensure_gateway_error_logs_table(),
        )?;
        self.apply_sql_or_compat_migration(
            "042_request_logs_request_type_service_tier",
            include_str!("../../migrations/042_request_logs_request_type_service_tier.sql"),
            |s| s.ensure_request_log_request_type_and_service_tier_columns(),
        )?;
        self.apply_sql_or_compat_migration(
            "043_request_logs_effective_service_tier",
            include_str!("../../migrations/043_request_logs_effective_service_tier.sql"),
            |s| s.ensure_request_log_effective_service_tier_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "044_request_logs_aggregate_api_failure_chain",
            include_str!("../../migrations/044_request_logs_aggregate_api_failure_chain.sql"),
            |s| s.ensure_request_log_aggregate_api_failure_chain_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "045_aggregate_api_weight",
            include_str!("../../migrations/045_aggregate_api_weight.sql"),
            |s| s.ensure_aggregate_apis_table(),
        )?;
        self.apply_sql_or_compat_migration(
            "046_request_logs_queue_wait_ms",
            include_str!("../../migrations/046_request_logs_queue_wait_ms.sql"),
            |s| s.ensure_request_log_queue_wait_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "047_request_token_daily_stats",
            include_str!("../../migrations/047_request_token_daily_stats.sql"),
            |s| s.ensure_request_token_daily_stats_table(),
        )?;
        self.apply_sql_or_compat_migration(
            "048_request_logs_first_response_ms",
            include_str!("../../migrations/048_request_logs_first_response_ms.sql"),
            |s| s.ensure_request_log_first_response_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "049_api_keys_group_name",
            include_str!("../../migrations/049_api_keys_group_name.sql"),
            |s| s.ensure_api_key_group_name_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "050_aggregate_api_model_types_and_request_log_media",
            include_str!("../../migrations/050_aggregate_api_model_types_and_request_log_media.sql"),
            |s| {
                s.ensure_aggregate_apis_table()?;
                s.ensure_request_log_model_type_and_media_columns()
            },
        )?;
        self.apply_sql_migration(
            "051_aggregate_api_supported_models",
            include_str!("../../migrations/051_aggregate_api_supported_models.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "052_request_log_image_results",
            include_str!("../../migrations/052_request_log_image_results.sql"),
            |s| s.ensure_request_log_image_results_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "053_sub2api_usage_sync",
            include_str!("../../migrations/053_sub2api_usage_sync.sql"),
            |s| {
                s.ensure_aggregate_api_usage_tables()?;
                s.ensure_request_log_sub2api_usage_columns()
            },
        )?;
        self.apply_sql_or_compat_migration(
            "054_sub2api_accounts",
            include_str!("../../migrations/054_sub2api_accounts.sql"),
            |s| {
                s.ensure_sub2api_accounts_table()?;
                s.ensure_aggregate_apis_table()
            },
        )?;
        self.apply_sql_or_compat_migration(
            "055_sub2api_accounts_created_at",
            include_str!("../../migrations/055_sub2api_accounts_created_at.sql"),
            |s| s.ensure_sub2api_accounts_created_at_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "056_request_token_daily_stats_actual_cost",
            include_str!("../../migrations/056_request_token_daily_stats_actual_cost.sql"),
            |s| s.ensure_request_token_daily_stats_table(),
        )?;
        self.apply_sql_or_compat_migration(
            "057_request_logs_upstream_client_request_id",
            include_str!("../../migrations/057_request_logs_upstream_client_request_id.sql"),
            |s| s.ensure_request_log_upstream_client_request_id_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "058_request_token_daily_model_stats",
            include_str!("../../migrations/058_request_token_daily_model_stats.sql"),
            |s| s.ensure_request_token_daily_model_stats_table(),
        )?;
        self.apply_sql_or_compat_migration(
            "059_api_key_allowed_models",
            include_str!("../../migrations/059_api_key_allowed_models.sql"),
            |s| s.ensure_api_key_allowed_models_column(),
        )?;
        // 中文注释：模型输入/输出已改为按 trace 落盘（request-log-bodies），不再在 sqlite 中建列；
        // 历史库存量列的删除由存储维护任务在服务就绪后执行，避免升级启动时重写大表。
        self.apply_compat_migration("060_request_logs_request_response_body", |_s| Ok(()))?;
        self.apply_sql_migration(
            "061_aggregate_api_drop_weight",
            include_str!("../../migrations/061_aggregate_api_drop_weight.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "062_api_key_excluded_aggregate_apis",
            include_str!("../../migrations/062_api_key_excluded_aggregate_apis.sql"),
            |s| s.ensure_api_key_excluded_aggregate_api_ids_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "063_aggregate_api_active_time_window",
            include_str!("../../migrations/063_aggregate_api_active_time_window.sql"),
            |s| s.ensure_aggregate_api_active_time_columns(),
        )?;
        self.apply_sql_migration(
            "064_qoder_usage_sync",
            include_str!("../../migrations/064_qoder_usage_sync.sql"),
        )?;
        self.apply_sql_or_compat_migration(
            "065_qoder_member_quotas",
            include_str!("../../migrations/065_qoder_member_quotas.sql"),
            |s| s.ensure_qoder_member_quota_columns(),
        )?;
        self.apply_sql_or_compat_migration(
            "066_qoder_shared_package",
            include_str!("../../migrations/066_qoder_shared_package.sql"),
            |s| s.ensure_qoder_shared_package_columns(),
        )?;
        self.apply_sql_or_compat_migration(
            "067_sub2api_accounts_user_agent",
            include_str!("../../migrations/067_sub2api_accounts_user_agent.sql"),
            |s| s.ensure_sub2api_accounts_user_agent_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "068_aggregate_apis_request_compression",
            include_str!("../../migrations/068_aggregate_apis_request_compression.sql"),
            |s| s.ensure_aggregate_api_request_compression_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "069_aggregate_apis_model_mapping",
            include_str!("../../migrations/069_aggregate_apis_model_mapping.sql"),
            |s| s.ensure_aggregate_api_model_mapping_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "070_aggregate_api_credentials",
            include_str!("../../migrations/070_aggregate_api_credentials.sql"),
            |s| s.ensure_aggregate_api_credentials_table(),
        )?;
        self.apply_compat_migration("071_aggregate_api_credentials_backfill", |s| {
            s.backfill_aggregate_api_credentials()
        })?;
        self.apply_sql_or_compat_migration(
            "072_aggregate_api_allowed_platform_keys",
            include_str!("../../migrations/072_aggregate_api_allowed_platform_keys.sql"),
            |s| s.ensure_aggregate_api_allowed_api_key_ids_column(),
        )?;
        self.apply_sql_or_compat_migration(
            "073_qoder_usage_resource_sources",
            include_str!("../../migrations/073_qoder_usage_resource_sources.sql"),
            |s| s.ensure_qoder_usage_resource_sources_column(),
        )?;
        self.apply_compat_migration("074_aggregate_api_usage_sync_state", |s| {
            s.ensure_aggregate_api_usage_tables()
        })?;
        self.ensure_api_key_rotation_columns()?;
        self.ensure_api_key_group_name_column()?;
        self.ensure_api_key_allowed_models_column()?;
        self.ensure_api_key_excluded_aggregate_api_ids_column()?;
        self.ensure_aggregate_api_active_time_columns()?;
        self.ensure_aggregate_api_allowed_api_key_ids_column()?;
        self.ensure_aggregate_apis_table()?;
        self.ensure_sub2api_accounts_table()?;
        self.ensure_aggregate_api_secrets_table()?;
        self.ensure_aggregate_api_credentials_table()?;
        self.ensure_request_token_stats_table()?;
        self.ensure_request_token_daily_stats_table()?;
        self.ensure_gateway_error_logs_table()?;
        self.ensure_request_log_request_type_and_service_tier_columns()?;
        self.ensure_request_log_effective_service_tier_column()?;
        self.ensure_request_log_aggregate_api_failure_chain_column()?;
        self.ensure_request_log_queue_wait_column()?;
        self.ensure_request_log_first_response_column()?;
        self.ensure_request_log_model_type_and_media_columns()?;
        self.ensure_aggregate_api_usage_tables()?;
        self.ensure_request_log_sub2api_usage_columns()?;
        self.ensure_qoder_member_quota_columns()?;
        self.ensure_qoder_shared_package_columns()?;
        self.ensure_qoder_usage_resource_sources_column()?;
        let _ = self.maintain_request_token_stats_if_due();
        Ok(())
    }

    /// 函数 `insert_login_session`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - session: 参数 session
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn insert_login_session(&self, session: &LoginSession) -> Result<()> {
        self.conn.execute(
            "INSERT INTO login_sessions (login_id, code_verifier, state, status, error, workspace_id, note, tags, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            (
                &session.login_id,
                &session.code_verifier,
                &session.state,
                &session.status,
                &session.error,
                &session.workspace_id,
                &session.note,
                &session.tags,
                session.created_at,
                session.updated_at,
            ),
        )?;
        Ok(())
    }

    /// 函数 `get_login_session`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - login_id: 参数 login_id
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn get_login_session(&self, login_id: &str) -> Result<Option<LoginSession>> {
        let mut stmt = self.conn.prepare(
            "SELECT login_id, code_verifier, state, status, error, workspace_id, note, tags, created_at, updated_at FROM login_sessions WHERE login_id = ?1",
        )?;
        let mut rows = stmt.query([login_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(LoginSession {
                login_id: row.get(0)?,
                code_verifier: row.get(1)?,
                state: row.get(2)?,
                status: row.get(3)?,
                error: row.get(4)?,
                workspace_id: row.get(5)?,
                note: row.get(6)?,
                tags: row.get(7)?,
                group_name: None,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            }))
        } else {
            Ok(None)
        }
    }

    /// 函数 `update_login_session_status`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - login_id: 参数 login_id
    /// - status: 参数 status
    /// - error: 参数 error
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn update_login_session_status(
        &self,
        login_id: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE login_sessions SET status = ?1, error = ?2, updated_at = ?3 WHERE login_id = ?4",
            (status, error, now_ts(), login_id),
        )?;
        Ok(())
    }

    /// 函数 `update_login_session_code_verifier`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - login_id: 参数 login_id
    /// - code_verifier: 参数 code_verifier
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn update_login_session_code_verifier(
        &self,
        login_id: &str,
        code_verifier: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE login_sessions SET code_verifier = ?1, updated_at = ?2 WHERE login_id = ?3",
            (code_verifier, now_ts(), login_id),
        )?;
        Ok(())
    }

    /// 函数 `ensure_column`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - table: 参数 table
    /// - column: 参数 column
    /// - column_type: 参数 column_type
    ///
    /// # 返回
    /// 返回函数执行结果
    fn ensure_column(&self, table: &str, column: &str, column_type: &str) -> Result<()> {
        if self.has_column(table, column)? {
            return Ok(());
        }
        let sql = format!("ALTER TABLE {table} ADD COLUMN {column} {column_type}");
        self.conn.execute(&sql, [])?;
        Ok(())
    }

    /// 函数 `has_column`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - table: 参数 table
    /// - column: 参数 column
    ///
    /// # 返回
    /// 返回函数执行结果
    fn has_column(&self, table: &str, column: &str) -> Result<bool> {
        let sql = format!("PRAGMA table_info({table})");
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            if name == column {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 函数 `ensure_migrations_table`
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
    fn ensure_migrations_table(&self) -> Result<()> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version TEXT PRIMARY KEY,
                applied_at INTEGER NOT NULL
            )",
            [],
        )?;
        Ok(())
    }

    /// 函数 `has_migration`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - version: 参数 version
    ///
    /// # 返回
    /// 返回函数执行结果
    fn has_migration(&self, version: &str) -> Result<bool> {
        let mut stmt = self
            .conn
            .prepare("SELECT 1 FROM schema_migrations WHERE version = ?1 LIMIT 1")?;
        let mut rows = stmt.query([version])?;
        Ok(rows.next()?.is_some())
    }

    /// 函数 `mark_migration`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - version: 参数 version
    ///
    /// # 返回
    /// 返回函数执行结果
    fn mark_migration(&self, version: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            (version, now_ts()),
        )?;
        Ok(())
    }

    /// 函数 `apply_sql_migration`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - version: 参数 version
    /// - sql: 参数 sql
    ///
    /// # 返回
    /// 返回函数执行结果
    fn apply_sql_migration(&self, version: &str, sql: &str) -> Result<()> {
        if self.has_migration(version)? {
            return Ok(());
        }
        self.conn.execute_batch(sql)?;
        self.mark_migration(version)
    }

    /// 函数 `apply_sql_or_compat_migration`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - version: 参数 version
    /// - sql: 参数 sql
    /// - compat: 参数 compat
    ///
    /// # 返回
    /// 返回函数执行结果
    fn apply_sql_or_compat_migration<F>(&self, version: &str, sql: &str, compat: F) -> Result<()>
    where
        F: FnOnce(&Self) -> Result<()>,
    {
        if self.has_migration(version)? {
            return Ok(());
        }

        match self.conn.execute_batch(sql) {
            Ok(_) => {}
            Err(err) if Self::is_schema_conflict_error(&err) => {
                // 中文注释：历史库可能已通过旧版 ensure_* 加过列/表，不走 fallback 会让迁移在“重复列/表”上失败。
                compat(self)?;
            }
            Err(err) => return Err(err),
        }

        self.mark_migration(version)
    }

    /// 函数 `apply_compat_migration`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - version: 参数 version
    /// - compat: 参数 compat
    ///
    /// # 返回
    /// 返回函数执行结果
    fn apply_compat_migration<F>(&self, version: &str, compat: F) -> Result<()>
    where
        F: FnOnce(&Self) -> Result<()>,
    {
        if self.has_migration(version)? {
            return Ok(());
        }
        compat(self)?;
        self.mark_migration(version)
    }

    /// 函数 `is_schema_conflict_error`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - err: 参数 err
    ///
    /// # 返回
    /// 返回函数执行结果
    fn is_schema_conflict_error(err: &rusqlite::Error) -> bool {
        match err {
            rusqlite::Error::SqliteFailure(_, maybe_message) => maybe_message
                .as_deref()
                .map(|message| {
                    message.contains("duplicate column name") || message.contains("already exists")
                })
                .unwrap_or(false),
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/storage/migration_tests.rs"]
mod migration_tests;

/// 函数 `now_ts`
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
pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
