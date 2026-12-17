"use client";

import { useMemo, useState } from "react";
import { ArrowDownWideNarrow, Coins, ListOrdered, Zap } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { formatCompactNumber } from "@/lib/utils/usage";
import type { ApiKeyUsageStat } from "@/types";

export type TokenUsageSortBy = "tokens" | "cost";

interface TokenUsageRankingModalProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  stats: ApiKeyUsageStat[];
  keyNames: Record<string, string>;
}

const SORT_OPTIONS: {
  value: TokenUsageSortBy;
  label: string;
  icon: typeof Zap;
}[] = [
  { value: "tokens", label: "按 Token", icon: Zap },
  { value: "cost", label: "按金额", icon: Coins },
];

/**
 * 函数 `formatTokenAmount`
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
function formatTokenAmount(value: number | null | undefined): string {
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

export default function TokenUsageRankingModal({
  open,
  onOpenChange,
  stats,
  keyNames,
}: TokenUsageRankingModalProps) {
  const [sortBy, setSortBy] = useState<TokenUsageSortBy>("tokens");

  const rows = useMemo(() => {
    const active = stats.filter(
      (item) => item.todayBillableTokens > 0 || item.todayBillableCostUsd > 0
    );
    const sorted = [...active].sort((left, right) =>
      sortBy === "cost"
        ? right.todayBillableCostUsd - left.todayBillableCostUsd
        : right.todayBillableTokens - left.todayBillableTokens
    );
    const maxTokens = sorted.reduce(
      (max, item) => Math.max(max, item.todayBillableTokens),
      0
    );
    const maxCost = sorted.reduce(
      (max, item) => Math.max(max, item.todayBillableCostUsd),
      0
    );
    return sorted.map((item, index) => {
      const label = keyNames[item.keyId] || item.keyId;
      const ratio =
        sortBy === "cost"
          ? maxCost > 0
            ? item.todayBillableCostUsd / maxCost
            : 0
          : maxTokens > 0
          ? item.todayBillableTokens / maxTokens
          : 0;
      return {
        key: item.keyId,
        rank: index + 1,
        label,
        ratio,
        tokens: formatTokenAmount(item.todayBillableTokens),
        cost: formatUsd(item.todayBillableCostUsd),
      };
    });
  }, [stats, keyNames, sortBy]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="glass-card flex max-h-[85vh] flex-col overflow-hidden border-none p-0 sm:max-w-[640px]">
        <div className="shrink-0 border-b border-border/50 px-5 pt-5 pb-3">
          <DialogHeader>
            <div className="mb-2 flex items-center gap-3">
              <div className="rounded-full bg-amber-500/10 p-2 text-amber-500">
                <Zap className="h-5 w-5" />
              </div>
              <DialogTitle>今日 Token 消耗完整榜单</DialogTitle>
            </div>
            <DialogDescription>
              共 {rows.length} 个平台密钥有消耗 · 仅统计按 token 计费的文本请求（不含 DeepSeek 与生图）
            </DialogDescription>
          </DialogHeader>

          <div className="mt-3 flex flex-wrap items-center gap-2">
            <span className="flex items-center gap-1 text-xs text-muted-foreground">
              <ArrowDownWideNarrow className="h-3.5 w-3.5" />
              排序依据
            </span>
            {SORT_OPTIONS.map((option) => {
              const Icon = option.icon;
              return (
                <Button
                  key={option.value}
                  type="button"
                  size="sm"
                  variant={sortBy === option.value ? "default" : "outline"}
                  onClick={() => setSortBy(option.value)}
                  className="gap-1.5"
                >
                  <Icon className="h-3.5 w-3.5" />
                  {option.label}
                </Button>
              );
            })}
          </div>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-3">
          {rows.length === 0 ? (
            <div className="flex h-40 items-center justify-center text-xs text-muted-foreground">
              今日暂无 Token 消耗
            </div>
          ) : (
            <div className="space-y-3">
              <div className="flex items-baseline gap-3 text-[10px] text-muted-foreground">
                <span className="flex min-w-0 flex-1 items-baseline gap-1.5">
                  <ListOrdered className="h-3 w-3" />
                  排名 / 平台密钥
                </span>
                <span className="w-24 shrink-0 text-right">Token</span>
                <span className="w-24 shrink-0 text-right">金额</span>
              </div>
              {rows.map((row) => {
                const width =
                  row.ratio <= 0 ? 0 : Math.max(3, Math.min(100, row.ratio * 100));
                return (
                  <div key={row.key} className="space-y-1">
                    <div className="flex items-baseline gap-3 text-xs">
                      <span className="flex min-w-0 flex-1 items-baseline gap-1.5">
                        <span className="shrink-0 font-mono text-[10px] text-muted-foreground">
                          {row.rank}
                        </span>
                        <span className="min-w-0 truncate" title={row.label}>
                          {row.label}
                        </span>
                      </span>
                      <span
                        className="w-24 shrink-0 text-right font-mono font-semibold"
                        title={`${row.label} · 今日 ${row.tokens} tokens`}
                      >
                        {row.tokens}
                      </span>
                      <span
                        className="w-24 shrink-0 text-right font-mono font-semibold"
                        title={`${row.label} · 今日 ${row.cost}`}
                      >
                        {row.cost}
                      </span>
                    </div>
                    <div className="h-2 w-full overflow-hidden rounded-full bg-muted/60">
                      <div
                        className="h-full rounded-full bg-amber-500 transition-all"
                        style={{ width: `${width}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}
