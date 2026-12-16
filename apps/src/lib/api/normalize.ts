"use client";

import {
  Account,
  AccountListResult,
  AccountUsage,
  AggregateApi,
  AggregateApiCreateResult,
  AggregateApiModelCatalogResult,
  AggregateApiSecretResult,
  AggregateApiTestResult,
  AggregateModelMapping,
  ApiKey,
  ApiKeyCreateResult,
  ApiKeyUsageStat,
  AppSettings,
  BackgroundTaskSettings,
  DeviceAuthInfo,
  EnvOverrideCatalogItem,
  GatewayErrorLog,
  GatewayErrorLogListResult,
  InstalledPluginSummary,
  LoginStartResult,
  ModelOption,
  PluginCatalogEntry,
  PluginCatalogResult,
  PluginCatalogTask,
  PluginRunLogSummary,
  PluginTaskSummary,
  RequestLog,
  RequestLogBodyData,
  RequestLogFilterSummary,
  RequestLogImageData,
  RequestLogImageResult,
  RequestLogListResult,
  RequestLogTodaySummary,
  RequestTokenUsageByModel,
  StartupSnapshot,
  Sub2ApiAccount,
  UsageAggregateSummary,
} from "@/types";
import {
  calcAvailability,
  getUsageDisplayBuckets,
  isLowQuotaUsage,
  toNullableNumber,
} from "@/lib/utils/usage";

const DEFAULT_BACKGROUND_TASKS: BackgroundTaskSettings = {
  usagePollingEnabled: true,
  usagePollIntervalSecs: 600,
  gatewayKeepaliveEnabled: true,
  gatewayKeepaliveIntervalSecs: 180,
  tokenRefreshPollingEnabled: true,
  tokenRefreshPollIntervalSecs: 60,
  usageRefreshWorkers: 4,
  httpWorkerFactor: 4,
  httpWorkerMin: 8,
  httpStreamWorkerFactor: 1,
  httpStreamWorkerMin: 2,
};

/**
 * 函数 `asObject`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
function asObject(payload: unknown): Record<string, unknown> {
  return payload && typeof payload === "object" && !Array.isArray(payload)
    ? (payload as Record<string, unknown>)
    : {};
}

/**
 * 函数 `asArray`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
function asArray<T = unknown>(payload: unknown): T[] {
  return Array.isArray(payload) ? payload : [];
}

/**
 * 函数 `asString`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - value: 参数 value
 * - fallback: 参数 fallback
 *
 * # 返回
 * 返回函数执行结果
 */
function asString(value: unknown, fallback = ""): string {
  return typeof value === "string" ? value.trim() : fallback;
}

/**
 * 函数 `asBoolean`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - value: 参数 value
 * - fallback: 参数 fallback
 *
 * # 返回
 * 返回函数执行结果
 */
function asBoolean(value: unknown, fallback = false): boolean {
  if (typeof value === "boolean") return value;
  if (typeof value === "number") return value !== 0;
  if (typeof value === "string") {
    const normalized = value.trim().toLowerCase();
    if (["1", "true", "yes", "on"].includes(normalized)) return true;
    if (["0", "false", "no", "off"].includes(normalized)) return false;
  }
  return fallback;
}

/**
 * 函数 `asInteger`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - value: 参数 value
 * - fallback: 参数 fallback
 * - min: 参数 min
 *
 * # 返回
 * 返回函数执行结果
 */
function asInteger(value: unknown, fallback: number, min = 0): number {
  const parsed = toNullableNumber(value);
  if (parsed == null) return fallback;
  return Math.max(min, Math.trunc(parsed));
}

/**
 * 函数 `normalizeStringRecord`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
function normalizeStringRecord(payload: unknown): Record<string, string> {
  const source = asObject(payload);
  return Object.entries(source).reduce<Record<string, string>>((result, [key, value]) => {
    result[key] = asString(value);
    return result;
  }, {});
}

/**
 * 函数 `asStringArray`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - value: 参数 value
 *
 * # 返回
 * 返回函数执行结果
 */
function asStringArray(value: unknown): string[] {
  if (Array.isArray(value)) {
    return value
      .map((item) => asString(item))
      .filter((item) => item.length > 0);
  }
  if (typeof value === "string") {
    return value
      .split(",")
      .map((item) => item.trim())
      .filter(Boolean);
  }
  return [];
}

/**
 * 函数 `normalizeUsageSnapshot`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeUsageSnapshot(payload: unknown): AccountUsage | null {
  const source = asObject(payload);
  const accountId = asString(source.accountId ?? source.account_id);
  if (!accountId) return null;

  return {
    accountId,
    availabilityStatus: asString(source.availabilityStatus ?? source.availability_status),
    usedPercent: toNullableNumber(source.usedPercent ?? source.used_percent),
    windowMinutes: toNullableNumber(source.windowMinutes ?? source.window_minutes),
    resetsAt: toNullableNumber(source.resetsAt ?? source.resets_at),
    secondaryUsedPercent: toNullableNumber(
      source.secondaryUsedPercent ?? source.secondary_used_percent
    ),
    secondaryWindowMinutes: toNullableNumber(
      source.secondaryWindowMinutes ?? source.secondary_window_minutes
    ),
    secondaryResetsAt: toNullableNumber(
      source.secondaryResetsAt ?? source.secondary_resets_at
    ),
    creditsJson: asString(source.creditsJson ?? source.credits_json) || null,
    capturedAt: toNullableNumber(source.capturedAt ?? source.captured_at),
  };
}

/**
 * 函数 `normalizeUsageList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeUsageList(payload: unknown): AccountUsage[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => normalizeUsageSnapshot(item))
    .filter((item): item is AccountUsage => Boolean(item));
}

/**
 * 函数 `buildUsageMap`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - usages: 参数 usages
 *
 * # 返回
 * 返回函数执行结果
 */
export function buildUsageMap(usages: AccountUsage[]): Map<string, AccountUsage> {
  return new Map(usages.map((item) => [item.accountId, item]));
}

/**
 * 函数 `normalizeUsageAggregateSummary`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeUsageAggregateSummary(payload: unknown): UsageAggregateSummary {
  const source = asObject(payload);
  return {
    primaryBucketCount: asInteger(source.primaryBucketCount, 0, 0),
    primaryKnownCount: asInteger(source.primaryKnownCount, 0, 0),
    primaryUnknownCount: asInteger(source.primaryUnknownCount, 0, 0),
    primaryRemainPercent: toNullableNumber(source.primaryRemainPercent),
    secondaryBucketCount: asInteger(source.secondaryBucketCount, 0, 0),
    secondaryKnownCount: asInteger(source.secondaryKnownCount, 0, 0),
    secondaryUnknownCount: asInteger(source.secondaryUnknownCount, 0, 0),
    secondaryRemainPercent: toNullableNumber(source.secondaryRemainPercent),
  };
}

/**
 * 函数 `normalizeTodaySummary`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeTodaySummary(payload: unknown): RequestLogTodaySummary {
  const source = asObject(payload);
  const inputTokens = asInteger(source.inputTokens, 0, 0);
  const cachedInputTokens = asInteger(source.cachedInputTokens, 0, 0);
  const outputTokens = asInteger(source.outputTokens, 0, 0);
  const reasoningOutputTokens = asInteger(source.reasoningOutputTokens, 0, 0);
  return {
    inputTokens,
    cachedInputTokens,
    outputTokens,
    reasoningOutputTokens,
    todayTokens: asInteger(
      source.todayTokens,
      Math.max(0, inputTokens - cachedInputTokens) + outputTokens,
      0
    ),
    actualCost: Math.max(
      0,
      toNullableNumber(source.actualCost ?? source.actual_cost) ?? 0
    ),
  };
}

/**
 * 函数 `normalizeAccount`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - item: 参数 item
 * - usage?: 参数 usage?
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeAccount(item: unknown, usage?: AccountUsage | null): Account | null {
  const source = asObject(item);
  const id = asString(source.id);
  if (!id) return null;

  const name = asString(source.label || source.name) || id;
  const groupName = asString(source.groupName ?? source.group_name);
  const status = asString(source.status);
  const statusReason = asString(source.statusReason ?? source.status_reason);
  const availability = calcAvailability(usage, { status, statusReason });
  const usageBuckets = getUsageDisplayBuckets(usage);

  return {
    id,
    name,
    group: groupName,
    priority: asInteger(source.sort ?? source.priority, 0, 0),
    label: name,
    groupName,
    sort: asInteger(source.sort ?? source.priority, 0, 0),
    status,
    statusReason,
    planType: asString(source.planType ?? source.plan_type) || null,
    planTypeRaw: asString(source.planTypeRaw ?? source.plan_type_raw) || null,
    note: asString(source.note) || null,
    tags: asStringArray(source.tags),
    isAvailable: availability.level === "ok",
    isLowQuota: isLowQuotaUsage(usage),
    lastRefreshAt: usage?.capturedAt ?? null,
    availabilityText: availability.text,
    availabilityLevel: availability.level,
    primaryRemainPercent: usageBuckets.primaryRemainPercent,
    secondaryRemainPercent: usageBuckets.secondaryRemainPercent,
    usage: usage ?? null,
  };
}

/**
 * 函数 `normalizeAccountList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 * - usages: 参数 usages
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeAccountList(
  payload: unknown,
  usages: AccountUsage[] = []
): AccountListResult {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  const usageMap = buildUsageMap(usages);
  const normalizedItems = items
    .map((item) => normalizeAccount(item, usageMap.get(asString(asObject(item).id))))
    .filter((item): item is Account => Boolean(item));

  return {
    items: normalizedItems,
    total: asInteger(source.total, normalizedItems.length, 0),
    page: asInteger(source.page, 1, 1),
    pageSize: asInteger(source.pageSize, normalizedItems.length || 20, 1),
  };
}

/**
 * 函数 `attachUsagesToAccounts`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - accounts: 参数 accounts
 * - usages: 参数 usages
 *
 * # 返回
 * 返回函数执行结果
 */
export function attachUsagesToAccounts(
  accounts: Account[],
  usages: AccountUsage[]
): Account[] {
  const usageMap = buildUsageMap(usages);
  return accounts.map((account) => normalizeAccount(account, usageMap.get(account.id)) || account);
}

/**
 * 函数 `normalizeModelOptions`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeModelOptions(payload: unknown): ModelOption[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => {
      const current = asObject(item);
      const slug = asString(current.slug);
      if (!slug) return null;
      return {
        slug,
        displayName: asString(current.displayName ?? current.display_name) || slug,
      };
    })
    .filter((item): item is ModelOption => Boolean(item));
}

/**
 * 函数 `normalizeApiKey`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - item: 参数 item
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeApiKey(item: unknown): ApiKey | null {
  const source = asObject(item);
  const id = asString(source.id);
  if (!id) return null;
  const groupName = asString(source.groupName ?? source.group_name);

  return {
    id,
    name: asString(source.name) || "未命名",
    group: groupName,
    groupName,
    model: asString(source.modelSlug ?? source.model_slug),
    modelSlug: asString(source.modelSlug ?? source.model_slug),
    reasoningEffort: asString(source.reasoningEffort ?? source.reasoning_effort),
    serviceTier: asString(source.serviceTier ?? source.service_tier),
    rotationStrategy: asString(source.rotationStrategy ?? source.rotation_strategy) || "account_rotation",
    aggregateApiId: asString(source.aggregateApiId ?? source.aggregate_api_id) || null,
    aggregateApiUrl: asString(source.aggregateApiUrl ?? source.aggregate_api_url) || null,
    protocol: asString(source.protocolType ?? source.protocol_type) || "openai_compat",
    clientType: asString(source.clientType ?? source.client_type),
    authScheme: asString(source.authScheme ?? source.auth_scheme),
    upstreamBaseUrl: asString(source.upstreamBaseUrl ?? source.upstream_base_url),
    staticHeadersJson: asString(source.staticHeadersJson ?? source.static_headers_json),
    allowedModels: asStringArray(source.allowedModels ?? source.allowed_models),
    excludedAggregateApiIds: asStringArray(
      source.excludedAggregateApiIds ?? source.excluded_aggregate_api_ids
    ),
    status: asString(source.status) || "enabled",
    createdAt: toNullableNumber(source.createdAt ?? source.created_at),
    lastUsedAt: toNullableNumber(source.lastUsedAt ?? source.last_used_at),
  };
}

/**
 * 函数 `normalizeApiKeyList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeApiKeyList(payload: unknown): ApiKey[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => normalizeApiKey(item))
    .filter((item): item is ApiKey => Boolean(item));
}

/**
 * 函数 `normalizeApiKeyCreateResult`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeApiKeyCreateResult(payload: unknown): ApiKeyCreateResult {
  const source = asObject(payload);
  return {
    id: asString(source.id),
    key: asString(source.key),
  };
}

/**
 * 函数 `normalizeModelMappings`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-12-16
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
function normalizeModelMappings(payload: unknown): AggregateModelMapping[] {
  if (Array.isArray(payload)) {
    return payload
      .map((item) => {
        const source = asObject(item);
        return {
          upstream: asString(source.upstream).trim(),
          exposed: asString(source.exposed).trim(),
          showOriginal: asBoolean(source.showOriginal ?? source.show_original),
        };
      })
      .filter((entry) => entry.upstream && entry.exposed);
  }
  // 兼容旧版 {"上游ID": "对外名"} 对象格式
  return Object.entries(asObject(payload))
    .map(([upstream, exposed]) => ({
      upstream: upstream.trim(),
      exposed: asString(exposed).trim(),
      showOriginal: false,
    }))
    .filter((entry) => entry.upstream && entry.exposed);
}

/**
 * 函数 `normalizeAggregateApi`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - item: 参数 item
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeAggregateApi(item: unknown): AggregateApi | null {
  const source = asObject(item);
  const id = asString(source.id);
  if (!id) return null;

  return {
    id,
    providerType: asString(source.providerType ?? source.provider_type) || "codex",
    supportedModels: asArray(source.supportedModels ?? source.supported_models)
      .map((model) => asString(model).trim())
      .filter(Boolean),
    modelMapping: normalizeModelMappings(
      source.modelMapping ?? source.model_mapping
    ),
    supplierName: asString(source.supplierName ?? source.supplier_name) || null,
    sort: asInteger(source.sort ?? source.priority, 0, 0),
    url: asString(source.url),
    authType: asString(source.authType ?? source.auth_type) || "apikey",
    authParams:
      source.authParams && typeof source.authParams === "object"
        ? asObject(source.authParams)
        : source.auth_params && typeof source.auth_params === "object"
          ? asObject(source.auth_params)
          : null,
    requestCompression:
      asString(source.requestCompression ?? source.request_compression) || "off",
    action:
      typeof source.action === "string"
        ? source.action
        : asString(source.action) || null,
    status: asString(source.status) || "active",
    createdAt: toNullableNumber(source.createdAt ?? source.created_at),
    updatedAt: toNullableNumber(source.updatedAt ?? source.updated_at),
    lastTestAt: toNullableNumber(source.lastTestAt ?? source.last_test_at),
    lastTestStatus: asString(source.lastTestStatus ?? source.last_test_status) || null,
    lastTestError: asString(source.lastTestError ?? source.last_test_error) || null,
    usageSyncConfigured: asBoolean(
      source.usageSyncConfigured ?? source.usage_sync_configured
    ),
    usageLastSyncAt: toNullableNumber(
      source.usageLastSyncAt ?? source.usage_last_sync_at
    ),
    usageLastSyncStatus:
      asString(source.usageLastSyncStatus ?? source.usage_last_sync_status) || null,
    usageLastSyncError:
      asString(source.usageLastSyncError ?? source.usage_last_sync_error) || null,
    sub2apiAccountId: asString(source.sub2apiAccountId ?? source.sub2api_account_id) || null,
    todayInputTokens: asInteger(
      source.todayInputTokens ?? source.today_input_tokens,
      0,
      0
    ),
    todayCachedInputTokens: asInteger(
      source.todayCachedInputTokens ?? source.today_cached_input_tokens,
      0,
      0
    ),
    todayCacheHitRate: toNullableNumber(
      source.todayCacheHitRate ?? source.today_cache_hit_rate
    ),
    activeTimeStart:
      asString(source.activeTimeStart ?? source.active_time_start) || null,
    activeTimeEnd:
      asString(source.activeTimeEnd ?? source.active_time_end) || null,
    allowedApiKeyIds: asStringArray(
      source.allowedApiKeyIds ?? source.allowed_api_key_ids
    ),
  };
}

export function normalizeSub2ApiAccount(item: unknown): Sub2ApiAccount | null {
  const source = asObject(item);
  const id = asString(source.id);
  if (!id) return null;
  return {
    id,
    baseUrl: asString(source.baseUrl ?? source.base_url),
    tokenExpiresAt: toNullableNumber(
      source.tokenExpiresAt ?? source.token_expires_at
    ),
    accountName: asString(source.accountName ?? source.account_name) || null,
    accountEmail: asString(source.accountEmail ?? source.account_email) || null,
    balance: toNullableNumber(source.balance),
    todayActualCost: toNullableNumber(source.todayActualCost ?? source.today_actual_cost),
    todayTotalCost: toNullableNumber(source.todayTotalCost ?? source.today_total_cost),
    todayRequestCount: toNullableNumber(source.todayRequestCount ?? source.today_request_count),
    updatedAt: toNullableNumber(source.updatedAt ?? source.updated_at),
    lastSyncAt: toNullableNumber(source.lastSyncAt ?? source.last_sync_at),
    lastSyncStatus: asString(source.lastSyncStatus ?? source.last_sync_status) || null,
    lastSyncError: asString(source.lastSyncError ?? source.last_sync_error) || null,
    userAgent: asString(source.userAgent ?? source.user_agent) || null,
  };
}

export function normalizeSub2ApiAccountList(payload: unknown): Sub2ApiAccount[] {
  const source = asObject(payload);
  return asArray(source.items ?? payload).map(normalizeSub2ApiAccount).filter((item): item is Sub2ApiAccount => Boolean(item));
}

export function normalizeAggregateApiUsageSummary(payload: unknown) {
  const source = asObject(payload);
  const items = asArray(source.items).map((item) => {
    const current = asObject(item);
    return {
      aggregateApiId: asString(current.aggregateApiId ?? current.aggregate_api_id),
      supplierName:
        asString(current.supplierName ?? current.supplier_name) || null,
      url: asString(current.url),
      usageDate: asString(current.usageDate ?? current.usage_date),
      actualCost:
        toNullableNumber(current.actualCost ?? current.actual_cost) ?? 0,
      totalCost: toNullableNumber(current.totalCost ?? current.total_cost),
      requestCount: toNullableNumber(current.requestCount ?? current.request_count),
      syncedAt: toNullableNumber(current.syncedAt ?? current.synced_at),
      configured: asBoolean(current.configured),
      lastSyncAt: toNullableNumber(current.lastSyncAt ?? current.last_sync_at),
      lastSyncStatus:
        asString(current.lastSyncStatus ?? current.last_sync_status) || null,
      lastSyncError:
        asString(current.lastSyncError ?? current.last_sync_error) || null,
    };
  });
  const platformKeyItems = asArray(
    source.platformKeyItems ?? source.platform_key_items
  ).map((item) => {
    const current = asObject(item);
    return {
      keyId: asString(current.keyId ?? current.key_id),
      keyName: asString(current.keyName ?? current.key_name) || null,
      groupName: asString(current.groupName ?? current.group_name) || null,
      actualCost:
        toNullableNumber(current.actualCost ?? current.actual_cost) ?? 0,
      requestCount: asInteger(
        current.requestCount ?? current.request_count,
        0,
        0
      ),
    };
  });
  return {
    usageDate: asString(source.usageDate ?? source.usage_date),
    totalActualCost:
      toNullableNumber(source.totalActualCost ?? source.total_actual_cost) ?? 0,
    mappedPlatformKeyActualCost:
      toNullableNumber(
        source.mappedPlatformKeyActualCost ?? source.mapped_platform_key_actual_cost
      ) ?? 0,
    items,
    platformKeyItems,
  };
}

export function normalizeAggregateApiModelCatalogResult(
  payload: unknown
): AggregateApiModelCatalogResult {
  const source = asObject(payload);
  return {
    id: asString(source.id),
    models: asArray(source.models)
      .map((model) => asString(model).trim())
      .filter(Boolean),
  };
}

/**
 * 函数 `normalizeAggregateApiList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeAggregateApiList(payload: unknown): AggregateApi[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => normalizeAggregateApi(item))
    .filter((item): item is AggregateApi => Boolean(item));
}

/**
 * 函数 `normalizeAggregateApiCreateResult`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeAggregateApiCreateResult(payload: unknown): AggregateApiCreateResult {
  const source = asObject(payload);
  return {
    id: asString(source.id),
    key: asString(source.key),
  };
}

export function normalizeAggregateApiSecretResult(payload: unknown): AggregateApiSecretResult {
  const source = asObject(payload);
  return {
    id: asString(source.id),
    key: asString(source.key),
    authType: asString(source.authType ?? source.auth_type) || "apikey",
    username: asString(source.username) || null,
    password: asString(source.password) || null,
  };
}

/**
 * 函数 `normalizeAggregateApiTestResult`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeAggregateApiTestResult(payload: unknown): AggregateApiTestResult {
  const source = asObject(payload);
  const errorSource = asObject(source.error);
  return {
    id: asString(source.id),
    ok: asBoolean(source.ok),
    statusCode: toNullableNumber(source.statusCode ?? source.status_code),
    error:
      asString(source.error) ||
      asString(errorSource.message) ||
      asString(source.message) ||
      null,
    model: asString(source.model ?? source.testModel ?? source.test_model) || null,
    testedAt: asInteger(source.testedAt ?? source.tested_at, 0, 0),
    latencyMs: asInteger(source.latencyMs ?? source.latency_ms, 0, 0),
  };
}

/**
 * 函数 `normalizeApiKeyUsageStats`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeApiKeyUsageStats(payload: unknown): ApiKeyUsageStat[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => {
      const current = asObject(item);
      const keyId = asString(current.keyId ?? current.key_id);
      if (!keyId) return null;
      return {
        keyId,
        todayTokens: asInteger(current.todayTokens ?? current.today_tokens, 0, 0),
        totalTokens: asInteger(current.totalTokens ?? current.total_tokens, 0, 0),
        todayActualCostUsd: Math.max(
          0,
          toNullableNumber(
            current.todayActualCostUsd ?? current.today_actual_cost_usd
          ) ?? 0
        ),
        actualCostUsd: Math.max(
          0,
          toNullableNumber(current.actualCostUsd ?? current.actual_cost_usd) ?? 0
        ),
        todayDeepseekTokens: asInteger(
          current.todayDeepseekTokens ?? current.today_deepseek_tokens,
          0,
          0
        ),
        totalDeepseekTokens: asInteger(
          current.totalDeepseekTokens ?? current.total_deepseek_tokens,
          0,
          0
        ),
        todayDeepseekCostCny: Math.max(
          0,
          toNullableNumber(
            current.todayDeepseekCostCny ?? current.today_deepseek_cost_cny
          ) ?? 0
        ),
        todayBillableTokens: asInteger(
          current.todayBillableTokens ?? current.today_billable_tokens,
          0,
          0
        ),
        todayBillableCostUsd: Math.max(
          0,
          toNullableNumber(
            current.todayBillableCostUsd ?? current.today_billable_cost_usd
          ) ?? 0
        ),
        todayImageCostUsd: Math.max(
          0,
          toNullableNumber(
            current.todayImageCostUsd ?? current.today_image_cost_usd
          ) ?? 0
        ),
        todayImageCount: asInteger(
          current.todayImageCount ?? current.today_image_count,
          0,
          0
        ),
      };
    })
    .filter((item): item is ApiKeyUsageStat => Boolean(item));
}

/**
 * 函数 `normalizePluginCatalogTask`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
/**
 * 函数 `normalizeRequestTokenUsageByModelList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-09-17
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeRequestTokenUsageByModelList(
  payload: unknown
): RequestTokenUsageByModel[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => {
      const current = asObject(item);
      const model = asString(current.model ?? current.model_name);
      if (!model) return null;
      return {
        model,
        requestCount: asInteger(
          current.requestCount ?? current.request_count,
          0,
          0
        ),
        inputTokens: asInteger(
          current.inputTokens ?? current.input_tokens,
          0,
          0
        ),
        cachedInputTokens: asInteger(
          current.cachedInputTokens ?? current.cached_input_tokens,
          0,
          0
        ),
        outputTokens: asInteger(
          current.outputTokens ?? current.output_tokens,
          0,
          0
        ),
        totalTokens: asInteger(
          current.totalTokens ?? current.total_tokens,
          0,
          0
        ),
      };
    })
    .filter((item): item is RequestTokenUsageByModel => Boolean(item));
}

export function normalizePluginCatalogTask(payload: unknown): PluginCatalogTask | null {
  const source = asObject(payload);
  const id = asString(source.id);
  if (!id) return null;

  return {
    id,
    name: asString(source.name) || id,
    description: asString(source.description) || null,
    entrypoint: asString(source.entrypoint) || "run",
    scheduleKind: asString(source.scheduleKind ?? source.schedule_kind) || "manual",
    intervalSeconds: toNullableNumber(source.intervalSeconds ?? source.interval_seconds),
    enabled: asBoolean(source.enabled, true),
  };
}

/**
 * 函数 `normalizePluginCatalogEntry`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizePluginCatalogEntry(payload: unknown): PluginCatalogEntry | null {
  const source = asObject(payload);
  const id = asString(source.id);
  if (!id) return null;
  return {
    id,
    name: asString(source.name) || id,
    version: asString(source.version) || "0.0.0",
    description: asString(source.description) || null,
    author: asString(source.author) || null,
    homepageUrl: asString(source.homepageUrl ?? source.homepage_url) || null,
    scriptUrl: asString(source.scriptUrl ?? source.script_url) || null,
    scriptBody: asString(source.scriptBody ?? source.script_body) || null,
    permissions: asArray(source.permissions).map((item) => asString(item)).filter(Boolean),
    tasks: asArray(source.tasks)
      .map((item) => normalizePluginCatalogTask(item))
      .filter((item): item is PluginCatalogTask => Boolean(item)),
    manifestVersion: asString(source.manifestVersion ?? source.manifest_version) || "1",
    category: asString(source.category) || null,
    runtimeKind: asString(source.runtimeKind ?? source.runtime_kind) || "rhai",
    tags: asArray(source.tags).map((item) => asString(item)).filter(Boolean),
    sourceUrl: asString(source.sourceUrl ?? source.source_url) || null,
  };
}

/**
 * 函数 `normalizePluginCatalogResult`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizePluginCatalogResult(payload: unknown): PluginCatalogResult {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload)
    .map((item) => normalizePluginCatalogEntry(item))
    .filter((item): item is PluginCatalogEntry => Boolean(item));
  return {
    sourceUrl: asString(source.sourceUrl ?? source.source_url),
    items,
  };
}

/**
 * 函数 `normalizeInstalledPlugin`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeInstalledPlugin(payload: unknown): InstalledPluginSummary | null {
  const source = asObject(payload);
  const pluginId = asString(source.pluginId ?? source.plugin_id);
  if (!pluginId) return null;

  return {
    pluginId,
    sourceUrl: asString(source.sourceUrl ?? source.source_url) || null,
    name: asString(source.name) || pluginId,
    version: asString(source.version) || "0.0.0",
    description: asString(source.description) || null,
    author: asString(source.author) || null,
    homepageUrl: asString(source.homepageUrl ?? source.homepage_url) || null,
    scriptUrl: asString(source.scriptUrl ?? source.script_url) || null,
    permissions: asArray(source.permissions).map((item) => asString(item)).filter(Boolean),
    status: asString(source.status) || "disabled",
    installedAt: asInteger(source.installedAt ?? source.installed_at, 0, 0),
    updatedAt: asInteger(source.updatedAt ?? source.updated_at, 0, 0),
    lastRunAt: toNullableNumber(source.lastRunAt ?? source.last_run_at),
    lastError: asString(source.lastError ?? source.last_error) || null,
    taskCount: asInteger(source.taskCount ?? source.task_count, 0, 0),
    enabledTaskCount: asInteger(source.enabledTaskCount ?? source.enabled_task_count, 0, 0),
    manifestVersion: asString(source.manifestVersion ?? source.manifest_version) || "1",
    category: asString(source.category) || null,
    runtimeKind: asString(source.runtimeKind ?? source.runtime_kind) || "rhai",
    tags: asArray(source.tags).map((item) => asString(item)).filter(Boolean),
  };
}

/**
 * 函数 `normalizePluginInstalledList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizePluginInstalledList(payload: unknown): InstalledPluginSummary[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => normalizeInstalledPlugin(item))
    .filter((item): item is InstalledPluginSummary => Boolean(item));
}

/**
 * 函数 `normalizePluginTask`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizePluginTask(payload: unknown): PluginTaskSummary | null {
  const source = asObject(payload);
  const id = asString(source.id);
  const pluginId = asString(source.pluginId ?? source.plugin_id);
  if (!id || !pluginId) return null;
  return {
    id,
    pluginId,
    pluginName: asString(source.pluginName ?? source.plugin_name) || pluginId,
    name: asString(source.name) || id,
    description: asString(source.description) || null,
    entrypoint: asString(source.entrypoint) || "run",
    scheduleKind: asString(source.scheduleKind ?? source.schedule_kind) || "manual",
    intervalSeconds: toNullableNumber(source.intervalSeconds ?? source.interval_seconds),
    enabled: asBoolean(source.enabled, true),
    nextRunAt: toNullableNumber(source.nextRunAt ?? source.next_run_at),
    lastRunAt: toNullableNumber(source.lastRunAt ?? source.last_run_at),
    lastStatus: asString(source.lastStatus ?? source.last_status) || null,
    lastError: asString(source.lastError ?? source.last_error) || null,
  };
}

/**
 * 函数 `normalizePluginTaskList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizePluginTaskList(payload: unknown): PluginTaskSummary[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => normalizePluginTask(item))
    .filter((item): item is PluginTaskSummary => Boolean(item));
}

/**
 * 函数 `normalizePluginRunLog`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizePluginRunLog(payload: unknown): PluginRunLogSummary | null {
  const source = asObject(payload);
  const id = asInteger(source.id, 0, 0);
  if (!id) return null;
  return {
    id,
    pluginId: asString(source.pluginId ?? source.plugin_id),
    pluginName: asString(source.pluginName ?? source.plugin_name) || null,
    taskId: asString(source.taskId ?? source.task_id) || null,
    taskName: asString(source.taskName ?? source.task_name) || null,
    runType: asString(source.runType ?? source.run_type) || "manual",
    status: asString(source.status) || "ok",
    startedAt: asInteger(source.startedAt ?? source.started_at, 0, 0),
    finishedAt: toNullableNumber(source.finishedAt ?? source.finished_at),
    durationMs: toNullableNumber(source.durationMs ?? source.duration_ms),
    output: source.output ?? null,
    error: asString(source.error) || null,
  };
}

/**
 * 函数 `normalizePluginRunLogList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizePluginRunLogList(payload: unknown): PluginRunLogSummary[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => normalizePluginRunLog(item))
    .filter((item): item is PluginRunLogSummary => Boolean(item));
}

/**
 * 函数 `normalizeDeviceAuthInfo`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeDeviceAuthInfo(payload: unknown): DeviceAuthInfo | null {
  const source = asObject(payload);
  const verificationUrl = asString(source.verificationUrl ?? source.verification_url);
  if (!verificationUrl) return null;

  return {
    userCodeUrl: asString(source.userCodeUrl ?? source.user_code_url),
    tokenUrl: asString(source.tokenUrl ?? source.token_url),
    verificationUrl,
    redirectUri: asString(source.redirectUri ?? source.redirect_uri),
  };
}

/**
 * 函数 `normalizeLoginStartResult`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeLoginStartResult(payload: unknown): LoginStartResult {
  const source = asObject(payload);
  const verificationUrl = asString(source.verificationUrl ?? source.verification_url);
  return {
    type: asString(source.type ?? source.loginType ?? source.login_type),
    authUrl: asString(source.authUrl ?? source.auth_url ?? verificationUrl),
    loginId: asString(source.loginId ?? source.login_id),
    verificationUrl: verificationUrl || null,
    userCode: asString(source.userCode ?? source.user_code) || null,
  };
}

function normalizeRequestLogImageResults(
  payload: unknown
): RequestLogImageResult[] {
  return asArray(payload)
    .map((item) => {
      const source = asObject(item);
      const storageKey = asString(source.storageKey ?? source.storage_key);
      const mimeType = asString(source.mimeType ?? source.mime_type);
      const byteLength = toNullableNumber(
        source.byteLength ?? source.byte_length
      );
      if (
        !storageKey ||
        !mimeType.startsWith("image/") ||
        byteLength == null ||
        !Number.isInteger(byteLength) ||
        byteLength < 0
      ) {
        return null;
      }
      return { storageKey, mimeType, byteLength };
    })
    .filter(
      (item): item is RequestLogImageResult => item !== null
    );
}

export function normalizeRequestLogImageData(
  payload: unknown
): RequestLogImageData[] {
  const source = asObject(payload);
  return asArray(source.items ?? payload)
    .map((item) => {
      const current = asObject(item);
      const storageKey = asString(current.storageKey ?? current.storage_key);
      const dataUrl = asString(current.dataUrl ?? current.data_url);
      if (!storageKey || !dataUrl.startsWith("data:image/")) {
        return null;
      }
      return { storageKey, dataUrl };
    })
    .filter((item): item is RequestLogImageData => item !== null);
}

/**
 * 函数 `normalizeRequestLogBodyData`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-09-18
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeRequestLogBodyData(
  payload: unknown
): RequestLogBodyData {
  const source = asObject(payload);
  return {
    requestBody: asString(source.requestBody ?? source.request_body),
    responseBody: asString(source.responseBody ?? source.response_body),
  };
}

/**
 * 函数 `normalizeRequestLog`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - item: 参数 item
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeRequestLog(item: unknown): RequestLog | null {
  const source = asObject(item);
  const createdAt = toNullableNumber(source.createdAt ?? source.created_at);
  const traceId = asString(source.traceId ?? source.trace_id);
  const keyId = asString(source.keyId ?? source.key_id);
  const accountId = asString(source.accountId ?? source.account_id);
  const requestPath = asString(source.requestPath ?? source.request_path);
  const method = asString(source.method);
  const id = traceId || [createdAt ?? "", method, requestPath, accountId, keyId].join("|");
  if (!id) return null;
  const durationMs = toNullableNumber(
    source.durationMs ??
      source.duration_ms ??
      source.latencyMs ??
      source.latency_ms ??
      source.elapsedMs ??
      source.elapsed_ms ??
      source.responseTimeMs ??
      source.response_time_ms
  );
  const firstResponseMs = toNullableNumber(
    source.firstResponseMs ??
      source.first_response_ms ??
      source.firstTokenMs ??
      source.first_token_ms ??
      source.ttftMs ??
      source.ttft_ms
  );
  const queueWaitMs = toNullableNumber(
    source.queueWaitMs ?? source.queue_wait_ms
  );
  const aggregateApiAttemptFailures = asArray(
    source.aggregateApiAttemptFailures ??
      source.aggregate_api_attempt_failures
  )
    .map((item) => {
      const current = asObject(item);
      return {
        aggregateApiId: asString(
          current.aggregateApiId ?? current.aggregate_api_id
        ),
        supplierName: asString(
          current.supplierName ?? current.supplier_name
        ),
        statusCode: toNullableNumber(
          current.statusCode ?? current.status_code
        ),
        error: asString(current.error),
      };
    })
    .filter(
      (current) =>
        current.aggregateApiId.length > 0 ||
        current.supplierName.length > 0 ||
        current.statusCode != null ||
        current.error.length > 0
    );

  return {
    id,
    traceId,
    keyId,
    accountId,
    initialAccountId: asString(source.initialAccountId ?? source.initial_account_id),
    attemptedAccountIds: asArray(source.attemptedAccountIds ?? source.attempted_account_ids)
      .map((value) => asString(value))
      .filter((value) => value.length > 0),
    initialAggregateApiId: asString(
      source.initialAggregateApiId ?? source.initial_aggregate_api_id
    ),
    aggregateApiId: asString(source.aggregateApiId ?? source.aggregate_api_id),
    attemptedAggregateApiIds: asArray(
      source.attemptedAggregateApiIds ?? source.attempted_aggregate_api_ids
    )
      .map((value) => asString(value))
      .filter((value) => value.length > 0),
    aggregateApiAttemptFailures,
    requestPath,
    originalPath: asString(source.originalPath ?? source.original_path),
    adaptedPath: asString(source.adaptedPath ?? source.adapted_path),
    method,
    requestType: asString(source.requestType ?? source.request_type) || "http",
    path: requestPath,
    model: asString(source.model),
    modelType: asString(source.modelType ?? source.model_type) || "text",
    imageCount: toNullableNumber(source.imageCount ?? source.image_count),
    imageSize: asString(source.imageSize ?? source.image_size),
    imageResults: normalizeRequestLogImageResults(
      source.imageResults ?? source.image_results
    ),
    reasoningEffort: asString(source.reasoningEffort ?? source.reasoning_effort),
    serviceTier: asString(source.serviceTier ?? source.service_tier),
    effectiveServiceTier: asString(
      source.effectiveServiceTier ?? source.effective_service_tier
    ),
    responseAdapter: asString(source.responseAdapter ?? source.response_adapter),
    upstreamUrl: asString(source.upstreamUrl ?? source.upstream_url),
    aggregateApiSupplierName:
      asString(
        source.aggregateApiSupplierName ?? source.aggregate_api_supplier_name
      ) || null,
    aggregateApiUrl:
      asString(source.aggregateApiUrl ?? source.aggregate_api_url) || null,
    statusCode: toNullableNumber(source.statusCode ?? source.status_code),
    inputTokens: toNullableNumber(source.inputTokens ?? source.input_tokens),
    cachedInputTokens: toNullableNumber(
      source.cachedInputTokens ?? source.cached_input_tokens
    ),
    outputTokens: toNullableNumber(source.outputTokens ?? source.output_tokens),
    totalTokens: toNullableNumber(source.totalTokens ?? source.total_tokens),
    reasoningOutputTokens: toNullableNumber(
      source.reasoningOutputTokens ?? source.reasoning_output_tokens
    ),
    hasRequestBody: asBoolean(
      source.hasRequestBody ?? source.has_request_body
    ),
    hasResponseBody: asBoolean(
      source.hasResponseBody ?? source.has_response_body
    ),
    durationMs,
    firstResponseMs,
    queueWaitMs,
    upstreamActualCost: toNullableNumber(
      source.upstreamActualCost ?? source.upstream_actual_cost
    ),
    upstreamTotalCost: toNullableNumber(
      source.upstreamTotalCost ?? source.upstream_total_cost
    ),
    upstreamDurationMs: toNullableNumber(
      source.upstreamDurationMs ?? source.upstream_duration_ms
    ),
    upstreamFirstResponseMs: toNullableNumber(
      source.upstreamFirstResponseMs ?? source.upstream_first_response_ms
    ),
    upstreamUsageSyncedAt: toNullableNumber(
      source.upstreamUsageSyncedAt ?? source.upstream_usage_synced_at
    ),
    error: asString(source.error),
    createdAt,
  };
}

/**
 * 函数 `normalizeRequestLogs`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeRequestLogs(payload: unknown): RequestLog[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items
    .map((item) => normalizeRequestLog(item))
    .filter((item): item is RequestLog => Boolean(item));
}

/**
 * 函数 `normalizeRequestLogListResult`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeRequestLogListResult(payload: unknown): RequestLogListResult {
  const source = asObject(payload);
  const items = normalizeRequestLogs(source.items ?? payload);
  return {
    items,
    total: asInteger(source.total, items.length, 0),
    page: asInteger(source.page, 1, 1),
    pageSize: asInteger(source.pageSize, items.length || 20, 1),
  };
}

export function normalizeGatewayErrorLogs(payload: unknown): GatewayErrorLog[] {
  const source = asObject(payload);
  const items = asArray(source.items ?? payload);
  return items.reduce<GatewayErrorLog[]>((result, item) => {
    const record = asObject(item);
    const stage = asString(record.stage);
    const method = asString(record.method);
    const requestPath = asString(record.requestPath ?? record.request_path);
    const createdAt = toNullableNumber(record.createdAt ?? record.created_at);
    if (!stage || !method || !requestPath) {
      return result;
    }
    result.push({
      traceId: asString(record.traceId ?? record.trace_id),
      keyId: asString(record.keyId ?? record.key_id),
      accountId: asString(record.accountId ?? record.account_id),
      requestPath,
      method,
      stage,
      errorKind: asString(record.errorKind ?? record.error_kind),
      upstreamUrl: asString(record.upstreamUrl ?? record.upstream_url),
      cfRay: asString(record.cfRay ?? record.cf_ray),
      statusCode: toNullableNumber(record.statusCode ?? record.status_code),
      compressionEnabled: asBoolean(
        record.compressionEnabled ?? record.compression_enabled,
        false
      ),
      compressionRetryAttempted: asBoolean(
        record.compressionRetryAttempted ?? record.compression_retry_attempted,
        false
      ),
      message: asString(record.message),
      createdAt,
    });
    return result;
  }, []);
}

export function normalizeGatewayErrorLogListResult(
  payload: unknown
): GatewayErrorLogListResult {
  const source = asObject(payload);
  const items = normalizeGatewayErrorLogs(source.items ?? payload);
  return {
    items,
    total: asInteger(source.total, items.length, 0),
    page: asInteger(source.page, 1, 1),
    pageSize: asInteger(source.pageSize, items.length || 10, 1),
    stages: asArray(source.stages).map((item) => asString(item)).filter(Boolean),
  };
}

/**
 * 函数 `normalizeRequestLogFilterSummary`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeRequestLogFilterSummary(
  payload: unknown
): RequestLogFilterSummary {
  const source = asObject(payload);
  return {
    totalCount: asInteger(source.totalCount, 0, 0),
    filteredCount: asInteger(source.filteredCount, 0, 0),
    successCount: asInteger(source.successCount, 0, 0),
    errorCount: asInteger(source.errorCount, 0, 0),
    totalTokens: asInteger(source.totalTokens, 0, 0),
    totalCostUsd: Math.max(0, toNullableNumber(source.totalCostUsd) ?? 0),
  };
}

/**
 * 函数 `normalizeBackgroundTasks`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeBackgroundTasks(payload: unknown): BackgroundTaskSettings {
  const source = asObject(payload);
  return {
    usagePollingEnabled: asBoolean(
      source.usagePollingEnabled,
      DEFAULT_BACKGROUND_TASKS.usagePollingEnabled
    ),
    usagePollIntervalSecs: asInteger(
      source.usagePollIntervalSecs,
      DEFAULT_BACKGROUND_TASKS.usagePollIntervalSecs,
      1
    ),
    gatewayKeepaliveEnabled: asBoolean(
      source.gatewayKeepaliveEnabled,
      DEFAULT_BACKGROUND_TASKS.gatewayKeepaliveEnabled
    ),
    gatewayKeepaliveIntervalSecs: asInteger(
      source.gatewayKeepaliveIntervalSecs,
      DEFAULT_BACKGROUND_TASKS.gatewayKeepaliveIntervalSecs,
      1
    ),
    tokenRefreshPollingEnabled: asBoolean(
      source.tokenRefreshPollingEnabled,
      DEFAULT_BACKGROUND_TASKS.tokenRefreshPollingEnabled
    ),
    tokenRefreshPollIntervalSecs: asInteger(
      source.tokenRefreshPollIntervalSecs,
      DEFAULT_BACKGROUND_TASKS.tokenRefreshPollIntervalSecs,
      1
    ),
    usageRefreshWorkers: asInteger(
      source.usageRefreshWorkers,
      DEFAULT_BACKGROUND_TASKS.usageRefreshWorkers,
      1
    ),
    httpWorkerFactor: asInteger(
      source.httpWorkerFactor,
      DEFAULT_BACKGROUND_TASKS.httpWorkerFactor,
      1
    ),
    httpWorkerMin: asInteger(
      source.httpWorkerMin,
      DEFAULT_BACKGROUND_TASKS.httpWorkerMin,
      1
    ),
    httpStreamWorkerFactor: asInteger(
      source.httpStreamWorkerFactor,
      DEFAULT_BACKGROUND_TASKS.httpStreamWorkerFactor,
      1
    ),
    httpStreamWorkerMin: asInteger(
      source.httpStreamWorkerMin,
      DEFAULT_BACKGROUND_TASKS.httpStreamWorkerMin,
      1
    ),
  };
}

/**
 * 函数 `normalizeEnvOverrideCatalog`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeEnvOverrideCatalog(payload: unknown): EnvOverrideCatalogItem[] {
  return asArray(payload).reduce<EnvOverrideCatalogItem[]>((result, item) => {
    const source = asObject(item);
    const key = asString(source.key);
    if (!key) return result;
    result.push({
      key,
      label: asString(source.label) || key,
      defaultValue: asString(source.defaultValue ?? source.default_value),
      scope: asString(source.scope),
      applyMode: asString(source.applyMode ?? source.apply_mode),
    });
    return result;
  }, []);
}

/**
 * 函数 `normalizeAppSettings`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeAppSettings(payload: unknown): AppSettings {
  const source = asObject(payload);
  return {
    updateAutoCheck: asBoolean(source.updateAutoCheck, true),
    closeToTrayOnClose: asBoolean(source.closeToTrayOnClose, false),
    closeToTraySupported: asBoolean(source.closeToTraySupported, false),
    lowTransparency: asBoolean(source.lowTransparency, false),
    lightweightModeOnCloseToTray: asBoolean(
      source.lightweightModeOnCloseToTray,
      false
    ),
    webAccessPasswordConfigured: asBoolean(
      source.webAccessPasswordConfigured,
      false
    ),
    serviceAddr: asString(source.serviceAddr) || "localhost:48760",
    serviceListenMode: asString(source.serviceListenMode) || "loopback",
    serviceListenModeOptions: asArray(source.serviceListenModeOptions).map((item) =>
      asString(item)
    ),
    routeStrategy: asString(source.routeStrategy) || "ordered",
    routeStrategyOptions: asArray(source.routeStrategyOptions).map((item) =>
      asString(item)
    ),
    freeAccountMaxModel: asString(source.freeAccountMaxModel) || "auto",
    freeAccountMaxModelOptions: asArray(source.freeAccountMaxModelOptions).map((item) =>
      asString(item)
    ),
    aggregateApiTestModel:
      asString(source.aggregateApiTestModel ?? source.aggregate_api_test_model) ||
      "gpt-5.6-terra",
    claudeUserAgentVersion:
      asString(source.claudeUserAgentVersion ?? source.claude_user_agent_version) ||
      "2.1.258",
    imageModels: asString(source.imageModels ?? source.image_models),
    videoModels: asString(source.videoModels ?? source.video_models),
    modelForwardRules: asString(source.modelForwardRules ?? source.model_forward_rules),
    accountMaxInflight: asInteger(source.accountMaxInflight, 1, 0),
    gatewayOriginator: asString(source.gatewayOriginator) || "codex_cli_rs",
    gatewayUserAgentVersion: asString(source.gatewayUserAgentVersion) || "0.101.0",
    gatewayResidencyRequirement: asString(source.gatewayResidencyRequirement),
    gatewayResidencyRequirementOptions: asArray(
      source.gatewayResidencyRequirementOptions
    ).map((item) => asString(item)),
    pluginMarketMode: asString(source.pluginMarketMode ?? source.plugin_market_mode) || "builtin",
    pluginMarketSourceUrl: asString(source.pluginMarketSourceUrl ?? source.plugin_market_source_url),
    upstreamProxyUrl: asString(source.upstreamProxyUrl),
    upstreamStreamTimeoutMs: asInteger(source.upstreamStreamTimeoutMs, 600_000, 0),
    sseKeepaliveIntervalMs: asInteger(source.sseKeepaliveIntervalMs, 15_000, 1),
    backgroundTasks: normalizeBackgroundTasks(source.backgroundTasks),
    envOverrides: normalizeStringRecord(source.envOverrides),
    envOverrideCatalog: normalizeEnvOverrideCatalog(source.envOverrideCatalog),
    envOverrideReservedKeys: asArray(source.envOverrideReservedKeys).map((item) =>
      asString(item)
    ),
    envOverrideUnsupportedKeys: asArray(source.envOverrideUnsupportedKeys).map((item) =>
      asString(item)
    ),
    theme: asString(source.theme) || "tech",
    appearancePreset: asString(source.appearancePreset) || "classic",
  };
}

/**
 * 函数 `normalizeStartupSnapshot`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - payload: 参数 payload
 *
 * # 返回
 * 返回函数执行结果
 */
export function normalizeStartupSnapshot(payload: unknown): StartupSnapshot {
  const source = asObject(payload);
  const usageSnapshots = normalizeUsageList(source.usageSnapshots);
  const usageMap = buildUsageMap(usageSnapshots);
  const accounts = asArray(source.accounts)
    .map((item) => normalizeAccount(item, usageMap.get(asString(asObject(item).id))))
    .filter((item): item is Account => Boolean(item));

  return {
    accounts,
    usageSnapshots,
    usageAggregateSummary: normalizeUsageAggregateSummary(source.usageAggregateSummary),
    apiKeys: normalizeApiKeyList(source.apiKeys),
    apiModelOptions: normalizeModelOptions(source.apiModelOptions),
    manualPreferredAccountId: asString(source.manualPreferredAccountId),
    requestLogTodaySummary: normalizeTodaySummary(source.requestLogTodaySummary),
    requestLogs: normalizeRequestLogs(source.requestLogs),
  };
}
