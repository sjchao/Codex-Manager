"use client";

import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowUp,
  Clock,
  Copy,
  Database,
  Eye,
  EyeOff,
  Link2,
  MoreVertical,
  Plus,
  RefreshCw,
  Settings2,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { toast } from "sonner";
import { AggregateApiModal } from "@/components/modals/aggregate-api-modal";
import { ConfirmDialog } from "@/components/modals/confirm-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { accountClient } from "@/lib/api/account-client";
import { copyTextToClipboard } from "@/lib/utils/clipboard";
import { formatCompactNumber, formatTsFromSeconds } from "@/lib/utils/usage";
import { useAppStore } from "@/lib/store/useAppStore";
import { useDesktopPageActive } from "@/hooks/useDesktopPageActive";
import { useDeferredDesktopActivation } from "@/hooks/useDeferredDesktopActivation";
import { usePageTransitionReady } from "@/hooks/usePageTransitionReady";
import { useRuntimeCapabilities } from "@/hooks/useRuntimeCapabilities";
import {
  AggregateApi,
  AggregateApiSecretResult,
  AggregateApiTestResult,
  AggregateModelMapping,
} from "@/types";
import { Sub2ApiAccountsPanel } from "./sub2api-accounts-panel";

const AGGREGATE_API_PROVIDER_LABELS: Record<string, string> = {
  codex: "Codex",
  claude: "Claude",
};

const AGGREGATE_API_PROVIDER_FILTER_LABELS: Record<string, string> = {
  all: "全部类型",
  codex: "Codex",
  claude: "Claude",
};

type AggregateApiTab = "apis" | "sub2api";

/**
 * 函数 `getTestBadge`
 *
 * 作者: gaohongshun
 *
 * 时间: 2026-04-02
 *
 * # 参数
 * - api: 参数 api
 *
 * # 返回
 * 返回函数执行结果
 */
function getTestBadge(api: AggregateApi) {
  if (api.lastTestStatus === "success") {
    return (
      <Badge className="border-green-500/20 bg-green-500/10 text-green-500">
        成功
      </Badge>
    );
  }
  if (api.lastTestStatus === "failed") {
    return (
      <Badge className="border-red-500/20 bg-red-500/10 text-red-500">
        失败
      </Badge>
    );
  }
  return <Badge variant="secondary">未测试</Badge>;
}

function formatLatencyText(latencyMs: number | null | undefined) {
  if (typeof latencyMs !== "number" || !Number.isFinite(latencyMs) || latencyMs < 0) {
    return null;
  }
  return `${Math.round(latencyMs)} ms`;
}

function formatCompactTokenAmount(value: number): string {
  return formatCompactNumber(value, "0", 2, true);
}

function formatCacheHitRateLabel(rate: number | null): string {
  if (typeof rate !== "number" || !Number.isFinite(rate)) {
    return "-";
  }
  return `${(rate * 100).toFixed(1)}%`;
}

/** 支持模型列展示映射后的对外模型名；未映射的保持原 ID，开启开关的映射同时保留原始上游 ID。 */
function getDisplayedModels(api: AggregateApi): string[] {
  const mappingByUpstream = new Map<string, AggregateModelMapping[]>();
  for (const entry of api.modelMapping || []) {
    const upstream = entry.upstream.trim();
    const entries = mappingByUpstream.get(upstream);
    if (entries) {
      entries.push(entry);
    } else {
      mappingByUpstream.set(upstream, [entry]);
    }
  }
  const seen = new Set<string>();
  const models: string[] = [];
  const push = (value: string) => {
    const slug = value.trim();
    if (!slug || seen.has(slug)) return;
    seen.add(slug);
    models.push(slug);
  };
  for (const model of api.supportedModels) {
    const slug = model.trim();
    const entries = mappingByUpstream.get(slug);
    if (entries && entries.length > 0) {
      for (const entry of entries) push(entry.exposed);
      if (entries.some((entry) => entry.showOriginal)) push(slug);
    } else {
      push(slug);
    }
  }
  for (const entry of api.modelMapping || []) {
    push(entry.exposed);
    if (entry.showOriginal) push(entry.upstream);
  }
  return models;
}

function isNowWithinActiveTimeWindow(
  start: string | null,
  end: string | null,
): boolean | null {
  if (!start || !end) return null;
  const [startHour, startMinute] = start.split(":").map(Number);
  const [endHour, endMinute] = end.split(":").map(Number);
  if (![startHour, startMinute, endHour, endMinute].every(Number.isFinite)) {
    return null;
  }
  const now = new Date();
  const minutes = now.getHours() * 60 + now.getMinutes();
  const startMinutes = startHour * 60 + startMinute;
  const endMinutes = endHour * 60 + endMinute;
  if (startMinutes === endMinutes) return true;
  return startMinutes < endMinutes
    ? minutes >= startMinutes && minutes < endMinutes
    : minutes >= startMinutes || minutes < endMinutes;
}

export default function AggregateApiPage() {
  const queryClient = useQueryClient();
  const serviceStatus = useAppStore((state) => state.serviceStatus);
  const { canAccessManagementRpc } = useRuntimeCapabilities();
  const isServiceReady = canAccessManagementRpc && serviceStatus.connected;
  const isPageActive = useDesktopPageActive("/aggregate-api/");
  const isQueryEnabled = useDeferredDesktopActivation(isServiceReady);
  const [activeTab, setActiveTab] = useState<AggregateApiTab>("apis");
  const [modalOpen, setModalOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [deleteId, setDeleteId] = useState<string | null>(null);
  const [providerFilter, setProviderFilter] = useState("all");
  const [revealedSecrets, setRevealedSecrets] = useState<
    Record<string, AggregateApiSecretResult>
  >({});
  const [latestTestResults, setLatestTestResults] = useState<
    Record<string, AggregateApiTestResult>
  >({});
  const [loadingSecretId, setLoadingSecretId] = useState<string | null>(null);
  const [testingApiIds, setTestingApiIds] = useState<Record<string, true>>({});

  const { data: aggregateApis = [], isLoading } = useQuery({
    queryKey: ["aggregate-apis"],
    queryFn: () => accountClient.listAggregateApis(),
    enabled: isQueryEnabled,
    retry: 1,
  });

  usePageTransitionReady("/aggregate-api/", !isServiceReady || !isLoading);

  useEffect(() => {
    if (isPageActive) return;
    setModalOpen(false);
    setEditingId(null);
    setDeleteId(null);
  }, [isPageActive]);

  const editingApi = useMemo(
    () => aggregateApis.find((item) => item.id === editingId) || null,
    [aggregateApis, editingId],
  );

  const filteredAggregateApis = useMemo(() => {
    if (providerFilter === "all") {
      return aggregateApis;
    }
    return aggregateApis.filter((api) => api.providerType === providerFilter);
  }, [aggregateApis, providerFilter]);

  const defaultCreateSort = useMemo(() => {
    const maxSort = aggregateApis.reduce(
      (max, api) => Math.max(max, Number(api.sort) || 0),
      0,
    );
    return maxSort + 5;
  }, [aggregateApis]);

  /**
   * 函数 `renderTestStatus`
   *
   * 作者: gaohongshun
   *
   * 时间: 2026-04-02
   *
   * # 参数
   * - api: 参数 api
   *
   * # 返回
   * 返回函数执行结果
   */
  const renderTestStatus = (api: AggregateApi) => {
    const latestResult = latestTestResults[api.id];
    const effectiveStatus =
      latestResult?.ok === true
        ? "success"
        : latestResult?.ok === false
          ? "failed"
          : api.lastTestStatus;
    const effectiveError =
      latestResult?.ok === false
        ? latestResult.error || api.lastTestError
        : api.lastTestError;
    const badge = getTestBadge({
      ...api,
      lastTestStatus: effectiveStatus ?? null,
    });
    if (effectiveStatus !== "failed" || !effectiveError) {
      return badge;
    }

    return (
      <Tooltip>
        <TooltipTrigger render={<div />} className="inline-flex cursor-help">
          {badge}
        </TooltipTrigger>
        <TooltipContent className="max-w-sm whitespace-pre-wrap break-words">
          {effectiveError}
        </TooltipContent>
      </Tooltip>
    );
  };

  const testMutation = useMutation({
    mutationFn: (apiId: string) =>
      accountClient.testAggregateApiConnection(apiId),
    onMutate: (apiId) => {
      setTestingApiIds((current) => ({ ...current, [apiId]: true }));
      return { startedAt: Date.now() };
    },
    onSuccess: async (result) => {
      setLatestTestResults((current) => ({
        ...current,
        [result.id]: result,
      }));
      const latencyText = formatLatencyText(result.latencyMs);
      if (result.ok) {
        const modelText = result.model ? `，模型 ${result.model}` : "";
        toast.success(
          latencyText
            ? `真实模型测试成功${modelText}，耗时 ${latencyText}`
            : `真实模型测试成功${modelText}`,
        );
        return;
      }
      const modelText = result.model ? `，模型 ${result.model}` : "";
      toast.error(
        `真实模型测试失败${
          latencyText ? `（耗时 ${latencyText}）` : ""
        }${modelText}: ${
          result.error || result.statusCode || "未返回具体错误信息"
        }`,
      );
    },
    onSettled: async (_result, _error, apiId) => {
      await queryClient.invalidateQueries({ queryKey: ["aggregate-apis"] });
      setTestingApiIds((current) => {
        const next = { ...current };
        delete next[apiId];
        return next;
      });
    },
    onError: (error: unknown, apiId, context) => {
      const message = error instanceof Error ? error.message : String(error);
      setLatestTestResults((current) => ({
        ...current,
        [apiId]: {
          id: apiId,
          ok: false,
          statusCode: null,
          error: message,
          model: null,
          testedAt: Math.floor(Date.now() / 1000),
          latencyMs: Math.max(0, Date.now() - (context?.startedAt ?? Date.now())),
        },
      }));
      toast.error(
        `测试失败: ${message}`,
      );
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (apiId: string) => accountClient.deleteAggregateApi(apiId),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ["aggregate-apis"] });
      await queryClient.invalidateQueries({ queryKey: ["apikeys"] });
      await queryClient.invalidateQueries({ queryKey: ["startup-snapshot"] });
      toast.success("聚合 API 已删除");
    },
    onError: (error: unknown) => {
      toast.error(
        `删除失败: ${error instanceof Error ? error.message : String(error)}`,
      );
    },
  });

  const toggleStatusMutation = useMutation({
    mutationFn: ({ apiId, enabled }: { apiId: string; enabled: boolean }) =>
      enabled
        ? accountClient.enableAggregateApi(apiId)
        : accountClient.disableAggregateApi(apiId),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ["aggregate-apis"] });
      await queryClient.invalidateQueries({ queryKey: ["apikeys"] });
      await queryClient.invalidateQueries({ queryKey: ["startup-snapshot"] });
      toast.success("状态已更新");
    },
    onError: (error: unknown) => {
      toast.error(
        `更新状态失败: ${error instanceof Error ? error.message : String(error)}`,
      );
    },
  });

  const prioritizeMutation = useMutation({
    mutationFn: async (api: AggregateApi) => {
      const currentMinSort = aggregateApis.reduce(
        (min, item) => Math.min(min, Number(item.sort) || 0),
        Number(api.sort) || 0,
      );
      const nextSort =
        (Number(api.sort) || 0) <= currentMinSort
          ? currentMinSort
          : currentMinSort - 5;

      if ((Number(api.sort) || 0) === nextSort) {
        return false;
      }

      await accountClient.updateAggregateApi(api.id, {
        providerType: api.providerType,
        supportedModels: api.supportedModels,
        supplierName: api.supplierName || "",
        sort: nextSort,
        url: api.url,
        key: null,
      });
      return true;
    },
    onSuccess: async (changed) => {
      if (!changed) {
        toast.info("当前聚合 API 已是优先渠道");
        return;
      }
      await queryClient.invalidateQueries({ queryKey: ["aggregate-apis"] });
      toast.success("已设为优先渠道");
    },
    onError: (error: unknown) => {
      toast.error(
        `设置优先失败: ${error instanceof Error ? error.message : String(error)}`,
      );
    },
  });

  /**
   * 函数 `openCreateModal`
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
  const openCreateModal = () => {
    setEditingId(null);
    setModalOpen(true);
  };

  /**
   * 函数 `openEditModal`
   *
   * 作者: gaohongshun
   *
   * 时间: 2026-04-02
   *
   * # 参数
   * - apiId: 参数 apiId
   *
   * # 返回
   * 返回函数执行结果
   */
  const openEditModal = (apiId: string) => {
    setEditingId(apiId);
    setModalOpen(true);
  };

  /**
   * 函数 `ensureSecretLoaded`
   *
   * 作者: gaohongshun
   *
   * 时间: 2026-04-02
   *
   * # 参数
   * - apiId: 参数 apiId
   *
   * # 返回
   * 返回函数执行结果
   */
  const ensureSecretLoaded = async (apiId: string) => {
    if (revealedSecrets[apiId]) {
      return revealedSecrets[apiId];
    }
    setLoadingSecretId(apiId);
    try {
      const secretResult = await accountClient.readAggregateApiSecret(apiId);
      const authType = String(secretResult.authType || "").trim().toLowerCase();
      if (authType === "userpass") {
        if (!secretResult.username || !secretResult.password) {
          throw new Error("后端未返回账号密码明文");
        }
      } else if (!secretResult.key) {
        throw new Error("后端未返回密钥明文");
      }
      setRevealedSecrets((current) => ({ ...current, [apiId]: secretResult }));
      return secretResult;
    } finally {
      setLoadingSecretId(null);
    }
  };

  /**
   * 函数 `toggleSecret`
   *
   * 作者: gaohongshun
   *
   * 时间: 2026-04-02
   *
   * # 参数
   * - apiId: 参数 apiId
   *
   * # 返回
   * 返回函数执行结果
   */
  const toggleSecret = async (apiId: string) => {
    if (revealedSecrets[apiId]) {
      setRevealedSecrets((current) => {
        const next = { ...current };
        delete next[apiId];
        return next;
      });
      return;
    }
    try {
      await ensureSecretLoaded(apiId);
    } catch (error: unknown) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  /**
   * 函数 `copySecret`
   *
   * 作者: gaohongshun
   *
   * 时间: 2026-04-02
   *
   * # 参数
   * - apiId: 参数 apiId
   *
   * # 返回
   * 返回函数执行结果
   */
  const copySecret = async (
    apiId: string,
    target: "key" | "username" | "password",
  ) => {
    try {
      const secret = await ensureSecretLoaded(apiId);
      const authType = String(secret.authType || "").trim().toLowerCase();
      const value =
        target === "username"
          ? secret.username
          : target === "password"
            ? secret.password
            : secret.key;
      if (authType === "userpass") {
        if (!value) {
          throw new Error("账号密码字段为空");
        }
      } else if (!value) {
        throw new Error("密钥为空");
      }
      await copyTextToClipboard(value);
      toast.success("已复制到剪贴板");
    } catch (error: unknown) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  const secretPreview = (secret: AggregateApiSecretResult) => {
    const authType = String(secret.authType || "").trim().toLowerCase();
    if (authType === "userpass") {
      return `${secret.username || ""}:${secret.password || ""}`;
    }
    const keys = String(secret.key || "")
      .split("\n")
      .map((value) => value.trim())
      .filter(Boolean);
    if (keys.length > 1) {
      return `[${keys.length} 个] ${keys.join(" · ")}`;
    }
    return secret.key || "";
  };

  return (
    <div className="space-y-6 animate-in fade-in duration-500">
      {!isServiceReady ? (
        <Card className="glass-card border-none shadow-sm">
          <CardContent className="pt-6 text-sm text-muted-foreground">
            服务未连接，聚合 API 暂不可用；连接恢复后会自动继续加载。
          </CardContent>
        </Card>
      ) : null}

      <div>
        <div>
          <p className="mt-1 text-sm text-muted-foreground">
            管理上游聚合地址与密钥，并测试连通性
          </p>
        </div>
      </div>

      <Tabs
        value={activeTab}
        onValueChange={(value) => {
          if (value === "apis" || value === "sub2api") {
            setActiveTab(value);
          }
        }}
        className="w-full"
      >
        <TabsList className="glass-card flex h-11 w-full justify-start overflow-x-auto rounded-xl border-none p-1 no-scrollbar lg:w-fit">
          <TabsTrigger value="apis" className="gap-2 px-5 shrink-0">
            <Database className="h-4 w-4" /> 聚合 API 列表
          </TabsTrigger>
          <TabsTrigger value="sub2api" className="gap-2 px-5 shrink-0">
            <Link2 className="h-4 w-4" /> Sub2API 账户
          </TabsTrigger>
        </TabsList>

        <TabsContent value="apis" className="space-y-4">
          <Card className="glass-card border-none shadow-xl backdrop-blur-md">
            <CardContent className="px-4 ">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-center gap-2">
                  <span className="text-sm text-muted-foreground">查询</span>
                  <Select
                    value={providerFilter}
                    onValueChange={(value) => setProviderFilter(value || "all")}
                  >
                    <SelectTrigger className="w-[160px]">
                      <SelectValue>
                        {(value) =>
                          AGGREGATE_API_PROVIDER_FILTER_LABELS[
                            String(value || "")
                          ] || "全部类型"
                        }
                      </SelectValue>
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="all">全部类型</SelectItem>
                      <SelectItem value="codex">Codex</SelectItem>
                      <SelectItem value="claude">Claude</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div className="flex items-center gap-3">
                  <div className="text-xs text-muted-foreground">
                    共 {filteredAggregateApis.length} 条
                  </div>
                  <Button
                    className="h-10 gap-2 shadow-lg shadow-primary/20"
                    onClick={openCreateModal}
                    disabled={!isServiceReady}
                  >
                    <Plus className="h-4 w-4" /> 新建聚合 API
                  </Button>
                </div>
              </div>
            </CardContent>
          </Card>

          <Card className="glass-card overflow-hidden border-none py-0 shadow-xl backdrop-blur-md">
            <CardContent className="p-0">
              <Table className="w-full table-fixed">
                <TableHeader>
                  <TableRow>
                    <TableHead className="w-[180px]">供应商 / URL</TableHead>
                    <TableHead>支持模型</TableHead>
                    <TableHead className="w-[148px]">密钥</TableHead>
                    <TableHead className="w-[64px] text-center">排序</TableHead>
                    <TableHead
                      className="w-[104px] text-center"
                      title="当日缓存命中率 = 缓存读取词元 / 输入词元（Token 加权）"
                    >
                      缓存命中率
                    </TableHead>
                    <TableHead className="w-[112px]">状态</TableHead>
                    <TableHead className="w-[130px]">测试连通性</TableHead>
                    <TableHead className="w-[96px] text-center">操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {isLoading ? (
                    Array.from({ length: 3 }).map((_, index) => (
                      <TableRow key={index}>
                        <TableCell>
                          <Skeleton className="h-4 w-24" />
                        </TableCell>
                        <TableCell>
                          <Skeleton className="h-6 w-12 rounded-full" />
                        </TableCell>
                        <TableCell>
                          <Skeleton className="h-4 w-28" />
                        </TableCell>
                        <TableCell>
                          <Skeleton className="mx-auto h-4 w-12" />
                        </TableCell>
                        <TableCell>
                          <Skeleton className="mx-auto h-4 w-12" />
                        </TableCell>
                        <TableCell>
                          <Skeleton className="h-6 w-20 rounded-full" />
                        </TableCell>
                        <TableCell>
                          <Skeleton className="h-6 w-20 rounded-full" />
                        </TableCell>
                        <TableCell className="text-center">
                          <Skeleton className="mx-auto h-8 w-8" />
                        </TableCell>
                      </TableRow>
                    ))
                  ) : filteredAggregateApis.length === 0 ? (
                    <TableRow>
                      <TableCell colSpan={8} className="h-48 text-center">
                        <div className="flex flex-col items-center justify-center gap-2 text-muted-foreground">
                          <ShieldCheck className="h-8 w-8 opacity-20" />
                          <p>
                            {providerFilter === "all"
                              ? "暂无聚合 API，点击右上角新建"
                              : `暂无 ${AGGREGATE_API_PROVIDER_LABELS[providerFilter] || providerFilter} 聚合 API`}
                          </p>
                        </div>
                      </TableCell>
                    </TableRow>
                  ) : (
                    filteredAggregateApis.map((api) => {
                      const revealed = revealedSecrets[api.id];
                      const latestResult = latestTestResults[api.id];
                      const isEnabled =
                        String(api.status || "").trim().toLowerCase() !== "disabled";
                      const createdTimeText = formatTsFromSeconds(
                        api.createdAt,
                        "未知时间",
                      );
                      const testedAtText = latestResult?.testedAt
                        ? formatTsFromSeconds(latestResult.testedAt, "未知时间")
                        : api.lastTestAt
                          ? formatTsFromSeconds(api.lastTestAt, "未知时间")
                          : null;
                      const latencyText = formatLatencyText(latestResult?.latencyMs);
                      const effectiveStatus =
                        latestResult?.ok === true
                          ? "success"
                          : latestResult?.ok === false
                            ? "failed"
                            : api.lastTestStatus;
                      const effectiveError =
                        latestResult?.ok === false
                          ? latestResult.error || api.lastTestError
                          : api.lastTestError;
                      const isTesting = Boolean(testingApiIds[api.id]);
                      const activeWindowState = isNowWithinActiveTimeWindow(
                        api.activeTimeStart,
                        api.activeTimeEnd,
                      );
                      const displayedModels = getDisplayedModels(api);

                      return (
                        <TableRow key={api.id} className="group">
                          <TableCell className="overflow-hidden">
                            <Tooltip>
                              <TooltipTrigger
                                render={<div />}
                                className="block cursor-help text-left"
                              >
                                <div className="grid gap-0.5 overflow-hidden">
                                  <span className="block truncate text-xs font-medium text-foreground">
                                    {api.supplierName || "-"}
                                  </span>
                                  <span className="block truncate font-mono text-[11px] text-muted-foreground">
                                    {api.url}
                                  </span>
                                </div>
                              </TooltipTrigger>
                              <TooltipContent className="max-w-sm whitespace-pre-wrap break-words">
                                <div className="grid gap-1">
                                  <div className="text-[11px] font-medium">
                                    {api.supplierName || "-"}
                                  </div>
                                  <div className="break-all text-xs">
                                    {api.url}
                                  </div>
                                  <div className="text-[11px] opacity-80">
                                    创建时间: {createdTimeText}
                                  </div>
                                </div>
                              </TooltipContent>
                            </Tooltip>
                          </TableCell>
                          <TableCell className="overflow-hidden">
                            <div className="flex flex-wrap gap-1">
                              <Badge
                                variant="secondary"
                                className="w-fit text-[10px] font-normal"
                              >
                                {AGGREGATE_API_PROVIDER_LABELS[
                                  api.providerType
                                ] || api.providerType}
                              </Badge>
                              {api.activeTimeStart && api.activeTimeEnd ? (
                                <Badge
                                  variant="outline"
                                  className={`w-fit gap-1 font-mono text-[10px] font-normal ${
                                    activeWindowState === false
                                      ? "text-muted-foreground opacity-70"
                                      : "border-primary/30 text-primary"
                                  }`}
                                  title={`可用时间段 ${api.activeTimeStart} ~ ${api.activeTimeEnd}${
                                    activeWindowState === false
                                      ? "（当前不可用）"
                                      : "（当前可用）"
                                  }`}
                                >
                                  <Clock className="h-3 w-3" />
                                  {`${api.activeTimeStart}~${api.activeTimeEnd}`}
                                </Badge>
                              ) : null}
                              {api.allowedApiKeyIds.length > 0 ? (
                                <Badge
                                  variant="outline"
                                  className="w-fit gap-1 border-amber-500/30 text-[10px] font-normal text-amber-600 dark:text-amber-400"
                                  title={`仅对指定平台密钥开放：\n${api.allowedApiKeyIds.join("\n")}`}
                                >
                                  <ShieldCheck className="h-3 w-3" />
                                  {`限定 ${api.allowedApiKeyIds.length} 个平台密钥`}
                                </Badge>
                              ) : null}
                              {displayedModels.length > 0 ? (
                                displayedModels.map((model) => (
                                  <Badge
                                    key={model}
                                    variant="outline"
                                    className="max-w-full truncate font-mono text-[10px] font-normal"
                                    title={model}
                                  >
                                    {model}
                                  </Badge>
                                ))
                              ) : (
                                <span className="text-xs text-muted-foreground">-</span>
                              )}
                            </div>
                          </TableCell>
                          <TableCell className="overflow-hidden">
                            <div className="flex min-w-0 items-center gap-1.5 overflow-hidden">
                              <Tooltip>
                                <TooltipTrigger
                                  render={<div />}
                                  className="block min-w-0 cursor-help"
                                >
                                  <code className="block min-w-0 flex-1 truncate rounded border border-primary/5 bg-muted/50 px-2 py-1 font-mono text-[10px] leading-4 text-primary">
                                    {revealed
                                      ? secretPreview(revealed)
                                      : loadingSecretId === api.id
                                        ? "读取中..."
                                        : api.id}
                                  </code>
                                </TooltipTrigger>
                                <TooltipContent className="max-w-sm whitespace-pre-wrap break-words">
                                  {revealed ? secretPreview(revealed) : api.id}
                                </TooltipContent>
                              </Tooltip>
                              <Button
                                variant="ghost"
                                size="icon"
                                className="h-7 w-7 text-muted-foreground hover:text-primary"
                                disabled={!isServiceReady}
                                onClick={() => void toggleSecret(api.id)}
                              >
                                {revealed ? (
                                  <EyeOff className="h-3.5 w-3.5" />
                                ) : (
                                  <Eye className="h-3.5 w-3.5" />
                                )}
                              </Button>
                              {String(api.authType || "")
                                .trim()
                                .toLowerCase() === "userpass" ? (
                                <DropdownMenu>
                                  <DropdownMenuTrigger>
                                    <Button
                                      variant="ghost"
                                      size="icon"
                                      className="h-7 w-7 text-muted-foreground hover:text-primary"
                                      render={<span />}
                                      nativeButton={false}
                                      disabled={!isServiceReady}
                                    >
                                      <Copy className="h-3.5 w-3.5" />
                                    </Button>
                                  </DropdownMenuTrigger>
                                  <DropdownMenuContent align="end">
                                    <DropdownMenuItem
                                      onClick={() =>
                                        void copySecret(api.id, "username")
                                      }
                                    >
                                      复制用户名
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                      onClick={() =>
                                        void copySecret(api.id, "password")
                                      }
                                    >
                                      复制密码
                                    </DropdownMenuItem>
                                  </DropdownMenuContent>
                                </DropdownMenu>
                              ) : (
                                <Button
                                  variant="ghost"
                                  size="icon"
                                  className="h-7 w-7 text-muted-foreground hover:text-primary"
                                  disabled={!isServiceReady}
                                  onClick={() => void copySecret(api.id, "key")}
                                >
                                  <Copy className="h-3.5 w-3.5" />
                                </Button>
                              )}
                            </div>
                          </TableCell>
                          <TableCell className="text-center font-mono text-xs text-muted-foreground">
                            {api.sort}
                          </TableCell>
                          <TableCell className="text-center font-mono text-xs">
                            {api.todayCacheHitRate == null ? (
                              <span className="text-muted-foreground">-</span>
                            ) : (
                              <Tooltip>
                                <TooltipTrigger
                                  render={<span />}
                                  className="cursor-help"
                                >
                                  {formatCacheHitRateLabel(api.todayCacheHitRate)}
                                </TooltipTrigger>
                                <TooltipContent className="whitespace-pre-wrap break-words">
                                  {`当日缓存词元 ${formatCompactTokenAmount(api.todayCachedInputTokens)} / 输入词元 ${formatCompactTokenAmount(api.todayInputTokens)}`}
                                </TooltipContent>
                              </Tooltip>
                            )}
                          </TableCell>
                          <TableCell>
                            <div className="flex items-center gap-2">
                              <Switch
                                className="scale-75"
                                checked={isEnabled}
                                disabled={
                                  !isServiceReady || toggleStatusMutation.isPending
                                }
                                onCheckedChange={(enabled) =>
                                  toggleStatusMutation.mutate({
                                    apiId: api.id,
                                    enabled,
                                  })
                                }
                              />
                              <span className="text-[10px] font-medium text-muted-foreground">
                                {isEnabled ? "启用" : "禁用"}
                              </span>
                            </div>
                          </TableCell>
                          <TableCell className="whitespace-nowrap align-middle">
                            <div className="flex flex-col items-start gap-1">
                              <div className="flex items-center gap-2">
                                {renderTestStatus(api)}
                                <Button
                                  variant="outline"
                                  size="sm"
                                  className="h-7 gap-1.5 px-2 text-xs"
                                  disabled={
                                    !isServiceReady || isTesting
                                  }
                                  onClick={() => testMutation.mutate(api.id)}
                                >
                                  <RefreshCw
                                    className={
                                      isTesting
                                        ? "h-3.5 w-3.5 animate-spin"
                                        : "h-3.5 w-3.5"
                                    }
                                  />
                                  测试
                                </Button>
                              </div>
                            </div>
                            {testedAtText ? (
                              <p className="mt-1 text-[10px] text-muted-foreground">
                                {testedAtText}
                              </p>
                            ) : null}
                            {latestResult?.model ? (
                              <p className="text-[10px] text-muted-foreground">
                                模型 {latestResult.model}
                              </p>
                            ) : null}
                            {latencyText ? (
                              <p className="text-[10px] text-muted-foreground">
                                耗时 {latencyText}
                              </p>
                            ) : null}
                            {effectiveStatus === "failed" && effectiveError ? (
                              <Tooltip>
                                <TooltipTrigger
                                  render={<div />}
                                  className="mt-1 block max-w-full cursor-help text-left"
                                >
                                  <p className="max-w-[220px] truncate text-[10px] text-red-500/90">
                                    {effectiveError}
                                  </p>
                                </TooltipTrigger>
                                <TooltipContent className="max-w-sm whitespace-pre-wrap break-words">
                                  {effectiveError}
                                </TooltipContent>
                              </Tooltip>
                            ) : null}
                          </TableCell>
                          <TableCell>
                            <div className="table-action-cell gap-1">
                              <Button
                                variant="ghost"
                                size="icon"
                                className="h-8 w-8 text-muted-foreground transition-colors hover:text-primary"
                                disabled={!isServiceReady}
                                onClick={() => openEditModal(api.id)}
                                title="编辑配置"
                              >
                                <Settings2 className="h-4 w-4" />
                              </Button>
                              <DropdownMenu>
                                <DropdownMenuTrigger>
                                  <Button
                                    variant="ghost"
                                    size="icon"
                                    className="h-8 w-8"
                                    render={<span />}
                                    nativeButton={false}
                                    disabled={!isServiceReady}
                                  >
                                    <MoreVertical className="h-4 w-4" />
                                  </Button>
                                </DropdownMenuTrigger>
                                <DropdownMenuContent align="end">
                                  <DropdownMenuItem
                                    className="gap-2"
                                    disabled={!isServiceReady}
                                    onClick={() => openEditModal(api.id)}
                                  >
                                    编辑聚合 API
                                  </DropdownMenuItem>
                                  <DropdownMenuItem
                                    className="gap-2"
                                    disabled={
                                      !isServiceReady || prioritizeMutation.isPending
                                    }
                                    onClick={() => prioritizeMutation.mutate(api)}
                                  >
                                    <ArrowUp className="h-4 w-4" /> 设为优先
                                  </DropdownMenuItem>
                                  <DropdownMenuItem
                                    className="gap-2 text-red-500"
                                    disabled={!isServiceReady}
                                    onClick={() => setDeleteId(api.id)}
                                  >
                                    <Trash2 className="h-4 w-4" /> 删除聚合 API
                                  </DropdownMenuItem>
                                </DropdownMenuContent>
                              </DropdownMenu>
                            </div>
                          </TableCell>
                        </TableRow>
                      );
                    })
                  )}
                </TableBody>
              </Table>
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="sub2api">
          <Sub2ApiAccountsPanel enabled={isServiceReady} />
        </TabsContent>
      </Tabs>

      <AggregateApiModal
        open={modalOpen}
        onOpenChange={setModalOpen}
        aggregateApi={editingApi}
        defaultSort={defaultCreateSort}
      />

      <ConfirmDialog
        open={Boolean(deleteId)}
        onOpenChange={(open) => !open && setDeleteId(null)}
        title="删除聚合 API"
        description="删除后将无法继续用于平台密钥轮转，是否确认删除？"
        confirmText="删除"
        cancelText="取消"
        onConfirm={() => {
          if (!deleteId) return;
          deleteMutation.mutate(deleteId);
          setDeleteId(null);
        }}
      />
    </div>
  );
}
