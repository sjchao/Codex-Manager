export type AvailabilityLevel = "ok" | "warn" | "bad" | "unknown";

export type RuntimeMode = "desktop-tauri" | "web-gateway" | "unsupported-web";

export interface RuntimeCapabilities {
  mode: RuntimeMode;
  rpcBaseUrl: string;
  canManageService: boolean;
  canSelfUpdate: boolean;
  canCloseToTray: boolean;
  canOpenLocalDir: boolean;
  canUseBrowserFileImport: boolean;
  canUseBrowserDownloadExport: boolean;
  unsupportedReason?: string | null;
}

export interface ServiceStatus {
  connected: boolean;
  version: string;
  uptime: number;
  addr: string;
}

export interface AccountUsage {
  accountId: string;
  availabilityStatus: string;
  usedPercent: number | null;
  windowMinutes: number | null;
  resetsAt: number | null;
  secondaryUsedPercent: number | null;
  secondaryWindowMinutes: number | null;
  secondaryResetsAt: number | null;
  creditsJson: string | null;
  capturedAt: number | null;
}

export interface Account {
  id: string;
  name: string;
  group: string;
  priority: number;
  label: string;
  groupName: string;
  sort: number;
  status: string;
  statusReason: string;
  planType: string | null;
  planTypeRaw: string | null;
  note: string | null;
  tags: string[];
  isAvailable: boolean;
  isLowQuota: boolean;
  lastRefreshAt: number | null;
  availabilityText: string;
  availabilityLevel: AvailabilityLevel;
  primaryRemainPercent: number | null;
  secondaryRemainPercent: number | null;
  usage: AccountUsage | null;
}

export interface AccountListResult {
  items: Account[];
  total: number;
  page: number;
  pageSize: number;
}

export interface UsageAggregateSummary {
  primaryBucketCount: number;
  primaryKnownCount: number;
  primaryUnknownCount: number;
  primaryRemainPercent: number | null;
  secondaryBucketCount: number;
  secondaryKnownCount: number;
  secondaryUnknownCount: number;
  secondaryRemainPercent: number | null;
}

export interface ApiKey {
  id: string;
  name: string;
  group: string;
  groupName: string;
  model: string;
  modelSlug: string;
  reasoningEffort: string;
  serviceTier: string;
  rotationStrategy: string;
  aggregateApiId: string | null;
  aggregateApiUrl: string | null;
  protocol: string;
  clientType: string;
  authScheme: string;
  upstreamBaseUrl: string;
  staticHeadersJson: string;
  allowedModels: string[];
  excludedAggregateApiIds: string[];
  status: string;
  createdAt: number | null;
  lastUsedAt: number | null;
}

export interface ApiKeyCreateResult {
  id: string;
  key: string;
}

export interface AggregateModelMapping {
  /** 上游模型ID */
  upstream: string;
  /** 对外模型名 */
  exposed: string;
  /** 是否在模型列表同时显示原始上游ID */
  showOriginal: boolean;
}

export interface AggregateApi {
  id: string;
  providerType: string;
  supportedModels: string[];
  /** 模型映射条目（严格区分大小写） */
  modelMapping: AggregateModelMapping[];
  supplierName: string | null;
  sort: number;
  url: string;
  authType: string;
  authParams: Record<string, unknown> | null;
  requestCompression: string;
  action: string | null;
  status: string;
  createdAt: number | null;
  updatedAt: number | null;
  lastTestAt: number | null;
  lastTestStatus: string | null;
  lastTestError: string | null;
  usageSyncConfigured: boolean;
  usageLastSyncAt: number | null;
  usageLastSyncStatus: string | null;
  usageLastSyncError: string | null;
  sub2apiAccountId: string | null;
  todayInputTokens: number;
  todayCachedInputTokens: number;
  todayCacheHitRate: number | null;
  activeTimeStart: string | null;
  activeTimeEnd: string | null;
  /** 仅开放给这些平台密钥；为空表示对所有平台密钥开放 */
  allowedApiKeyIds: string[];
}

export interface Sub2ApiAccount {
  id: string;
  baseUrl: string;
  tokenExpiresAt: number | null;
  accountName: string | null;
  accountEmail: string | null;
  balance: number | null;
  todayActualCost: number | null;
  todayTotalCost: number | null;
  todayRequestCount: number | null;
  updatedAt: number | null;
  lastSyncAt: number | null;
  lastSyncStatus: string | null;
  lastSyncError: string | null;
  userAgent: string | null;
}

export interface QoderSettings {
  baseUrl: string;
  organizationId: string;
  hasApiKey: boolean;
  enabled: boolean;
  backfillDays: number;
}

export interface QoderSyncStatus {
  configured: boolean;
  enabled: boolean;
  running: boolean;
  lastSyncAt: number | null;
  lastSyncStatus: string | null;
  lastSyncError: string | null;
  lastEventAt: number | null;
  coveredUntil: number | null;
  backfillFrom: number | null;
  eventCount: number;
  memberCount: number;
  dataFromDay: string | null;
  dataToDay: string | null;
}

export interface QoderSettingsResult {
  settings: QoderSettings;
  status: QoderSyncStatus;
}

export interface QoderSyncTriggerResult {
  started: boolean;
}

export interface QoderModelUsage {
  modelTier: string;
  credits: number;
  events: number;
}

export interface QoderUsageBucket {
  key: string;
  label: string;
  credits: number;
  events: number;
  models: QoderModelUsage[];
}

export interface QoderMemberQuota {
  memberId: string;
  name: string | null;
  email: string | null;
  role: string | null;
  status: string | null;
  deletedAt: string | null;
  planUsed: number | null;
  planLimit: number | null;
  resourceUsed: number | null;
  resourceLimit: number | null;
  totalUsed: number | null;
  totalLimit: number | null;
  sharedUsed: number | null;
  sharedLimit: number | null;
  cycleCredits: number | null;
  cycleSharedCredits: number | null;
  cycleEvents: number | null;
  quotaUnit: string | null;
  quotaStatus: string | null;
  nextResetAt: string | null;
  quotaSyncedAt: number | null;
}

export interface QoderSharedPackage {
  limit: number;
  remaining: number;
  syncedAt: number | null;
}

export interface QoderOverview {
  startDay: string;
  endDay: string;
  bucketUnit: string;
  totalCredits: number;
  totalEvents: number;
  activeMembers: number;
  memberCount: number;
  models: QoderModelUsage[];
  buckets: QoderUsageBucket[];
  members: QoderMemberQuota[];
  sharedPackage: QoderSharedPackage | null;
}

export interface QoderUsageEventItem {
  eventId: string;
  occurredAt: number;
  day: string;
  memberId: string | null;
  name: string | null;
  email: string | null;
  modelTier: string;
  source: string | null;
  operation: string | null;
  credits: number;
  cost: number | null;
}

export interface QoderUsageEventList {
  items: QoderUsageEventItem[];
  total: number;
  page: number;
  pageSize: number;
}

export interface QoderTopMember {
  memberId: string;
  name: string | null;
  email: string | null;
  credits: number;
  events: number;
}

export interface QoderTodayTop {
  day: string;
  totalCredits: number;
  totalEvents: number;
  items: QoderTopMember[];
}

export interface AggregateApiUsageDailySummary {
  aggregateApiId: string;
  supplierName: string | null;
  url: string;
  usageDate: string;
  actualCost: number;
  totalCost: number | null;
  requestCount: number | null;
  syncedAt: number | null;
  configured: boolean;
  lastSyncAt: number | null;
  lastSyncStatus: string | null;
  lastSyncError: string | null;
}

export interface AggregateApiPlatformKeyUsageDailySummary {
  keyId: string;
  keyName: string | null;
  groupName: string | null;
  actualCost: number;
  requestCount: number;
}

export interface AggregateApiUsageSummary {
  usageDate: string;
  totalActualCost: number;
  mappedPlatformKeyActualCost: number;
  items: AggregateApiUsageDailySummary[];
  platformKeyItems: AggregateApiPlatformKeyUsageDailySummary[];
}

export interface AggregateApiModelCatalogResult {
  id: string;
  models: string[];
}

export interface AggregateApiCreateResult {
  id: string;
  key: string;
}

export interface AggregateApiSecretResult {
  id: string;
  key: string;
  authType: string;
  username: string | null;
  password: string | null;
}

export interface AggregateApiTestResult {
  id: string;
  ok: boolean;
  statusCode: number | null;
  error: string | null;
  model: string | null;
  testedAt: number;
  latencyMs: number;
}

export interface ApiKeyUsageStat {
  keyId: string;
  todayTokens: number;
  totalTokens: number;
  todayActualCostUsd: number;
  actualCostUsd: number;
  todayDeepseekTokens: number;
  totalDeepseekTokens: number;
  todayDeepseekCostCny: number;
  /** 今日按 token 计费的文本用量（已排除 DeepSeek 与生图） */
  todayBillableTokens: number;
  /** 今日按 token 计费的文本请求真实花费（美元，不含 DeepSeek 与生图） */
  todayBillableCostUsd: number;
  todayImageCostUsd: number;
  todayImageCount: number;
}

export interface PluginCatalogTask {
  id: string;
  name: string;
  description: string | null;
  entrypoint: string;
  scheduleKind: string;
  intervalSeconds: number | null;
  enabled: boolean;
}

export interface PluginCatalogEntry {
  id: string;
  name: string;
  version: string;
  description: string | null;
  author: string | null;
  homepageUrl: string | null;
  scriptUrl: string | null;
  scriptBody: string | null;
  permissions: string[];
  tasks: PluginCatalogTask[];
  manifestVersion: string;
  category: string | null;
  runtimeKind: string;
  tags: string[];
  sourceUrl: string | null;
}

export interface InstalledPluginSummary {
  pluginId: string;
  sourceUrl: string | null;
  name: string;
  version: string;
  description: string | null;
  author: string | null;
  homepageUrl: string | null;
  scriptUrl: string | null;
  permissions: string[];
  status: string;
  installedAt: number;
  updatedAt: number;
  lastRunAt: number | null;
  lastError: string | null;
  taskCount: number;
  enabledTaskCount: number;
  manifestVersion: string;
  category: string | null;
  runtimeKind: string;
  tags: string[];
}

export interface PluginTaskSummary {
  id: string;
  pluginId: string;
  pluginName: string;
  name: string;
  description: string | null;
  entrypoint: string;
  scheduleKind: string;
  intervalSeconds: number | null;
  enabled: boolean;
  nextRunAt: number | null;
  lastRunAt: number | null;
  lastStatus: string | null;
  lastError: string | null;
}

export interface PluginRunLogSummary {
  id: number;
  pluginId: string;
  pluginName: string | null;
  taskId: string | null;
  taskName: string | null;
  runType: string;
  status: string;
  startedAt: number;
  finishedAt: number | null;
  durationMs: number | null;
  output: unknown | null;
  error: string | null;
}

export interface PluginCatalogResult {
  sourceUrl: string;
  items: PluginCatalogEntry[];
}

export interface ModelOption {
  slug: string;
  displayName: string;
}

export interface RequestLogAggregateApiAttemptFailure {
  aggregateApiId: string;
  supplierName: string;
  statusCode: number | null;
  error: string;
}

export interface RequestLogImageResult {
  storageKey: string;
  mimeType: string;
  byteLength: number;
}

export interface RequestLogImageData {
  storageKey: string;
  dataUrl: string;
}

export interface RequestLogBodyData {
  requestBody: string;
  responseBody: string;
}

export interface RequestLog {
  id: string;
  traceId: string;
  keyId: string;
  accountId: string;
  initialAccountId: string;
  attemptedAccountIds: string[];
  initialAggregateApiId: string;
  aggregateApiId: string;
  attemptedAggregateApiIds: string[];
  aggregateApiAttemptFailures: RequestLogAggregateApiAttemptFailure[];
  requestPath: string;
  originalPath: string;
  adaptedPath: string;
  method: string;
  requestType: string;
  path: string;
  model: string;
  modelType: string;
  imageCount: number | null;
  imageSize: string;
  imageResults: RequestLogImageResult[];
  reasoningEffort: string;
  serviceTier: string;
  effectiveServiceTier: string;
  responseAdapter: string;
  upstreamUrl: string;
  aggregateApiSupplierName: string | null;
  aggregateApiUrl: string | null;
  statusCode: number | null;
  inputTokens: number | null;
  cachedInputTokens: number | null;
  outputTokens: number | null;
  totalTokens: number | null;
  reasoningOutputTokens: number | null;
  hasRequestBody: boolean;
  hasResponseBody: boolean;
  durationMs: number | null;
  firstResponseMs: number | null;
  queueWaitMs: number | null;
  upstreamActualCost: number | null;
  upstreamTotalCost: number | null;
  upstreamDurationMs: number | null;
  upstreamFirstResponseMs: number | null;
  upstreamUsageSyncedAt: number | null;
  error: string;
  createdAt: number | null;
}

export interface RequestLogListResult {
  items: RequestLog[];
  total: number;
  page: number;
  pageSize: number;
}

export interface GatewayErrorLog {
  traceId: string;
  keyId: string;
  accountId: string;
  requestPath: string;
  method: string;
  stage: string;
  errorKind: string;
  upstreamUrl: string;
  cfRay: string;
  statusCode: number | null;
  compressionEnabled: boolean;
  compressionRetryAttempted: boolean;
  message: string;
  createdAt: number | null;
}

export interface GatewayErrorLogListResult {
  items: GatewayErrorLog[];
  total: number;
  page: number;
  pageSize: number;
  stages: string[];
}

export interface RequestLogFilterSummary {
  totalCount: number;
  filteredCount: number;
  successCount: number;
  errorCount: number;
  totalTokens: number;
  totalCostUsd: number;
}

export interface LoginStatusResult {
  status: string;
  error: string;
}

export interface RequestTokenUsageByModel {
  model: string;
  requestCount: number;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  totalTokens: number;
}

export interface RequestLogTodaySummary {
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  reasoningOutputTokens: number;
  todayTokens: number;
  actualCost: number;
}

export interface DeviceAuthInfo {
  userCodeUrl: string;
  tokenUrl: string;
  verificationUrl: string;
  redirectUri: string;
}

export interface LoginStartResult {
  type: string;
  authUrl?: string | null;
  loginId: string;
  verificationUrl?: string | null;
  userCode?: string | null;
}

export interface CurrentAccessTokenAccount {
  type: string;
  accountId: string;
  email: string;
  planType: string;
  planTypeRaw?: string | null;
  chatgptAccountId: string | null;
  workspaceId: string | null;
  status: string;
}

export interface CurrentAccessTokenAccountReadResult {
  account: CurrentAccessTokenAccount | null;
  requiresOpenaiAuth: boolean;
}

export interface ChatgptAuthTokensRefreshResult {
  accessToken: string;
  chatgptAccountId: string;
  chatgptPlanType: string | null;
}

export interface EnvOverrideCatalogItem {
  key: string;
  label: string;
  defaultValue: string;
  scope: string;
  applyMode: string;
}

export interface BackgroundTaskSettings {
  usagePollingEnabled: boolean;
  usagePollIntervalSecs: number;
  gatewayKeepaliveEnabled: boolean;
  gatewayKeepaliveIntervalSecs: number;
  tokenRefreshPollingEnabled: boolean;
  tokenRefreshPollIntervalSecs: number;
  usageRefreshWorkers: number;
  httpWorkerFactor: number;
  httpWorkerMin: number;
  httpStreamWorkerFactor: number;
  httpStreamWorkerMin: number;
}

export interface AppSettings {
  updateAutoCheck: boolean;
  closeToTrayOnClose: boolean;
  closeToTraySupported: boolean;
  lowTransparency: boolean;
  lightweightModeOnCloseToTray: boolean;
  webAccessPasswordConfigured: boolean;
  serviceAddr: string;
  serviceListenMode: string;
  serviceListenModeOptions: string[];
  routeStrategy: string;
  routeStrategyOptions: string[];
  freeAccountMaxModel: string;
  freeAccountMaxModelOptions: string[];
  aggregateApiTestModel: string;
  claudeUserAgentVersion: string;
  imageModels: string;
  videoModels: string;
  modelForwardRules: string;
  accountMaxInflight: number;
  gatewayOriginator: string;
  gatewayUserAgentVersion: string;
  gatewayResidencyRequirement: string;
  gatewayResidencyRequirementOptions: string[];
  pluginMarketMode: string;
  pluginMarketSourceUrl: string;
  upstreamProxyUrl: string;
  upstreamStreamTimeoutMs: number;
  sseKeepaliveIntervalMs: number;
  backgroundTasks: BackgroundTaskSettings;
  envOverrides: Record<string, string>;
  envOverrideCatalog: EnvOverrideCatalogItem[];
  envOverrideReservedKeys: string[];
  envOverrideUnsupportedKeys: string[];
  theme: string;
  appearancePreset: string;
  [key: string]: unknown;
}

export interface ServiceInitializationResult {
  userAgent: string;
  codexHome: string;
  platformFamily: string;
  platformOs: string;
}

export interface StartupSnapshot {
  accounts: Account[];
  usageSnapshots: AccountUsage[];
  usageAggregateSummary: UsageAggregateSummary;
  apiKeys: ApiKey[];
  apiModelOptions: ModelOption[];
  manualPreferredAccountId: string;
  requestLogTodaySummary: RequestLogTodaySummary;
  requestLogs: RequestLog[];
}
