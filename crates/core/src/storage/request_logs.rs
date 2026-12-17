use rusqlite::{params, params_from_iter, types::Value, Result, Row};

use super::{
    request_log_query, RequestLog, RequestLogQuerySummary, RequestLogTodaySummary,
    RequestLogUpstreamActualCostByKey, RequestTokenStat, Storage,
};

/// 一条上游用量记录，按 trace_id 或上游自造的 client request id 对齐本地请求日志。
#[derive(Debug, Clone)]
pub struct Sub2ApiUsageUpdate {
    pub trace_id: String,
    pub actual_cost: Option<f64>,
    pub total_cost: Option<f64>,
    pub duration_ms: Option<i64>,
    pub first_response_ms: Option<i64>,
    pub synced_at: i64,
}

/// 批量回填结果：`matched` 是命中本地日志的行数，`newly_filled` 是本次从空值补上成本的行数。
/// 追平时靠 `newly_filled == 0` 判断是否已经翻到同步过的区域。
#[derive(Debug, Clone, Copy, Default)]
pub struct Sub2ApiUsageBatchResult {
    pub matched: usize,
    pub newly_filled: usize,
}

impl Storage {
    /// 函数 `ensure_request_logs_indexes`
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
    fn ensure_request_logs_indexes(&self) -> Result<()> {
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_created_at ON request_logs(created_at DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_status_code_created_at ON request_logs(status_code, created_at DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_method_created_at ON request_logs(method, created_at DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_key_id_created_at ON request_logs(key_id, created_at DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_account_id_created_at ON request_logs(account_id, created_at DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_created_at_id ON request_logs(created_at DESC, id DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_trace_id_created_at ON request_logs(trace_id, created_at DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_model_type_created_at ON request_logs(model_type, created_at DESC, id DESC)",
            [],
        )?;
        Ok(())
    }

    /// 函数 `insert_request_log`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - log: 参数 log
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn insert_request_log(&self, log: &RequestLog) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO request_logs (
                trace_id, key_id, account_id, initial_account_id, attempted_account_ids_json, initial_aggregate_api_id, aggregate_api_id, attempted_aggregate_api_ids_json, aggregate_api_attempt_failures_json,
                request_path, original_path, adapted_path,
                method, request_type, model, model_type, image_count, image_size, image_results_json, reasoning_effort, service_tier, effective_service_tier, response_adapter, upstream_url, aggregate_api_supplier_name, aggregate_api_url, status_code, duration_ms, first_response_ms, queue_wait_ms, upstream_actual_cost, upstream_total_cost, upstream_duration_ms, upstream_first_response_ms, upstream_usage_synced_at, error, created_at, upstream_client_request_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, COALESCE(NULLIF(TRIM(?16), ''), 'text'), ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38)",
            params![
                &log.trace_id,
                &log.key_id,
                &log.account_id,
                &log.initial_account_id,
                &log.attempted_account_ids_json,
                &log.initial_aggregate_api_id,
                &log.aggregate_api_id,
                &log.attempted_aggregate_api_ids_json,
                &log.aggregate_api_attempt_failures_json,
                &log.request_path,
                &log.original_path,
                &log.adapted_path,
                &log.method,
                &log.request_type,
                &log.model,
                &log.model_type,
                log.image_count,
                &log.image_size,
                &log.image_results_json,
                &log.reasoning_effort,
                &log.service_tier,
                &log.effective_service_tier,
                &log.response_adapter,
                &log.upstream_url,
                &log.aggregate_api_supplier_name,
                &log.aggregate_api_url,
                log.status_code,
                log.duration_ms,
                log.first_response_ms,
                log.queue_wait_ms,
                log.upstream_actual_cost,
                log.upstream_total_cost,
                log.upstream_duration_ms,
                log.upstream_first_response_ms,
                log.upstream_usage_synced_at,
                &log.error,
                log.created_at,
                &log.upstream_client_request_id,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 函数 `insert_request_log_with_token_stat`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - log: 参数 log
    /// - stat: 参数 stat
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn insert_request_log_with_token_stat(
        &self,
        log: &RequestLog,
        stat: &RequestTokenStat,
    ) -> Result<(i64, Option<String>)> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO request_logs (
                trace_id, key_id, account_id, initial_account_id, attempted_account_ids_json, initial_aggregate_api_id, aggregate_api_id, attempted_aggregate_api_ids_json, aggregate_api_attempt_failures_json,
                request_path, original_path, adapted_path,
                method, request_type, model, model_type, image_count, image_size, image_results_json, reasoning_effort, service_tier, effective_service_tier, response_adapter, upstream_url, aggregate_api_supplier_name, aggregate_api_url, status_code, duration_ms, first_response_ms, queue_wait_ms, upstream_actual_cost, upstream_total_cost, upstream_duration_ms, upstream_first_response_ms, upstream_usage_synced_at, error, created_at, upstream_client_request_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, COALESCE(NULLIF(TRIM(?16), ''), 'text'), ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38)",
            params![
                &log.trace_id,
                &log.key_id,
                &log.account_id,
                &log.initial_account_id,
                &log.attempted_account_ids_json,
                &log.initial_aggregate_api_id,
                &log.aggregate_api_id,
                &log.attempted_aggregate_api_ids_json,
                &log.aggregate_api_attempt_failures_json,
                &log.request_path,
                &log.original_path,
                &log.adapted_path,
                &log.method,
                &log.request_type,
                &log.model,
                &log.model_type,
                log.image_count,
                &log.image_size,
                &log.image_results_json,
                &log.reasoning_effort,
                &log.service_tier,
                &log.effective_service_tier,
                &log.response_adapter,
                &log.upstream_url,
                &log.aggregate_api_supplier_name,
                &log.aggregate_api_url,
                log.status_code,
                log.duration_ms,
                log.first_response_ms,
                log.queue_wait_ms,
                log.upstream_actual_cost,
                log.upstream_total_cost,
                log.upstream_duration_ms,
                log.upstream_first_response_ms,
                log.upstream_usage_synced_at,
                &log.error,
                log.created_at,
                &log.upstream_client_request_id,
            ],
        )?;
        let request_log_id = tx.last_insert_rowid();

        // 中文注释：token 统计写入失败不应阻塞 request log 保留（例如 sqlite busy/锁竞争）。
        // 这里保持“单事务单提交”，但 stat 失败时仍 commit request log。
        let token_stat_error = match tx.execute(
            "INSERT INTO request_token_stats (
                request_log_id, key_id, account_id, model,
                input_tokens, cached_input_tokens, output_tokens, total_tokens, reasoning_output_tokens,
                created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            (
                request_log_id,
                &stat.key_id,
                &stat.account_id,
                &stat.model,
                stat.input_tokens,
                stat.cached_input_tokens,
                stat.output_tokens,
                stat.total_tokens,
                stat.reasoning_output_tokens,
                stat.created_at,
            ),
        ) {
            Ok(_) => match super::request_token_stats::upsert_request_token_daily_stats(&tx, stat) {
                Ok(_) => {
                    // 中文注释：模型维度统计是派生数据，写入失败时保留原始 token 行，避免统计归零丢数据。
                    super::request_token_stats::upsert_request_token_daily_model_stats(&tx, stat)
                        .err()
                        .map(|err| err.to_string())
                }
                Err(err) => {
                    let _ = tx.execute(
                        "DELETE FROM request_token_stats WHERE request_log_id = ?1",
                        [request_log_id],
                    );
                    Some(err.to_string())
                }
            },
            Err(err) => Some(err.to_string()),
        };

        tx.commit()?;
        if token_stat_error.is_none() {
            let _ = self.maintain_request_token_stats_if_due();
        }
        Ok((request_log_id, token_stat_error))
    }

    /// 函数 `list_request_logs`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - query: 参数 query
    /// - limit: 参数 limit
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn list_request_logs(&self, query: Option<&str>, limit: i64) -> Result<Vec<RequestLog>> {
        self.list_request_logs_paginated(query, None, 0, limit)
    }

    /// 函数 `list_request_logs_paginated`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - query: 参数 query
    /// - status_filter: 参数 status_filter
    /// - offset: 参数 offset
    /// - limit: 参数 limit
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn list_request_logs_paginated(
        &self,
        query: Option<&str>,
        status_filter: Option<&str>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<RequestLog>> {
        self.list_request_logs_paginated_by_model_type(
            query,
            status_filter,
            None,
            None,
            offset,
            limit,
        )
    }

    pub fn list_request_logs_paginated_by_model_type(
        &self,
        query: Option<&str>,
        status_filter: Option<&str>,
        model_type_filter: Option<&str>,
        key_name_filter: Option<&str>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<RequestLog>> {
        let normalized_limit = normalize_request_log_limit(limit);
        let normalized_offset = offset.max(0);
        let filters =
            build_request_log_filters(query, status_filter, model_type_filter, key_name_filter);
        let sql = format!(
            "SELECT
                r.trace_id, r.key_id, r.account_id, r.initial_account_id, r.attempted_account_ids_json, r.initial_aggregate_api_id, r.aggregate_api_id, r.attempted_aggregate_api_ids_json, r.aggregate_api_attempt_failures_json,
                r.request_path, r.original_path, r.adapted_path,
                r.method, r.request_type, r.model, COALESCE(NULLIF(TRIM(r.model_type), ''), 'text'), r.image_count, r.image_size, r.image_results_json, r.reasoning_effort, r.service_tier, r.effective_service_tier, r.response_adapter, r.upstream_url, r.aggregate_api_supplier_name, r.aggregate_api_url, r.status_code, r.duration_ms, r.first_response_ms, r.queue_wait_ms, r.upstream_actual_cost, r.upstream_total_cost, r.upstream_duration_ms, r.upstream_first_response_ms, r.upstream_usage_synced_at,
                t.input_tokens, t.cached_input_tokens, t.output_tokens, t.total_tokens, t.reasoning_output_tokens,
                r.error, r.created_at, r.upstream_client_request_id
             FROM request_logs r
             LEFT JOIN request_token_stats t ON t.request_log_id = r.id
             {where_clause}
             ORDER BY r.created_at DESC, r.id DESC
             LIMIT ? OFFSET ?",
            where_clause = filters.where_clause
        );
        let mut params = filters.params;
        params.push(Value::Integer(normalized_limit));
        params.push(Value::Integer(normalized_offset));

        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query(params_from_iter(params.iter()))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_request_log_row(row)?);
        }
        Ok(out)
    }

    pub fn update_request_log_sub2api_usage_by_trace_id(
        &self,
        aggregate_api_id: &str,
        trace_id: &str,
        actual_cost: Option<f64>,
        total_cost: Option<f64>,
        duration_ms: Option<i64>,
        first_response_ms: Option<i64>,
        synced_at: i64,
    ) -> Result<usize> {
        let result = self.apply_sub2api_usage_updates(
            aggregate_api_id,
            &[Sub2ApiUsageUpdate {
                trace_id: trace_id.to_string(),
                actual_cost,
                total_cost,
                duration_ms,
                first_response_ms,
                synced_at,
            }],
        )?;
        Ok(result.matched)
    }

    /// 批量回填逐条成本：整页记录共用一个事务，避免每条记录各自开事务拖慢同步。
    pub fn update_request_log_sub2api_usage_batch(
        &self,
        aggregate_api_id: &str,
        updates: &[Sub2ApiUsageUpdate],
    ) -> Result<Sub2ApiUsageBatchResult> {
        self.apply_sub2api_usage_updates(aggregate_api_id, updates)
    }

    fn apply_sub2api_usage_updates(
        &self,
        aggregate_api_id: &str,
        updates: &[Sub2ApiUsageUpdate],
    ) -> Result<Sub2ApiUsageBatchResult> {
        let mut result = Sub2ApiUsageBatchResult::default();
        for update in updates {
            // 中文注释：必须逐条提交。整页共用一个事务会在 WAL 下长时间持有写锁，
            // 网关写请求日志等 busy_timeout 拿不到锁就会失败（实测导致数据库持续被锁）。
            let single = self.apply_sub2api_usage_update(aggregate_api_id, update)?;
            result.matched = result.matched.saturating_add(single.matched);
            result.newly_filled = result.newly_filled.saturating_add(single.newly_filled);
        }
        Ok(result)
    }

    fn apply_sub2api_usage_update(
        &self,
        aggregate_api_id: &str,
        update: &Sub2ApiUsageUpdate,
    ) -> Result<Sub2ApiUsageBatchResult> {
        // 中文注释：逐条独立事务，与改动前完全一致。
        // 整页共用一个事务在 62 万行的 request_logs 上会让写锁持有到秒级，
        // 线上实测把网关写请求日志堵成 database is locked。
        let tx = self.conn.unchecked_transaction()?;
        let out = self.apply_sub2api_usage_update_in_tx(&tx, aggregate_api_id, update)?;
        tx.commit()?;
        Ok(out)
    }

    fn apply_sub2api_usage_update_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        aggregate_api_id: &str,
        update: &Sub2ApiUsageUpdate,
    ) -> Result<Sub2ApiUsageBatchResult> {
        let trace_id = update.trace_id.as_str();
        // 中文注释：面板可能原样回传我们的 trace id，也可能自造 client request id；
        // 同步时同时按两者匹配，命中哪个都算同一行记录。
        //
        // 这里必须用 UNION ALL 两次精确查找，不能写 `trace_id=? OR upstream_client_request_id=?`：
        // OR 会让 SQLite 只能按 aggregate_api_id 前缀扫该供应商全部记录，
        // 线上 62 万行实测单条 292ms（一次事务持写锁 292ms，网关写入直接 database is locked），
        // 改成 UNION ALL 后走两个覆盖索引，单条 0.01ms。
        let previous_rows = {
            let mut stmt = tx.prepare(
                "SELECT key_id, created_at, upstream_actual_cost FROM request_logs
                 WHERE aggregate_api_id = ?1 AND trace_id = ?2
                 UNION ALL
                 SELECT key_id, created_at, upstream_actual_cost FROM request_logs
                 WHERE aggregate_api_id = ?1 AND upstream_client_request_id = ?2",
            )?;
            let mut rows = stmt.query(params![aggregate_api_id, trace_id])?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                out.push((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<f64>>(2)?,
                ));
            }
            out
        };
        let updated = tx.execute(
            "UPDATE request_logs
             SET upstream_actual_cost = ?1,
                 upstream_total_cost = ?2,
                 upstream_duration_ms = ?3,
                 upstream_first_response_ms = ?4,
                 upstream_usage_synced_at = ?5
             WHERE id IN (
                 SELECT id FROM request_logs WHERE aggregate_api_id = ?6 AND trace_id = ?7
                 UNION ALL
                 SELECT id FROM request_logs WHERE aggregate_api_id = ?6 AND upstream_client_request_id = ?7
             )",
            params![
                update.actual_cost,
                update.total_cost,
                update.duration_ms,
                update.first_response_ms,
                update.synced_at,
                aggregate_api_id,
                trace_id,
            ],
        )?;

        // 中文注释：日统计表是长期保留的真实花费来源，同步时按差额累加，重复同步不会重复计费。
        let new_cost = update.actual_cost.unwrap_or(0.0);
        let mut newly_filled = 0usize;
        for (key_id, created_at, previous_cost) in previous_rows {
            // 中文注释：只有真正把空值补成有值才算“新回填”；
            // 上游记录本身没有成本字段时写回 NULL，不能算作进展，否则追平会误判。
            if previous_cost.is_none() && updated > 0 && update.actual_cost.is_some() {
                newly_filled = newly_filled.saturating_add(1);
            }
            let Some(key_id) = key_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            let delta = new_cost - previous_cost.unwrap_or(0.0);
            if delta == 0.0 {
                continue;
            }
            tx.execute(
                "INSERT INTO request_token_daily_stats (
                    day_key,
                    key_id,
                    request_count,
                    input_tokens,
                    cached_input_tokens,
                    output_tokens,
                    total_tokens,
                    reasoning_output_tokens,
                    actual_cost_usd
                 ) VALUES (
                    date(?1, 'unixepoch', 'localtime'),
                    ?2,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    ?3
                 )
                 ON CONFLICT(day_key, key_id) DO UPDATE SET
                    actual_cost_usd =
                        request_token_daily_stats.actual_cost_usd + excluded.actual_cost_usd",
                params![created_at, key_id, delta],
            )?;
        }
        Ok(Sub2ApiUsageBatchResult {
            matched: updated,
            newly_filled,
        })
    }

    pub fn summarize_request_log_upstream_actual_cost_by_key(
        &self,
        start_at: i64,
        end_at: i64,
    ) -> Result<Vec<RequestLogUpstreamActualCostByKey>> {
        let mut stmt = self.conn.prepare(
            "SELECT key_id, SUM(upstream_actual_cost), COUNT(1)
             FROM request_logs
             WHERE key_id IS NOT NULL
               AND upstream_actual_cost IS NOT NULL
               AND created_at >= ?1
               AND created_at < ?2
             GROUP BY key_id
             ORDER BY SUM(upstream_actual_cost) DESC, key_id ASC",
        )?;
        let mut rows = stmt.query(params![start_at, end_at])?;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            items.push(RequestLogUpstreamActualCostByKey {
                key_id: row.get(0)?,
                actual_cost: row.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
                request_count: row.get(2)?,
            });
        }
        Ok(items)
    }

    /// 列出指定时间之前落库的日志 trace_id 与时间，供清理按 trace 落盘的输入/输出文件使用。
    pub fn list_request_log_traces_before(&self, cutoff_ts: i64) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT trace_id, created_at
             FROM request_logs
             WHERE created_at < ?1
               AND trace_id IS NOT NULL AND TRIM(trace_id) <> ''",
        )?;
        let rows = stmt.query_map([cutoff_ts], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// 函数 `count_request_logs`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - query: 参数 query
    /// - status_filter: 参数 status_filter
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn count_request_logs(
        &self,
        query: Option<&str>,
        status_filter: Option<&str>,
    ) -> Result<i64> {
        self.count_request_logs_by_model_type(query, status_filter, None, None)
    }

    pub fn count_request_logs_by_model_type(
        &self,
        query: Option<&str>,
        status_filter: Option<&str>,
        model_type_filter: Option<&str>,
        key_name_filter: Option<&str>,
    ) -> Result<i64> {
        let filters =
            build_request_log_filters(query, status_filter, model_type_filter, key_name_filter);
        let sql = format!(
            "SELECT COUNT(1)
             FROM request_logs r
             LEFT JOIN request_token_stats t ON t.request_log_id = r.id
             {where_clause}",
            where_clause = filters.where_clause
        );
        self.conn
            .query_row(&sql, params_from_iter(filters.params.iter()), |row| {
                row.get(0)
            })
    }

    /// 函数 `summarize_request_logs_filtered`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - query: 参数 query
    /// - status_filter: 参数 status_filter
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn summarize_request_logs_filtered(
        &self,
        query: Option<&str>,
        status_filter: Option<&str>,
    ) -> Result<RequestLogQuerySummary> {
        self.summarize_request_logs_filtered_by_model_type(query, status_filter, None, None)
    }

    pub fn summarize_request_logs_filtered_by_model_type(
        &self,
        query: Option<&str>,
        status_filter: Option<&str>,
        model_type_filter: Option<&str>,
        key_name_filter: Option<&str>,
    ) -> Result<RequestLogQuerySummary> {
        let filters =
            build_request_log_filters(query, status_filter, model_type_filter, key_name_filter);
        let sql = format!(
            "SELECT
                COUNT(1),
                IFNULL(SUM(CASE WHEN r.status_code >= 200 AND r.status_code <= 299 THEN 1 ELSE 0 END), 0),
                IFNULL(SUM(CASE WHEN IFNULL(r.status_code, 0) >= 400 OR TRIM(IFNULL(r.error, '')) <> '' THEN 1 ELSE 0 END), 0),
                IFNULL(SUM(
                    CASE
                        WHEN t.total_tokens IS NOT NULL THEN
                            CASE WHEN t.total_tokens > 0 THEN t.total_tokens ELSE 0 END
                        ELSE
                            CASE
                                WHEN IFNULL(t.input_tokens, 0) - IFNULL(t.cached_input_tokens, 0) + IFNULL(t.output_tokens, 0) > 0
                                    THEN IFNULL(t.input_tokens, 0) - IFNULL(t.cached_input_tokens, 0) + IFNULL(t.output_tokens, 0)
                                ELSE 0
                            END
                    END
                ), 0),
                IFNULL(SUM(IFNULL(r.upstream_actual_cost, 0.0)), 0.0)
             FROM request_logs r
             LEFT JOIN request_token_stats t ON t.request_log_id = r.id
             {where_clause}",
            where_clause = filters.where_clause
        );
        self.conn
            .query_row(&sql, params_from_iter(filters.params.iter()), |row| {
                Ok(RequestLogQuerySummary {
                    count: row.get(0)?,
                    success_count: row.get(1)?,
                    error_count: row.get(2)?,
                    total_tokens: row.get(3)?,
                    actual_cost_usd: row.get(4)?,
                })
            })
    }

    /// 函数 `clear_request_logs`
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
    pub fn clear_request_logs(&self) -> Result<()> {
        // 只清理请求明细日志，保留 token 统计用于仪表盘历史用量与费用汇总。
        self.conn.execute("DELETE FROM request_logs", [])?;
        Ok(())
    }

    pub fn delete_request_logs_before(&self, cutoff_ts: i64) -> Result<usize> {
        // 只清理请求明细日志，保留 token 统计用于仪表盘历史用量与费用汇总。
        self.conn.execute(
            "DELETE FROM request_logs WHERE created_at < ?1",
            [cutoff_ts],
        )
    }

    pub fn list_request_log_image_results_jsons(&self) -> Result<Vec<Option<String>>> {
        let mut stmt = self.conn.prepare(
            "SELECT image_results_json
             FROM request_logs
             WHERE image_results_json IS NOT NULL AND TRIM(image_results_json) <> ''",
        )?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    pub fn list_request_log_image_results_jsons_before(
        &self,
        cutoff_ts: i64,
    ) -> Result<Vec<Option<String>>> {
        let mut stmt = self.conn.prepare(
            "SELECT image_results_json
             FROM request_logs
             WHERE created_at < ?1
               AND image_results_json IS NOT NULL AND TRIM(image_results_json) <> ''",
        )?;
        let rows = stmt.query_map([cutoff_ts], |row| row.get(0))?;
        rows.collect()
    }

    /// 函数 `summarize_request_logs_between`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - self: 参数 self
    /// - start_ts: 参数 start_ts
    /// - end_ts: 参数 end_ts
    ///
    /// # 返回
    /// 返回函数执行结果
    pub fn summarize_request_logs_between(
        &self,
        start_ts: i64,
        end_ts: i64,
    ) -> Result<RequestLogTodaySummary> {
        self.summarize_request_token_stats_between(start_ts, end_ts)
    }

    /// 函数 `ensure_request_logs_table`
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
    pub(super) fn ensure_request_logs_table(&self) -> Result<()> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS request_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trace_id TEXT,
                key_id TEXT,
                account_id TEXT,
                initial_account_id TEXT,
                attempted_account_ids_json TEXT,
                initial_aggregate_api_id TEXT,
                aggregate_api_id TEXT,
                attempted_aggregate_api_ids_json TEXT,
                aggregate_api_attempt_failures_json TEXT,
                request_path TEXT NOT NULL,
                original_path TEXT,
                adapted_path TEXT,
                method TEXT NOT NULL,
                request_type TEXT,
                model TEXT,
                model_type TEXT NOT NULL DEFAULT 'text',
                image_count INTEGER,
                image_size TEXT,
                reasoning_effort TEXT,
                service_tier TEXT,
                effective_service_tier TEXT,
                response_adapter TEXT,
                upstream_url TEXT,
                aggregate_api_supplier_name TEXT,
                aggregate_api_url TEXT,
                status_code INTEGER,
                duration_ms INTEGER,
                first_response_ms INTEGER,
                queue_wait_ms INTEGER,
                upstream_actual_cost REAL,
                upstream_total_cost REAL,
                upstream_duration_ms INTEGER,
                upstream_first_response_ms INTEGER,
                upstream_usage_synced_at INTEGER,
                error TEXT,
                created_at INTEGER NOT NULL
            )",
            [],
        )?;
        self.ensure_request_log_model_type_and_media_columns()?;
        self.ensure_request_log_image_results_column()?;
        self.ensure_request_log_sub2api_usage_columns()?;
        self.ensure_request_log_upstream_client_request_id_column()?;
        Ok(())
    }

    /// 函数 `ensure_request_log_reasoning_column`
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
    pub(super) fn ensure_request_log_reasoning_column(&self) -> Result<()> {
        self.ensure_column("request_logs", "reasoning_effort", "TEXT")?;
        Ok(())
    }

    /// 函数 `ensure_request_log_account_tokens_cost_columns`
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
    pub(super) fn ensure_request_log_account_tokens_cost_columns(&self) -> Result<()> {
        self.ensure_column("request_logs", "account_id", "TEXT")?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_account_id_created_at ON request_logs(account_id, created_at DESC)",
            [],
        )?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_created_at_id ON request_logs(created_at DESC, id DESC)",
            [],
        )?;
        Ok(())
    }

    /// 函数 `ensure_request_log_cached_reasoning_columns`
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
    pub(super) fn ensure_request_log_cached_reasoning_columns(&self) -> Result<()> {
        Ok(())
    }

    /// 函数 `ensure_request_log_trace_context_columns`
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
    pub(super) fn ensure_request_log_trace_context_columns(&self) -> Result<()> {
        self.ensure_column("request_logs", "trace_id", "TEXT")?;
        self.ensure_column("request_logs", "original_path", "TEXT")?;
        self.ensure_column("request_logs", "adapted_path", "TEXT")?;
        self.ensure_column("request_logs", "response_adapter", "TEXT")?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_trace_id_created_at ON request_logs(trace_id, created_at DESC)",
            [],
        )?;
        Ok(())
    }

    /// 函数 `ensure_request_log_aggregate_api_context_columns`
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
    pub(super) fn ensure_request_log_aggregate_api_context_columns(&self) -> Result<()> {
        self.ensure_column("request_logs", "aggregate_api_supplier_name", "TEXT")?;
        self.ensure_column("request_logs", "aggregate_api_url", "TEXT")?;
        Ok(())
    }

    /// 函数 `ensure_request_log_attempt_chain_columns`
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
    pub(super) fn ensure_request_log_attempt_chain_columns(&self) -> Result<()> {
        self.ensure_column("request_logs", "initial_account_id", "TEXT")?;
        self.ensure_column("request_logs", "attempted_account_ids_json", "TEXT")?;
        Ok(())
    }

    /// 函数 `ensure_request_log_aggregate_api_attempt_chain_columns`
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
    pub(super) fn ensure_request_log_aggregate_api_attempt_chain_columns(&self) -> Result<()> {
        self.ensure_column("request_logs", "initial_aggregate_api_id", "TEXT")?;
        self.ensure_column("request_logs", "attempted_aggregate_api_ids_json", "TEXT")?;
        Ok(())
    }

    pub(super) fn ensure_request_log_aggregate_api_failure_chain_column(&self) -> Result<()> {
        self.ensure_column(
            "request_logs",
            "aggregate_api_attempt_failures_json",
            "TEXT",
        )?;
        Ok(())
    }

    /// 函数 `ensure_request_log_duration_column`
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
    pub(super) fn ensure_request_log_duration_column(&self) -> Result<()> {
        self.ensure_column("request_logs", "duration_ms", "INTEGER")?;
        Ok(())
    }

    pub(super) fn ensure_request_log_first_response_column(&self) -> Result<()> {
        self.ensure_column("request_logs", "first_response_ms", "INTEGER")?;
        Ok(())
    }

    pub(super) fn ensure_request_log_queue_wait_column(&self) -> Result<()> {
        self.ensure_column("request_logs", "queue_wait_ms", "INTEGER")?;
        Ok(())
    }

    pub(super) fn ensure_request_log_model_type_and_media_columns(&self) -> Result<()> {
        self.ensure_column(
            "request_logs",
            "model_type",
            "TEXT NOT NULL DEFAULT 'text'",
        )?;
        self.ensure_column("request_logs", "image_count", "INTEGER")?;
        self.ensure_column("request_logs", "image_size", "TEXT")?;
        self.conn.execute(
            "UPDATE request_logs
             SET model_type = 'text'
             WHERE model_type IS NULL OR TRIM(model_type) = ''",
            [],
        )?;
        self.ensure_request_logs_indexes()?;
        Ok(())
    }

    pub(super) fn ensure_request_log_image_results_column(&self) -> Result<()> {
        self.ensure_column("request_logs", "image_results_json", "TEXT")?;
        Ok(())
    }

    pub(super) fn ensure_request_log_sub2api_usage_columns(&self) -> Result<()> {
        self.ensure_column("request_logs", "aggregate_api_id", "TEXT")?;
        self.ensure_column("request_logs", "upstream_actual_cost", "REAL")?;
        self.ensure_column("request_logs", "upstream_total_cost", "REAL")?;
        self.ensure_column("request_logs", "upstream_duration_ms", "INTEGER")?;
        self.ensure_column(
            "request_logs",
            "upstream_first_response_ms",
            "INTEGER",
        )?;
        self.ensure_column("request_logs", "upstream_usage_synced_at", "INTEGER")?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_aggregate_api_trace_id
             ON request_logs(aggregate_api_id, trace_id)",
            [],
        )?;
        Ok(())
    }

    pub(super) fn ensure_request_log_upstream_client_request_id_column(&self) -> Result<()> {
        // 中文注释：面板会忽略客户端传入的请求 ID，回填只能靠它响应头里带回来的 client request id 对齐记录。
        self.ensure_column("request_logs", "upstream_client_request_id", "TEXT")?;
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_request_logs_aggregate_api_upstream_client_request_id
             ON request_logs(aggregate_api_id, upstream_client_request_id)",
            [],
        )?;
        Ok(())
    }

    pub(super) fn ensure_request_log_request_type_and_service_tier_columns(&self) -> Result<()> {
        self.ensure_column("request_logs", "request_type", "TEXT")?;
        self.ensure_column("request_logs", "service_tier", "TEXT")?;
        Ok(())
    }

    pub(super) fn ensure_request_log_effective_service_tier_column(&self) -> Result<()> {
        self.ensure_column("request_logs", "effective_service_tier", "TEXT")?;
        Ok(())
    }

    /// 函数 `compact_request_logs_legacy_usage_columns`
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
    pub(super) fn compact_request_logs_legacy_usage_columns(&self) -> Result<()> {
        self.ensure_request_logs_table()?;
        self.ensure_request_log_reasoning_column()?;
        self.ensure_request_log_account_tokens_cost_columns()?;
        self.ensure_request_log_trace_context_columns()?;

        let legacy_columns = [
            "input_tokens",
            "output_tokens",
            "estimated_cost_usd",
            "cached_input_tokens",
            "reasoning_output_tokens",
        ];
        let mut has_legacy_columns = false;
        for column in legacy_columns {
            if self.has_column("request_logs", column)? {
                has_legacy_columns = true;
                break;
            }
        }
        if !has_legacy_columns {
            return Ok(());
        }

        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch(
            "ALTER TABLE request_logs RENAME TO request_logs_legacy_028;
             CREATE TABLE request_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trace_id TEXT,
                key_id TEXT,
                account_id TEXT,
                initial_account_id TEXT,
                attempted_account_ids_json TEXT,
                initial_aggregate_api_id TEXT,
                attempted_aggregate_api_ids_json TEXT,
                request_path TEXT NOT NULL,
                original_path TEXT,
                adapted_path TEXT,
                method TEXT NOT NULL,
                request_type TEXT,
                model TEXT,
                model_type TEXT NOT NULL DEFAULT 'text',
                image_count INTEGER,
                image_size TEXT,
                reasoning_effort TEXT,
                service_tier TEXT,
                effective_service_tier TEXT,
                response_adapter TEXT,
                upstream_url TEXT,
                aggregate_api_supplier_name TEXT,
                aggregate_api_url TEXT,
                status_code INTEGER,
                duration_ms INTEGER,
                first_response_ms INTEGER,
                queue_wait_ms INTEGER,
                error TEXT,
                created_at INTEGER NOT NULL
             );
             INSERT INTO request_logs (
                id, trace_id, key_id, account_id, initial_account_id, attempted_account_ids_json, initial_aggregate_api_id, attempted_aggregate_api_ids_json,
                request_path, original_path, adapted_path,
                method, request_type, model, model_type, image_count, image_size, reasoning_effort, service_tier, effective_service_tier, response_adapter, upstream_url, aggregate_api_supplier_name, aggregate_api_url, status_code, duration_ms, first_response_ms, queue_wait_ms, error, created_at
             )
             SELECT
                id, trace_id, key_id, account_id, NULL, NULL, NULL, NULL, request_path, original_path, adapted_path,
                method, NULL, model, COALESCE(NULLIF(TRIM(model_type), ''), 'text'), image_count, image_size, reasoning_effort, NULL, NULL, response_adapter, upstream_url, NULL, NULL, status_code, NULL, NULL, NULL, error, created_at
             FROM request_logs_legacy_028;
             DROP TABLE request_logs_legacy_028;",
        )?;
        tx.commit()?;

        self.ensure_request_logs_indexes()?;
        Ok(())
    }
}

/// 函数 `map_request_log_row`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - row: 参数 row
///
/// # 返回
/// 返回函数执行结果
fn map_request_log_row(row: &Row<'_>) -> Result<RequestLog> {
    Ok(RequestLog {
        trace_id: row.get(0)?,
        key_id: row.get(1)?,
        account_id: row.get(2)?,
        initial_account_id: row.get(3)?,
        attempted_account_ids_json: row.get(4)?,
        initial_aggregate_api_id: row.get(5)?,
        aggregate_api_id: row.get(6)?,
        attempted_aggregate_api_ids_json: row.get(7)?,
        aggregate_api_attempt_failures_json: row.get(8)?,
        request_path: row.get(9)?,
        original_path: row.get(10)?,
        adapted_path: row.get(11)?,
        method: row.get(12)?,
        request_type: row.get(13)?,
        model: row.get(14)?,
        model_type: row.get(15)?,
        image_count: row.get(16)?,
        image_size: row.get(17)?,
        image_results_json: row.get(18)?,
        reasoning_effort: row.get(19)?,
        service_tier: row.get(20)?,
        effective_service_tier: row.get(21)?,
        response_adapter: row.get(22)?,
        upstream_url: row.get(23)?,
        aggregate_api_supplier_name: row.get(24)?,
        aggregate_api_url: row.get(25)?,
        status_code: row.get(26)?,
        duration_ms: row.get(27)?,
        first_response_ms: row.get(28)?,
        queue_wait_ms: row.get(29)?,
        upstream_actual_cost: row.get(30)?,
        upstream_total_cost: row.get(31)?,
        upstream_duration_ms: row.get(32)?,
        upstream_first_response_ms: row.get(33)?,
        upstream_usage_synced_at: row.get(34)?,
        upstream_client_request_id: row.get(42)?,
        input_tokens: row.get(35)?,
        cached_input_tokens: row.get(36)?,
        output_tokens: row.get(37)?,
        total_tokens: row.get(38)?,
        reasoning_output_tokens: row.get(39)?,
        error: row.get(40)?,
        created_at: row.get(41)?,
    })
}

struct RequestLogSqlFilters {
    where_clause: String,
    params: Vec<Value>,
}

/// 函数 `normalize_request_log_limit`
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
fn normalize_request_log_limit(value: i64) -> i64 {
    if value <= 0 {
        200
    } else {
        value.min(1000)
    }
}

/// 函数 `build_request_log_filters`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - query: 参数 query
/// - status_filter: 参数 status_filter
///
/// # 返回
/// 返回函数执行结果
fn build_request_log_filters(
    query: Option<&str>,
    status_filter: Option<&str>,
    model_type_filter: Option<&str>,
    key_name_filter: Option<&str>,
) -> RequestLogSqlFilters {
    let mut clauses = Vec::new();
    let mut params = Vec::new();

    append_request_log_query_clause(
        request_log_query::parse_request_log_query(query),
        &mut clauses,
        &mut params,
    );
    append_status_filter_clause(status_filter, &mut clauses, &mut params);
    append_model_type_filter_clause(model_type_filter, &mut clauses, &mut params);
    append_key_name_filter_clause(key_name_filter, &mut clauses, &mut params);

    RequestLogSqlFilters {
        where_clause: if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        },
        params,
    }
}

fn append_key_name_filter_clause(
    key_name_filter: Option<&str>,
    clauses: &mut Vec<String>,
    params: &mut Vec<Value>,
) {
    let Some(key_name) = key_name_filter
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return;
    };
    // 中文注释：日志表只存 key_id，按密钥名称筛选回查 api_keys 且只做精确匹配，避免名称模糊命中。
    clauses.push("r.key_id IN (SELECT id FROM api_keys WHERE name = ?)".to_string());
    params.push(Value::Text(key_name.to_string()));
}

fn append_model_type_filter_clause(
    model_type_filter: Option<&str>,
    clauses: &mut Vec<String>,
    params: &mut Vec<Value>,
) {
    let Some(model_type) = model_type_filter
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .filter(|value| matches!(value.as_str(), "text" | "image" | "video"))
    else {
        return;
    };
    clauses.push("r.model_type = ?".to_string());
    params.push(Value::Text(model_type));
}

/// 函数 `append_request_log_query_clause`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - query: 参数 query
/// - clauses: 参数 clauses
/// - params: 参数 params
///
/// # 返回
/// 无
fn append_request_log_query_clause(
    query: request_log_query::RequestLogQuery,
    clauses: &mut Vec<String>,
    params: &mut Vec<Value>,
) {
    match query {
        request_log_query::RequestLogQuery::All => {}
        request_log_query::RequestLogQuery::FieldLike { column, pattern } => {
            clauses.push(format!("IFNULL(r.{column}, '') LIKE ?"));
            params.push(Value::Text(pattern));
        }
        request_log_query::RequestLogQuery::FieldExact { column, value } => {
            clauses.push(format!("r.{column} = ?"));
            params.push(Value::Text(value));
        }
        request_log_query::RequestLogQuery::StatusExact(status) => {
            clauses.push("r.status_code = ?".to_string());
            params.push(Value::Integer(status));
        }
        request_log_query::RequestLogQuery::StatusRange(start, end) => {
            clauses.push("r.status_code >= ? AND r.status_code <= ?".to_string());
            params.push(Value::Integer(start));
            params.push(Value::Integer(end));
        }
        request_log_query::RequestLogQuery::GlobalLike(pattern) => {
            clauses.push(
                "(r.request_path LIKE ?
                    OR IFNULL(r.initial_account_id,'') LIKE ?
                    OR IFNULL(r.attempted_account_ids_json,'') LIKE ?
                    OR IFNULL(r.initial_aggregate_api_id,'') LIKE ?
                    OR IFNULL(r.attempted_aggregate_api_ids_json,'') LIKE ?
                    OR IFNULL(r.aggregate_api_supplier_name,'') LIKE ?
                    OR IFNULL(r.aggregate_api_url,'') LIKE ?
                    OR IFNULL(r.original_path,'') LIKE ?
                    OR IFNULL(r.adapted_path,'') LIKE ?
                    OR r.method LIKE ?
                    OR IFNULL(r.request_type,'') LIKE ?
                    OR IFNULL(r.account_id,'') LIKE ?
                    OR IFNULL(r.model,'') LIKE ?
                    OR IFNULL(r.reasoning_effort,'') LIKE ?
                    OR IFNULL(r.service_tier,'') LIKE ?
                    OR IFNULL(r.effective_service_tier,'') LIKE ?
                    OR IFNULL(r.response_adapter,'') LIKE ?
                    OR IFNULL(r.error,'') LIKE ?
                    OR IFNULL(r.key_id,'') LIKE ?
                    OR IFNULL(r.trace_id,'') LIKE ?
                    OR IFNULL(r.upstream_url,'') LIKE ?
                    OR IFNULL(CAST(r.status_code AS TEXT),'') LIKE ?
                    OR IFNULL(CAST(t.input_tokens AS TEXT),'') LIKE ?
                    OR IFNULL(CAST(t.cached_input_tokens AS TEXT),'') LIKE ?
                    OR IFNULL(CAST(t.output_tokens AS TEXT),'') LIKE ?
                    OR IFNULL(CAST(t.total_tokens AS TEXT),'') LIKE ?
                    OR IFNULL(CAST(t.reasoning_output_tokens AS TEXT),'') LIKE ?
                    OR IFNULL(CAST(r.upstream_actual_cost AS TEXT),'') LIKE ?)"
                    .to_string(),
            );
            for _ in 0..28 {
                params.push(Value::Text(pattern.clone()));
            }
        }
    }
}

/// 函数 `append_status_filter_clause`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - status_filter: 参数 status_filter
/// - clauses: 参数 clauses
/// - params: 参数 params
///
/// # 返回
/// 无
fn append_status_filter_clause(
    status_filter: Option<&str>,
    clauses: &mut Vec<String>,
    params: &mut Vec<Value>,
) {
    let normalized = status_filter
        .map(str::trim)
        .unwrap_or_default()
        .to_ascii_lowercase();
    match normalized.as_str() {
        "" | "all" => {}
        "2xx" => {
            clauses.push("r.status_code >= ? AND r.status_code <= ?".to_string());
            params.push(Value::Integer(200));
            params.push(Value::Integer(299));
        }
        "4xx" => {
            clauses.push("r.status_code >= ? AND r.status_code <= ?".to_string());
            params.push(Value::Integer(400));
            params.push(Value::Integer(499));
        }
        "5xx" => {
            clauses.push("r.status_code >= ?".to_string());
            params.push(Value::Integer(500));
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "tests/request_logs_tests.rs"]
mod tests;
