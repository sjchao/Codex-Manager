"use client";

import { useMemo, useState } from "react";
import {
  BarChart3,
  BrainCircuit,
  Gauge,
  Images,
  KeyRound,
  List,
  RefreshCw,
  Sparkles,
  Users,
  Wallet,
  Zap,
  type LucideIcon,
} from "lucide-react";
import TokenUsageRankingModal from "@/components/modals/token-usage-ranking-modal";
import {
  MemberQuotaBarChart,
  formatQuota,
} from "@/components/qoder/member-quota-bar-chart";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useDashboardStats } from "@/hooks/useDashboardStats";
import { usePageTransitionReady } from "@/hooks/usePageTransitionReady";
import { cn } from "@/lib/utils";
import { formatCompactNumber, formatTsFromSeconds } from "@/lib/utils/usage";
import type { QoderSharedPackage } from "@/types";

interface MetricCardProps {
  title: string;
  value: string;
  sub: string;
  icon: LucideIcon;
  color: string;
}

interface BarItem {
  label: string;
  ratio: number;
  display: string;
  secondary?: string;
  hint?: string;
}

const BAR_TONES = {
  primary: "bg-primary",
  emerald: "bg-emerald-500",
  sky: "bg-sky-500",
  violet: "bg-violet-500",
  amber: "bg-amber-500",
} as const;

type BarTone = keyof typeof BAR_TONES;

const TOP_KEY_LIMIT = 10;
const CHART_ITEM_LIMIT = 6;

/**
 * 函数 `formatCompactTokenAmount`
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
function formatCompactTokenAmount(value: number | null | undefined): string {
  const normalized =
    typeof value === "number" && Number.isFinite(value) ? Math.max(0, value) : 0;
  if (normalized < 1000) {
    return normalized.toLocaleString("zh-CN", {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    });
  }
  return formatCompactNumber(normalized, "0.00", 2, true);
}

/**
 * 函数 `formatUsd`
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
function formatUsd(value: number | null | undefined): string {
  const normalized =
    typeof value === "number" && Number.isFinite(value) ? Math.max(0, value) : 0;
  return new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: "USD",
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(normalized);
}

/**
 * Qoder 积分保留 2 位小数展示。
 */
function formatCredits(value: number | null | undefined): string {
  const normalized =
    typeof value === "number" && Number.isFinite(value) ? value : 0;
  return normalized.toLocaleString("zh-CN", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
}

/**
 * DeepSeek 费用按官网人民币价格估算，保留 2 位小数。
 */
function formatCny(value: number | null | undefined): string {
  const normalized =
    typeof value === "number" && Number.isFinite(value) ? Math.max(0, value) : 0;
  return new Intl.NumberFormat("zh-CN", {
    style: "currency",
    currency: "CNY",
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(normalized);
}

/**
 * 函数 `formatPreciseUsd`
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
function formatPreciseUsd(value: number | null | undefined): string {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return "--";
  }
  const abs = Math.abs(value);
  const digits = abs >= 100 ? 2 : abs >= 1 ? 4 : 6;
  return `$${value.toFixed(digits)}`;
}

/**
 * 函数 `formatCacheHitRate`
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
function formatCacheHitRate(value: number | null | undefined): string {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return "-";
  }
  return `${(value * 100).toFixed(1)}%`;
}

/**
 * 共享资源包余量：已购资源包时显示“剩余 / 总量”，未同步到数据时显示占位符。
 */
function formatSharedPackageRemaining(
  sharedPackage: QoderSharedPackage | null
): string {
  if (!sharedPackage) {
    return "-";
  }
  if (sharedPackage.limit > 0) {
    return `${formatQuota(sharedPackage.remaining)} / ${formatQuota(
      sharedPackage.limit
    )} 积分`;
  }
  return `${formatQuota(sharedPackage.remaining)} 积分`;
}

/**
 * 函数 `formatSub2ApiAccountLabel`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - accountName: 参数 accountName
 * - accountEmail: 参数 accountEmail
 *
 * # 返回
 * 返回函数执行结果
 */
function formatSub2ApiAccountLabel(
  accountName: string | null,
  accountEmail: string | null
): string {
  const name = String(accountName || "").trim();
  const email = String(accountEmail || "").trim();
  if (!name) {
    return email || "-";
  }
  if (!email || email === name) {
    return name;
  }
  return `${name} · ${email}`;
}

/**
 * 函数 `MetricCard`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - params: 参数 params
 *
 * # 返回
 * 返回函数执行结果
 */
function MetricCard({ title, value, sub, icon: Icon, color }: MetricCardProps) {
  return (
    <Card className="glass-card overflow-hidden border-none shadow-md backdrop-blur-md transition-all hover:scale-[1.02]">
      <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
        <CardTitle className="text-sm font-medium">{title}</CardTitle>
        <Icon className={cn("h-4 w-4", color)} />
      </CardHeader>
      <CardContent>
        <div className="text-2xl font-bold">{value}</div>
        <p className="mt-1 text-[10px] text-muted-foreground">{sub}</p>
      </CardContent>
    </Card>
  );
}

/**
 * 函数 `BarList`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - params: 参数 params
 *
 * # 返回
 * 返回函数执行结果
 */
function BarList({
  items,
  tone,
  emptyText,
  showRank = false,
}: {
  items: BarItem[];
  tone: BarTone;
  emptyText: string;
  showRank?: boolean;
}) {
  if (items.length === 0) {
    return (
      <div className="flex h-40 items-center justify-center text-xs text-muted-foreground">
        {emptyText}
      </div>
    );
  }

  return (
    <div className="space-y-3">
      {items.map((item, index) => {
        const width =
          item.ratio <= 0 ? 0 : Math.max(3, Math.min(100, item.ratio * 100));
        return (
          <div key={`${item.label}-${index}`} className="space-y-1">
            <div className="flex items-baseline justify-between gap-3 text-xs">
              <span className="flex min-w-0 flex-1 items-baseline gap-1.5">
                {showRank ? (
                  <span className="shrink-0 font-mono text-[10px] text-muted-foreground">
                    {index + 1}
                  </span>
                ) : null}
                <span className="min-w-0 truncate" title={item.label}>
                  {item.label}
                </span>
              </span>
              <span
                className="shrink-0 font-mono font-semibold"
                title={item.hint || item.label}
              >
                {item.display}
                {item.secondary ? (
                  <span className="ml-2 text-[10px] font-normal text-muted-foreground">
                    {item.secondary}
                  </span>
                ) : null}
              </span>
            </div>
            <div className="h-2 w-full overflow-hidden rounded-full bg-muted/60">
              <div
                className={cn("h-full rounded-full transition-all", BAR_TONES[tone])}
                style={{ width: `${width}%` }}
              />
            </div>
          </div>
        );
      })}
    </div>
  );
}

/**
 * 函数 `ChartSkeleton`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * 无
 *
 * # 返回
 * 返回函数执行结果
 */
function ChartSkeleton() {
  return (
    <div className="space-y-4">
      {Array.from({ length: 4 }).map((_, index) => (
        <div key={index} className="space-y-2">
          <Skeleton className="h-3 w-full" />
          <Skeleton className="h-2 w-3/4" />
        </div>
      ))}
    </div>
  );
}

export default function DashboardPage() {
  const {
    totals,
    apiKeyUsageStats,
    apiKeyNames,
    aggregateApis,
    sub2ApiAccounts,
    sub2ApiTotals,
    modelTokenUsage,
    qoderTodayTop,
    qoderMembers,
    qoderSharedPackage,
    refreshSub2ApiAccounts,
    isLoading,
    isServiceReady,
  } = useDashboardStats();
  usePageTransitionReady("/", !isServiceReady || !isLoading);
  const [tokenRankingOpen, setTokenRankingOpen] = useState(false);

  const qoderQuotaSyncedAt = useMemo(() => {
    let latest: number | null = null;
    for (const member of qoderMembers) {
      if (
        typeof member.quotaSyncedAt === "number" &&
        (latest == null || member.quotaSyncedAt > latest)
      ) {
        latest = member.quotaSyncedAt;
      }
    }
    return latest;
  }, [qoderMembers]);

  const modelItems = useMemo<BarItem[]>(() => {
    const items = modelTokenUsage
      .filter((item) => item.totalTokens > 0)
      .slice(0, CHART_ITEM_LIMIT);
    const maxTokens = items.reduce(
      (max, item) => Math.max(max, item.totalTokens),
      0
    );
    return items.map((item) => ({
      label: item.model,
      ratio: maxTokens > 0 ? item.totalTokens / maxTokens : 0,
      display: formatCompactTokenAmount(item.totalTokens),
      hint: `${item.requestCount} 次请求 · 输入 ${formatCompactTokenAmount(
        item.inputTokens
      )} · 缓存 ${formatCompactTokenAmount(
        item.cachedInputTokens
      )} · 输出 ${formatCompactTokenAmount(item.outputTokens)}`,
    }));
  }, [modelTokenUsage]);

  const supplierItems = useMemo<BarItem[]>(() => {
    return aggregateApis
      .filter(
        (api) =>
          api.todayCacheHitRate != null &&
          api.todayCacheHitRate > 0 &&
          api.todayInputTokens > 0
      )
      .sort(
        (left, right) =>
          (right.todayCacheHitRate || 0) - (left.todayCacheHitRate || 0)
      )
      .slice(0, CHART_ITEM_LIMIT)
      .map((api) => ({
        label: String(api.supplierName || "").trim() || api.url,
        ratio: Math.max(0, Math.min(1, api.todayCacheHitRate || 0)),
        display: formatCacheHitRate(api.todayCacheHitRate),
        hint: `输入 ${formatCompactTokenAmount(
          api.todayInputTokens
        )} · 缓存 ${formatCompactTokenAmount(api.todayCachedInputTokens)}`,
      }));
  }, [aggregateApis]);

  const topTokenKeyItems = useMemo<BarItem[]>(() => {
    const items = apiKeyUsageStats
      .filter((item) => item.todayBillableTokens > 0)
      .sort(
        (left, right) => right.todayBillableTokens - left.todayBillableTokens
      )
      .slice(0, TOP_KEY_LIMIT);
    const maxTokens = items.reduce(
      (max, item) => Math.max(max, item.todayBillableTokens),
      0
    );
    return items.map((item) => ({
      label: apiKeyNames[item.keyId] || item.keyId,
      ratio: maxTokens > 0 ? item.todayBillableTokens / maxTokens : 0,
      display: formatCompactTokenAmount(item.todayBillableTokens),
      secondary: formatUsd(item.todayBillableCostUsd),
      hint: `${apiKeyNames[item.keyId] || item.keyId} · 今日 ${formatCompactTokenAmount(
        item.todayBillableTokens
      )} tokens · ${formatUsd(item.todayBillableCostUsd)}（不含 DeepSeek 与生图）`,
    }));
  }, [apiKeyUsageStats, apiKeyNames]);

  const topImageKeyItems = useMemo<BarItem[]>(() => {
    const items = apiKeyUsageStats
      .filter((item) => item.todayImageCount > 0)
      .sort(
        (left, right) => right.todayImageCostUsd - left.todayImageCostUsd
      )
      .slice(0, TOP_KEY_LIMIT);
    const maxCost = items.reduce(
      (max, item) => Math.max(max, item.todayImageCostUsd),
      0
    );
    return items.map((item) => ({
      label: apiKeyNames[item.keyId] || item.keyId,
      ratio: maxCost > 0 ? item.todayImageCostUsd / maxCost : 0,
      display: formatUsd(item.todayImageCostUsd),
      secondary: `${item.todayImageCount} 张`,
      hint: `${apiKeyNames[item.keyId] || item.keyId} · 今日 ${
        item.todayImageCount
      } 张 · ${formatUsd(item.todayImageCostUsd)}`,
    }));
  }, [apiKeyUsageStats, apiKeyNames]);

  const topDeepseekKeyItems = useMemo<BarItem[]>(() => {
    const items = apiKeyUsageStats
      .filter((item) => item.todayDeepseekTokens > 0)
      .sort((left, right) => right.todayDeepseekTokens - left.todayDeepseekTokens)
      .slice(0, TOP_KEY_LIMIT);
    const maxTokens = items.reduce(
      (max, item) => Math.max(max, item.todayDeepseekTokens),
      0
    );
    return items.map((item) => ({
      label: apiKeyNames[item.keyId] || item.keyId,
      ratio: maxTokens > 0 ? item.todayDeepseekTokens / maxTokens : 0,
      display: formatCompactTokenAmount(item.todayDeepseekTokens),
      secondary: formatCny(item.todayDeepseekCostCny),
      hint: `${apiKeyNames[item.keyId] || item.keyId} · 今日预估费用 ${formatCny(
        item.todayDeepseekCostCny
      )}（按 DeepSeek 官网高峰/空闲价估算）`,
    }));
  }, [apiKeyUsageStats, apiKeyNames]);

  const topQoderMemberItems = useMemo<BarItem[]>(() => {
    const items = (qoderTodayTop?.items || []).filter(
      (item) => item.credits > 0
    );
    const maxCredits = items.reduce(
      (max, item) => Math.max(max, item.credits),
      0
    );
    return items.slice(0, TOP_KEY_LIMIT).map((item) => {
      const label =
        String(item.name || "").trim() ||
        String(item.email || "").trim() ||
        item.memberId ||
        "未知成员";
      return {
        label,
        ratio: maxCredits > 0 ? item.credits / maxCredits : 0,
        display: formatCredits(item.credits),
        hint: `${label} · 今日 ${formatCredits(item.credits)} 积分 · ${
          item.events
        } 次事件`,
      };
    });
  }, [qoderTodayTop]);

  return (
    <div className="space-y-6 animate-in fade-in duration-700">
      {!isServiceReady ? (
        <Card className="glass-card border-none shadow-sm">
          <CardContent className="pt-6 text-sm text-muted-foreground">
            服务未连接，仪表盘数据暂不可用；连接恢复后会自动继续加载。
          </CardContent>
        </Card>
      ) : null}

      <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
        {isLoading ? (
          Array.from({ length: 3 }).map((_, index) => (
            <Skeleton key={index} className="h-32 w-full rounded-2xl" />
          ))
        ) : (
          <>
            <MetricCard
              title="今日 Token"
              value={formatCompactTokenAmount(totals.todayTokens)}
              sub={`历史累计 ${formatCompactTokenAmount(totals.totalTokens)}`}
              icon={Zap}
              color="text-amber-500"
            />
            <MetricCard
              title="今日 DeepSeek Token"
              value={formatCompactTokenAmount(totals.todayDeepseekTokens)}
              sub={`历史累计 ${formatCompactTokenAmount(
                totals.totalDeepseekTokens
              )}`}
              icon={BrainCircuit}
              color="text-violet-500"
            />
            <MetricCard
              title="今日 Qoder 积分"
              value={formatCredits(qoderTodayTop?.totalCredits ?? 0)}
              sub={`今日 ${qoderTodayTop?.totalEvents ?? 0} 次事件`}
              icon={Sparkles}
              color="text-sky-500"
            />
          </>
        )}
      </div>

      <div className="grid gap-6 md:grid-cols-2 lg:grid-cols-3">
        <Card className="glass-card border-none shadow-md">
          <CardHeader className="flex flex-row items-center justify-between space-y-0">
            <CardTitle className="text-base font-semibold">Sub2API 账户</CardTitle>
            <div className="flex items-center gap-1">
              <Wallet className="h-4 w-4 text-emerald-500" />
              <Button
                variant="ghost"
                size="icon-sm"
                title="同步全部账户"
                onClick={() => refreshSub2ApiAccounts.mutate()}
                disabled={
                  !isServiceReady ||
                  sub2ApiAccounts.length === 0 ||
                  refreshSub2ApiAccounts.isPending
                }
              >
                <RefreshCw
                  className={
                    refreshSub2ApiAccounts.isPending
                      ? "h-4 w-4 animate-spin"
                      : "h-4 w-4"
                  }
                />
              </Button>
            </div>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className="space-y-3">
                <Skeleton className="h-16 w-full rounded-xl" />
                <Skeleton className="h-16 w-full rounded-xl" />
              </div>
            ) : (
              <div className="space-y-3">
                <div className="flex items-center justify-between gap-3 rounded-xl bg-accent/20 p-3">
                  <p className="font-mono text-sm font-semibold">
                    <span className="mr-1 font-sans text-[10px] font-normal text-muted-foreground">
                      今日消费
                    </span>
                    {formatUsd(sub2ApiTotals.todayActualCost)}
                  </p>
                  <p className="font-mono text-sm font-semibold">
                    <span className="mr-1 font-sans text-[10px] font-normal text-muted-foreground">
                      历史累计
                    </span>
                    {formatUsd(totals.totalCostUsd)}
                  </p>
                </div>
                {sub2ApiAccounts.length === 0 ? (
                  <div className="flex h-32 items-center justify-center text-xs text-muted-foreground">
                    暂无 Sub2API 账户，可在聚合 API 页面添加
                  </div>
                ) : (
                  <>
                    {sub2ApiAccounts.map((account) => {
                      const accountLabel = formatSub2ApiAccountLabel(
                        account.accountName,
                        account.accountEmail
                      );
                      return (
                        <div
                          key={account.id}
                          className="flex items-center justify-between gap-3 rounded-xl bg-accent/20 p-3"
                        >
                          <div className="min-w-0">
                            <p
                              className="truncate text-xs font-medium"
                              title={account.baseUrl}
                            >
                              {account.baseUrl}
                            </p>
                            <p
                              className="truncate text-[10px] text-muted-foreground"
                              title={accountLabel}
                            >
                              {accountLabel}
                            </p>
                          </div>
                          <div className="shrink-0 space-y-0.5 text-right">
                            <p className="font-mono text-sm font-semibold">
                              <span className="mr-1 font-sans text-[10px] font-normal text-muted-foreground">
                                余额
                              </span>
                              {formatPreciseUsd(account.balance)}
                            </p>
                            <p className="font-mono text-sm font-semibold">
                              <span className="mr-1 font-sans text-[10px] font-normal text-muted-foreground">
                                当日
                              </span>
                              {formatPreciseUsd(account.todayActualCost)}
                            </p>
                          </div>
                        </div>
                      );
                    })}
                    {sub2ApiTotals.lastSyncAt ? (
                      <p className="text-[10px] text-muted-foreground">
                        最后同步{" "}
                        {formatTsFromSeconds(sub2ApiTotals.lastSyncAt, "未知")}
                      </p>
                    ) : null}
                  </>
                )}
              </div>
            )}
          </CardContent>
        </Card>

        <Card className="glass-card border-none shadow-md">
          <CardHeader className="flex flex-row items-center justify-between space-y-0">
            <CardTitle className="text-base font-semibold">
              今日各模型 Token 消耗
            </CardTitle>
            <BarChart3 className="h-4 w-4 text-violet-500" />
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <ChartSkeleton />
            ) : (
              <BarList
                items={modelItems}
                tone="violet"
                emptyText="今日暂无模型调用记录"
              />
            )}
          </CardContent>
        </Card>

        <Card className="glass-card border-none shadow-md">
          <CardHeader className="flex flex-row items-center justify-between space-y-0">
            <CardTitle className="text-base font-semibold">
              今日供应商缓存命中率
            </CardTitle>
            <Gauge className="h-4 w-4 text-sky-500" />
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <ChartSkeleton />
            ) : (
              <BarList
                items={supplierItems}
                tone="sky"
                emptyText="今日暂无可用缓存命中数据"
              />
            )}
          </CardContent>
        </Card>
      </div>

      <Card className="glass-card border-none shadow-md">
        <CardHeader className="flex flex-row items-center justify-between gap-3 space-y-0">
          <div>
            <CardTitle className="text-base font-semibold">
              Qoder成员套餐额度
            </CardTitle>
            <p className="mt-1 text-[10px] text-muted-foreground">
              共享资源包余量{" "}
              <span className="font-mono text-xs font-semibold text-foreground">
                {formatSharedPackageRemaining(qoderSharedPackage)}
              </span>
            </p>
          </div>
          <div className="flex items-center gap-2">
            {qoderQuotaSyncedAt ? (
              <span className="text-[10px] text-muted-foreground">
                额度更新于 {formatTsFromSeconds(qoderQuotaSyncedAt)}
              </span>
            ) : null}
            <Users className="h-4 w-4 text-primary" />
          </div>
        </CardHeader>
        <CardContent>
          {isLoading ? (
            <Skeleton className="h-60 w-full rounded-2xl" />
          ) : (
            <MemberQuotaBarChart
              members={qoderMembers}
              emptyText="暂无占席位的成员数据（未配置或尚未同步 Qoder）"
            />
          )}
        </CardContent>
      </Card>

      <div className="grid gap-6 md:grid-cols-2 lg:grid-cols-4">
        <Card className="glass-card border-none shadow-md">
          <CardHeader className="flex flex-row items-center justify-between space-y-0">
            <CardTitle className="text-base font-semibold">
              今日 Token Top 10
            </CardTitle>
            <div className="flex items-center gap-1">
              <Button
                type="button"
                variant="ghost"
                size="xs"
                onClick={() => setTokenRankingOpen(true)}
                className="gap-1 text-muted-foreground"
              >
                <List className="h-3.5 w-3.5" />
                查看全部
              </Button>
              <Zap className="h-4 w-4 text-amber-500" />
            </div>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <ChartSkeleton />
            ) : (
              <BarList
                items={topTokenKeyItems}
                tone="amber"
                emptyText="今日暂无 Token 消耗"
                showRank
              />
            )}
          </CardContent>
        </Card>

        <Card className="glass-card border-none shadow-md">
          <CardHeader className="flex flex-row items-center justify-between space-y-0">
            <CardTitle className="text-base font-semibold">
              今日生图 Top 10
            </CardTitle>
            <Images className="h-4 w-4 text-emerald-500" />
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <ChartSkeleton />
            ) : (
              <BarList
                items={topImageKeyItems}
                tone="emerald"
                emptyText="今日暂无生图记录"
                showRank
              />
            )}
          </CardContent>
        </Card>

        <Card className="glass-card border-none shadow-md">
          <CardHeader className="flex flex-row items-center justify-between space-y-0">
            <CardTitle className="text-base font-semibold">
              今日 DeepSeek 用量 Top 10
            </CardTitle>
            <KeyRound className="h-4 w-4 text-violet-500" />
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <ChartSkeleton />
            ) : (
              <BarList
                items={topDeepseekKeyItems}
                tone="violet"
                emptyText="今日暂无 DeepSeek 用量"
                showRank
              />
            )}
          </CardContent>
        </Card>

        <Card className="glass-card border-none shadow-md">
          <CardHeader className="flex flex-row items-center justify-between space-y-0">
            <CardTitle className="text-base font-semibold">
              今日 Qoder 积分 Top 10
            </CardTitle>
            <Sparkles className="h-4 w-4 text-sky-500" />
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <ChartSkeleton />
            ) : (
              <BarList
                items={topQoderMemberItems}
                tone="primary"
                emptyText="今日暂无 Qoder 积分消耗"
                showRank
              />
            )}
          </CardContent>
        </Card>
      </div>

      <TokenUsageRankingModal
        open={tokenRankingOpen}
        onOpenChange={setTokenRankingOpen}
        stats={apiKeyUsageStats}
        keyNames={apiKeyNames}
      />
    </div>
  );
}
