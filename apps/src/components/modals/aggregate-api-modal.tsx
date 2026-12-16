"use client";

import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Clipboard, Database, Plus, RefreshCw, ShieldCheck, X } from "lucide-react";
import { toast } from "sonner";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Button, buttonVariants } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { accountClient } from "@/lib/api/account-client";
import { copyTextToClipboard } from "@/lib/utils/clipboard";
import { useAppStore } from "@/lib/store/useAppStore";
import { useRuntimeCapabilities } from "@/hooks/useRuntimeCapabilities";
import { AggregateApi, AggregateModelMapping, ApiKey, Sub2ApiAccount } from "@/types";

const AGGREGATE_API_PROVIDER_LABELS: Record<string, string> = {
  codex: "Codex",
  claude: "Claude",
};

const AGGREGATE_API_URL_PLACEHOLDERS: Record<string, string> = {
  codex: "例如：https://api.openai.com/v1",
  claude: "例如：https://api.anthropic.com/v1",
};

const formatSub2apiAccountLabel = (account: Sub2ApiAccount) =>
  `${account.accountName || account.accountEmail || "未命名账户"} · ${account.baseUrl}`;

const createApiKeyRow = () => ({
  id: `key-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
  value: "",
});

interface AggregateApiModalProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  aggregateApi?: AggregateApi | null;
  defaultSort?: number;
}

/**
 * 函数 `AggregateApiModal`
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
export function AggregateApiModal({
  open,
  onOpenChange,
  aggregateApi,
  defaultSort = 0,
}: AggregateApiModalProps) {
  const serviceStatus = useAppStore((state) => state.serviceStatus);
  const { canAccessManagementRpc } = useRuntimeCapabilities();
  const [providerType, setProviderType] = useState("codex");
  const [supportedModels, setSupportedModels] = useState<string[]>([]);
  const [catalogModels, setCatalogModels] = useState<string[]>([]);
  const [modelMappingRows, setModelMappingRows] = useState<
    { key: string; upstream: string; exposed: string; showOriginal: boolean }[]
  >([]);
  const [supplierName, setSupplierName] = useState("");
  const [sortDraft, setSortDraft] = useState("0");
  const [url, setUrl] = useState("");
  const [authType, setAuthType] = useState<"apikey" | "userpass">("apikey");
  const [authCustomEnabled, setAuthCustomEnabled] = useState(false);
  const [apiKeyLocation, setApiKeyLocation] = useState<"header" | "query">(
    "header"
  );
  const [apiKeyName, setApiKeyName] = useState("authorization");
  const [apiKeyHeaderValueFormat, setApiKeyHeaderValueFormat] = useState<
    "bearer" | "raw"
  >("bearer");
  const [userpassMode, setUserpassMode] = useState<
    "basic" | "headerPair" | "queryPair"
  >("basic");
  const [userpassUsernameName, setUserpassUsernameName] = useState("username");
  const [userpassPasswordName, setUserpassPasswordName] = useState("password");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [actionCustomEnabled, setActionCustomEnabled] = useState(false);
  const [action, setAction] = useState("");
  const [activeTimeEnabled, setActiveTimeEnabled] = useState(false);
  const [activeTimeStart, setActiveTimeStart] = useState("23:00");
  const [activeTimeEnd, setActiveTimeEnd] = useState("07:30");
  const [allowedApiKeyIds, setAllowedApiKeyIds] = useState<string[]>([]);
  const [apiKeys, setApiKeys] = useState<ApiKey[]>([]);
  const [requestCompression, setRequestCompression] = useState<
    "off" | "gzip" | "zstd"
  >("off");
  const [apiKeyRows, setApiKeyRows] = useState<{ id: string; value: string }[]>(
    []
  );
  const [sub2apiAccounts, setSub2apiAccounts] = useState<Sub2ApiAccount[]>([]);
  const [sub2apiAccountId, setSub2apiAccountId] = useState("");
  const [generatedKey, setGeneratedKey] = useState("");
  const [isLoading, setIsLoading] = useState(false);
  const [isRefreshingModels, setIsRefreshingModels] = useState(false);
  const queryClient = useQueryClient();
  const isServiceReady = canAccessManagementRpc && serviceStatus.connected;
  const unavailableMessage = canAccessManagementRpc
    ? "服务未连接，聚合 API 暂不可编辑；连接恢复后可继续操作。"
    : "当前运行环境暂不支持聚合 API 管理。";

  const resolveSub2apiAccountLabel = (value: unknown) => {
    const id = String(value || "");
    if (!id || id === "none") return "未绑定";
    const account = sub2apiAccounts.find((item) => item.id === id);
    return account ? formatSub2apiAccountLabel(account) : "未命名账户";
  };

  useEffect(() => {
    if (!open) return;
    const nextProviderType = aggregateApi?.providerType || "codex";
    setProviderType(nextProviderType);
    const nextSupportedModels = aggregateApi?.supportedModels || [];
    setSupportedModels(nextSupportedModels);
    setCatalogModels(nextSupportedModels);
    setModelMappingRows(
      (aggregateApi?.modelMapping || []).map((entry, index) => ({
        key: `mapping-${index}-${entry.upstream}`,
        upstream: entry.upstream,
        exposed: entry.exposed,
        showOriginal: Boolean(entry.showOriginal),
      }))
    );
    setSupplierName(aggregateApi?.supplierName || "");
    setSortDraft(String(aggregateApi?.sort ?? defaultSort));
    setUrl(aggregateApi?.url || "");
    const nextAuthType =
      aggregateApi?.authType === "userpass" ? "userpass" : "apikey";
    setAuthType(nextAuthType);
    const authParams =
      aggregateApi?.authParams && typeof aggregateApi.authParams === "object"
        ? aggregateApi.authParams
        : null;
    setAuthCustomEnabled(Boolean(authParams));
    if (nextAuthType === "apikey") {
      const location =
        authParams && authParams["location"] === "query" ? "query" : "header";
      setApiKeyLocation(location);
      const name =
        authParams && typeof authParams["name"] === "string"
          ? String(authParams["name"])
          : location === "query"
            ? "api_key"
            : "authorization";
      setApiKeyName(name);
      const format =
        authParams && typeof authParams["headerValueFormat"] === "string"
          ? String(authParams["headerValueFormat"]).toLowerCase()
          : "bearer";
      setApiKeyHeaderValueFormat(format === "raw" ? "raw" : "bearer");
    } else {
      const mode =
        authParams && typeof authParams["mode"] === "string"
          ? String(authParams["mode"])
          : "basic";
      setUserpassMode(
        mode === "headerPair" || mode === "queryPair" ? mode : "basic"
      );
      setUserpassUsernameName(
        authParams && typeof authParams["usernameName"] === "string"
          ? String(authParams["usernameName"])
          : "username"
      );
      setUserpassPasswordName(
        authParams && typeof authParams["passwordName"] === "string"
          ? String(authParams["passwordName"])
          : "password"
      );
    }
    const nextAction = aggregateApi?.action ?? "";
    setAction(nextAction);
    setActionCustomEnabled(aggregateApi?.action !== null && aggregateApi?.action !== undefined);
    const nextActiveTimeStart = aggregateApi?.activeTimeStart || "";
    const nextActiveTimeEnd = aggregateApi?.activeTimeEnd || "";
    setActiveTimeEnabled(Boolean(nextActiveTimeStart && nextActiveTimeEnd));
    setActiveTimeStart(nextActiveTimeStart || "23:00");
    setActiveTimeEnd(nextActiveTimeEnd || "07:30");
    setAllowedApiKeyIds(aggregateApi?.allowedApiKeyIds || []);
    setRequestCompression(
      aggregateApi?.requestCompression === "gzip" ||
        aggregateApi?.requestCompression === "zstd"
        ? aggregateApi.requestCompression
        : "off"
    );
    setUsername("");
    setPassword("");
    setSub2apiAccountId(aggregateApi?.sub2apiAccountId || "");
    setGeneratedKey("");
    setApiKeyRows([createApiKeyRow()]);
    if (open && isServiceReady) {
      void accountClient.listSub2Api().then(setSub2apiAccounts).catch(() => setSub2apiAccounts([]));
      void accountClient.listApiKeys().then(setApiKeys).catch(() => setApiKeys([]));
      if (aggregateApi?.id && nextAuthType === "apikey") {
        // 回填已保存的多个密钥，便于增删改；读取失败时保持空白行。
        void accountClient
          .readAggregateApiSecret(aggregateApi.id)
          .then((secret) => {
            const keys = String(secret.key || "")
              .split("\n")
              .map((value) => value.trim())
              .filter(Boolean);
            if (keys.length === 0) return;
            setApiKeyRows(
              keys.map((value, index) => ({ id: `loaded-key-${index}`, value }))
            );
          })
          .catch(() => undefined);
      }
    }
  }, [aggregateApi, defaultSort, open, isServiceReady]);

  const mergeModels = (models: string[]) => {
    const next: string[] = [];
    for (const model of models) {
      const normalized = model.trim();
      if (normalized && !next.includes(normalized)) {
        next.push(normalized);
      }
    }
    return next;
  };

  const toggleSupportedModel = (model: string, checked: boolean) => {
    setSupportedModels((current) =>
      checked
        ? mergeModels([...current, model])
        : current.filter((item) => item !== model)
    );
  };

  const addModelMappingRow = () => {
    setModelMappingRows((current) => [
      ...current,
      {
        key: `mapping-${Date.now()}-${current.length}`,
        upstream: "",
        exposed: "",
        showOriginal: false,
      },
    ]);
  };

  const updateModelMappingRow = (
    key: string,
    field: "upstream" | "exposed",
    value: string
  ) => {
    setModelMappingRows((current) =>
      current.map((row) => (row.key === key ? { ...row, [field]: value } : row))
    );
  };

  const toggleModelMappingShowOriginal = (key: string, checked: boolean) => {
    setModelMappingRows((current) =>
      current.map((row) =>
        row.key === key ? { ...row, showOriginal: checked } : row
      )
    );
  };

  const removeModelMappingRow = (key: string) => {
    setModelMappingRows((current) => current.filter((row) => row.key !== key));
  };

  const validateModelMapping = (): string | null => {
    const exposeds = new Set<string>();
    for (const row of modelMappingRows) {
      const upstream = row.upstream.trim();
      const exposed = row.exposed.trim();
      if (!upstream && !exposed) continue;
      if (!upstream || !exposed) {
        return "模型映射需要同时填写上游模型 ID 与对外模型名";
      }
      // 映射匹配严格区分大小写，仅完全相同的映射视为无效
      if (upstream === exposed) {
        return `模型映射 ${upstream} 的上游 ID 与对外名相同，无需映射`;
      }
      // 同一上游模型可映射多个对外名，但对外名不能重复
      if (exposeds.has(exposed)) {
        return `对外模型名 ${exposed} 被重复使用`;
      }
      exposeds.add(exposed);
    }
    return null;
  };

  const buildModelMapping = (): AggregateModelMapping[] => {
    const mapping: AggregateModelMapping[] = [];
    for (const row of modelMappingRows) {
      const upstream = row.upstream.trim();
      const exposed = row.exposed.trim();
      if (!upstream || !exposed) continue;
      mapping.push({
        upstream,
        exposed,
        showOriginal: row.showOriginal,
      });
    }
    return mapping;
  };

  const addApiKeyRow = () => {
    setApiKeyRows((current) => [...current, createApiKeyRow()]);
  };

  const updateApiKeyRow = (id: string, value: string) => {
    setApiKeyRows((current) =>
      current.map((row) => (row.id === id ? { ...row, value } : row))
    );
  };

  const removeApiKeyRow = (id: string) => {
    setApiKeyRows((current) =>
      current.length <= 1 ? current : current.filter((row) => row.id !== id)
    );
  };

  const collectApiKeys = (): string[] => {
    const seen = new Set<string>();
    const keys: string[] = [];
    for (const row of apiKeyRows) {
      const value = row.value.trim();
      if (!value || seen.has(value)) continue;
      seen.add(value);
      keys.push(value);
    }
    return keys;
  };

  const toggleAllowedApiKey = (keyId: string, checked: boolean) => {
    setAllowedApiKeyIds((current) =>
      checked
        ? current.includes(keyId)
          ? current
          : [...current, keyId]
        : current.filter((id) => id !== keyId)
    );
  };

  const refreshModelCatalog = async () => {
    if (!aggregateApi?.id || !isServiceReady) return;
    setIsRefreshingModels(true);
    try {
      const result = await accountClient.refreshAggregateApiModels(aggregateApi.id);
      setCatalogModels((current) =>
        mergeModels([...result.models, ...current, ...supportedModels])
      );
      toast.success(`已读取 ${result.models.length} 个模型`);
    } catch (error: unknown) {
      toast.error(
        `更新模型列表失败: ${error instanceof Error ? error.message : String(error)}`
      );
    } finally {
      setIsRefreshingModels(false);
    }
  };

  /**
   * 函数 `handleSave`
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
  const handleSave = async () => {
    if (!isServiceReady) {
      toast.info(
        canAccessManagementRpc
          ? "服务未连接，暂时无法保存聚合 API"
          : "当前运行环境暂不支持聚合 API 管理"
      );
      return;
    }
    if (!url.trim()) {
      toast.error("请输入聚合 API URL");
      return;
    }
    if (!supplierName.trim()) {
      toast.error("请输入供应商名称");
      return;
    }
    const rawSort = sortDraft.trim();
    if (!rawSort) {
      toast.error("请输入顺序值");
      return;
    }
    const parsedSort = Number(rawSort);
    if (!Number.isFinite(parsedSort)) {
      toast.error("顺序必须是数字");
      return;
    }
    const apiKeys = collectApiKeys();
    if (authType === "apikey") {
      if (!aggregateApi?.id && apiKeys.length === 0) {
        toast.error("请输入聚合 API 密钥");
        return;
      }
      if (aggregateApi?.id && apiKeys.length === 0) {
        toast.error("请至少保留一个密钥");
        return;
      }
    }
    if (!aggregateApi?.id && authType === "userpass") {
      if (!username.trim() || !password.trim()) {
        toast.error("请输入账号密码");
        return;
      }
    }
    if (authType === "userpass" && (username.trim() || password.trim())) {
      if (!username.trim() || !password.trim()) {
        toast.error("账号和密码必须同时填写");
        return;
      }
    }
    if (aggregateApi?.id && aggregateApi.authType !== authType) {
      if (authType === "apikey" && apiKeys.length === 0) {
        toast.error("切换为 APIKey 认证时必须填写密钥");
        return;
      }
      if (authType === "userpass" && (!username.trim() || !password.trim())) {
        toast.error("切换为账号密码认证时必须填写账号密码");
        return;
      }
    }
    if (activeTimeEnabled) {
      if (!activeTimeStart || !activeTimeEnd) {
        toast.error("请选择完整的时间段");
        return;
      }
      if (activeTimeStart === activeTimeEnd) {
        toast.error("开始时间与结束时间不能相同");
        return;
      }
    }
    const modelMappingError = validateModelMapping();
    if (modelMappingError) {
      toast.error(modelMappingError);
      return;
    }

    const authParams =
      authCustomEnabled && authType === "apikey"
        ? {
            location: apiKeyLocation,
            name: apiKeyName.trim(),
            headerValueFormat:
              apiKeyLocation === "header" ? apiKeyHeaderValueFormat : undefined,
          }
        : authCustomEnabled && authType === "userpass"
          ? {
              mode: userpassMode,
              usernameName:
                userpassMode === "headerPair" || userpassMode === "queryPair"
                  ? userpassUsernameName.trim()
                  : undefined,
              passwordName:
                userpassMode === "headerPair" || userpassMode === "queryPair"
                  ? userpassPasswordName.trim()
                  : undefined,
            }
          : null;
    if (authCustomEnabled) {
      if (authType === "apikey") {
        if (!apiKeyName.trim()) {
          toast.error("请输入认证参数名称");
          return;
        }
      } else if (userpassMode !== "basic") {
        if (!userpassUsernameName.trim() || !userpassPasswordName.trim()) {
          toast.error("请输入账号密码参数名称");
          return;
        }
      }
    }
    setIsLoading(true);
    try {
      if (aggregateApi?.id) {
        await accountClient.updateAggregateApi(aggregateApi.id, {
          providerType,
          supportedModels,
          modelMapping: buildModelMapping(),
          supplierName,
          sort: parsedSort,
          url,
          key: null,
          keys: authType === "apikey" ? apiKeys : null,
          authType,
          authCustomEnabled,
          authParams,
          actionCustomEnabled,
          action: actionCustomEnabled ? action.trim() : null,
          username: authType === "userpass" ? username.trim() || null : null,
          password: authType === "userpass" ? password.trim() || null : null,
          sub2apiAccountId: sub2apiAccountId || null,
          activeTimeStart: activeTimeEnabled ? activeTimeStart : "",
          activeTimeEnd: activeTimeEnabled ? activeTimeEnd : "",
          requestCompression,
          allowedApiKeyIds,
        });
        toast.success("聚合 API 已更新");
        await Promise.all([
          queryClient.invalidateQueries({ queryKey: ["aggregate-apis"] }),
          queryClient.invalidateQueries({ queryKey: ["apikeys"] }),
          queryClient.invalidateQueries({ queryKey: ["startup-snapshot"] }),
        ]);
        onOpenChange(false);
        return;
      }

      const result = await accountClient.createAggregateApi({
        providerType,
        supportedModels,
        modelMapping: buildModelMapping(),
        supplierName,
        sort: parsedSort,
        url,
        key: null,
        keys: authType === "apikey" ? apiKeys : null,
        authType,
        authCustomEnabled,
        authParams,
        actionCustomEnabled,
        action: actionCustomEnabled ? action.trim() : null,
        username: authType === "userpass" ? username.trim() : null,
        password: authType === "userpass" ? password.trim() : null,
        sub2apiAccountId: sub2apiAccountId || null,
        activeTimeStart: activeTimeEnabled ? activeTimeStart : "",
        activeTimeEnd: activeTimeEnabled ? activeTimeEnd : "",
        requestCompression,
        allowedApiKeyIds,
      });
      setGeneratedKey(result.key);
      toast.success("聚合 API 已创建");
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["aggregate-apis"] }),
        queryClient.invalidateQueries({ queryKey: ["apikeys"] }),
        queryClient.invalidateQueries({ queryKey: ["startup-snapshot"] }),
      ]);
      onOpenChange(false);
    } catch (error: unknown) {
      toast.error(
        `操作失败: ${error instanceof Error ? error.message : String(error)}`
      );
    } finally {
      setIsLoading(false);
    }
  };

  /**
   * 函数 `copyKey`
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
  const copyKey = async () => {
    try {
      await copyTextToClipboard(generatedKey);
      toast.success("密钥已复制");
    } catch (error: unknown) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="glass-card w-[calc(100%-2rem)] max-w-[calc(100%-2rem)] overflow-hidden border-none p-0 sm:max-w-[92vw] md:max-w-[640px] lg:max-w-[720px] xl:max-w-[760px]">
        <div className="flex max-h-[92vh] flex-col">
          <div className="border-b border-border/50 px-5 pt-5 pb-3">
            <DialogHeader>
              <div className="mb-2 flex items-center gap-3">
                <div className="rounded-full bg-primary/10 p-2">
                  <Database className="h-5 w-5 text-primary" />
                </div>
                <DialogTitle>
                  {aggregateApi?.id ? "编辑聚合 API" : "创建聚合 API"}
                </DialogTitle>
              </div>
              <DialogDescription>
                配置一个最小转发上游，保存 URL 和密钥后即可用于平台密钥轮转。
              </DialogDescription>
            </DialogHeader>
          </div>

          <div className="overflow-y-auto px-5 py-3">
            <div className="grid gap-4">
              {!isServiceReady ? (
                <div className="rounded-lg border border-border/60 bg-muted/30 p-3 text-sm text-muted-foreground">
                  {unavailableMessage}
                </div>
              ) : null}

              <div className="grid gap-4 md:grid-cols-2">
                <div className="grid gap-2">
                  <Label htmlFor="aggregate-api-supplier-name">供应商名称 *</Label>
                  <Input
                    id="aggregate-api-supplier-name"
                    placeholder="例如：官方中转、XX 供应商"
                    value={supplierName}
                    disabled={!isServiceReady}
                    onChange={(event) => setSupplierName(event.target.value)}
                  />
                </div>

                <div className="grid gap-2">
                  <Label htmlFor="aggregate-api-sort">顺序值</Label>
                  <Input
                    id="aggregate-api-sort"
                    type="number"
                    min={0}
                    step={1}
                    value={sortDraft}
                    disabled={!isServiceReady}
                    onChange={(event) => setSortDraft(event.target.value)}
                  />
                  <p className="text-[11px] leading-4 text-muted-foreground">
                    值越小越靠前，用于聚合 API 轮转优先级
                  </p>
                </div>

                <div className="grid gap-2">
                  <Label htmlFor="aggregate-api-provider">协议类型</Label>
                  <Select
                    value={providerType}
                    disabled={!isServiceReady}
                    onValueChange={(value) => {
                      if (!value) return;
                      setProviderType(value);
                    }}
                  >
                    <SelectTrigger id="aggregate-api-provider" className="w-full">
                      <SelectValue>
                        {(value) =>
                          AGGREGATE_API_PROVIDER_LABELS[String(value || "")] ||
                          "Codex"
                        }
                      </SelectValue>
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="codex">Codex</SelectItem>
                      <SelectItem value="claude">Claude</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div className="grid gap-2">
                  <Label htmlFor="aggregate-api-auth-type">认证类型</Label>
                  <Select
                    value={authType}
                    disabled={!isServiceReady}
                    onValueChange={(value) => {
                      const next = value === "userpass" ? "userpass" : "apikey";
                      setAuthType(next);
                      setGeneratedKey("");
                      setApiKeyRows([createApiKeyRow()]);
                      setUsername("");
                      setPassword("");
                    }}
                  >
                    <SelectTrigger
                      id="aggregate-api-auth-type"
                      className="w-full"
                    >
                      <SelectValue>
                        {(value) =>
                          String(value || "") === "userpass"
                            ? "账号密码"
                            : "APIKey"
                        }
                      </SelectValue>
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="apikey">APIKey</SelectItem>
                      <SelectItem value="userpass">账号密码</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
              </div>

              <div className="grid gap-2">
                <div className="flex items-center justify-between gap-3">
                  <Label>支持模型</Label>
                  {aggregateApi?.id ? (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      className="h-8 gap-1.5 px-2 text-xs"
                      disabled={!isServiceReady || isRefreshingModels}
                      onClick={refreshModelCatalog}
                    >
                      <RefreshCw
                        className={
                          isRefreshingModels
                            ? "h-3.5 w-3.5 animate-spin"
                            : "h-3.5 w-3.5"
                        }
                      />
                      更新模型
                    </Button>
                  ) : null}
                </div>
                {catalogModels.length > 0 ? (
                  <div className="grid max-h-44 gap-1 overflow-y-auto rounded-md border border-border/60 p-2 sm:grid-cols-2">
                    {catalogModels.map((model) => {
                      const checked = supportedModels.includes(model);
                      return (
                        <label
                          key={model}
                          className="flex min-w-0 items-center gap-2 rounded px-1.5 py-1 text-sm hover:bg-muted/50"
                        >
                          <Checkbox
                            checked={checked}
                            disabled={!isServiceReady}
                            onCheckedChange={(value) =>
                              toggleSupportedModel(model, Boolean(value))
                            }
                          />
                          <span className="truncate font-mono text-xs" title={model}>
                            {model}
                          </span>
                        </label>
                      );
                    })}
                  </div>
                ) : (
                  <div className="rounded-md border border-dashed border-border/60 px-3 py-2 text-xs text-muted-foreground">
                    暂无可选模型
                  </div>
                )}
              </div>

              <div className="grid gap-2">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <Label>模型 ID 映射</Label>
                    <p className="text-[11px] leading-4 text-muted-foreground">
                      客户端用「对外模型名」请求，转发时自动替换为供应商的上游模型 ID（如
                      DeepSeek-V4.1-Flash-1017 → deepseek-flash）；同一上游模型可映射多个对外名，匹配严格区分大小写。
                    </p>
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="h-8 gap-1.5 px-2 text-xs"
                    disabled={!isServiceReady}
                    onClick={addModelMappingRow}
                  >
                    <Plus className="h-3.5 w-3.5" />
                    添加映射
                  </Button>
                </div>
                {modelMappingRows.length > 0 ? (
                  <div className="grid gap-2">
                    {modelMappingRows.map((row) => (
                      <div key={row.key} className="flex items-center gap-2">
                        <Input
                          className="font-mono text-xs"
                          placeholder="上游模型 ID，如 deepseek41flash1017"
                          value={row.upstream}
                          disabled={!isServiceReady}
                          onChange={(event) =>
                            updateModelMappingRow(
                              row.key,
                              "upstream",
                              event.target.value
                            )
                          }
                        />
                        <span className="shrink-0 text-muted-foreground">→</span>
                        <Input
                          className="font-mono text-xs"
                          placeholder="对外模型名，如 deepseek-flash"
                          value={row.exposed}
                          disabled={!isServiceReady}
                          onChange={(event) =>
                            updateModelMappingRow(
                              row.key,
                              "exposed",
                              event.target.value
                            )
                          }
                        />
                        <label
                          className="flex shrink-0 cursor-pointer items-center gap-1.5"
                          title="在模型列表中同时显示原始上游模型 ID"
                        >
                          <span className="whitespace-nowrap text-[11px] text-muted-foreground">
                            显示原ID
                          </span>
                          <Switch
                            checked={row.showOriginal}
                            disabled={!isServiceReady}
                            onCheckedChange={(checked) =>
                              toggleModelMappingShowOriginal(
                                row.key,
                                Boolean(checked)
                              )
                            }
                          />
                        </label>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          className="h-8 w-8 shrink-0 text-muted-foreground hover:text-destructive"
                          disabled={!isServiceReady}
                          onClick={() => removeModelMappingRow(row.key)}
                        >
                          <X className="h-4 w-4" />
                        </Button>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="rounded-md border border-dashed border-border/60 px-3 py-2 text-xs text-muted-foreground">
                    未配置映射，模型将按原 ID 转发
                  </div>
                )}
              </div>

              <div className="grid gap-2">
                <Label htmlFor="aggregate-api-url">URL</Label>
                <Input
                  id="aggregate-api-url"
                  placeholder={
                    AGGREGATE_API_URL_PLACEHOLDERS[providerType] || "请输入 URL"
                  }
                  value={url}
                  disabled={!isServiceReady}
                  onChange={(event) => setUrl(event.target.value)}
                />
              </div>

              {authType === "apikey" ? (
                <div className="grid gap-2">
                  <div className="flex items-center justify-between gap-3">
                    <div>
                      <Label htmlFor="aggregate-api-key">密钥</Label>
                      <p className="text-[11px] leading-4 text-muted-foreground">
                        可配置多个密钥，实际请求时按顺序轮询使用。
                      </p>
                    </div>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      className="h-8 gap-1.5 px-2 text-xs"
                      disabled={!isServiceReady}
                      onClick={addApiKeyRow}
                    >
                      <Plus className="h-3.5 w-3.5" />
                      添加密钥
                    </Button>
                  </div>
                  <div className="grid gap-2">
                    {apiKeyRows.map((row, index) => (
                      <div key={row.id} className="flex items-center gap-2">
                        <Input
                          id={index === 0 ? "aggregate-api-key" : undefined}
                          type="password"
                          placeholder={`请输入密钥 ${index + 1}`}
                          value={row.value}
                          disabled={!isServiceReady}
                          onChange={(event) =>
                            updateApiKeyRow(row.id, event.target.value)
                          }
                        />
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          className="h-8 w-8 shrink-0 text-muted-foreground hover:text-destructive"
                          disabled={!isServiceReady || apiKeyRows.length <= 1}
                          onClick={() => removeApiKeyRow(row.id)}
                        >
                          <X className="h-4 w-4" />
                        </Button>
                      </div>
                    ))}
                  </div>
                </div>
              ) : (
                <div className="grid gap-4 lg:grid-cols-2">
                  <div className="grid gap-2">
                    <Label htmlFor="aggregate-api-username">账号</Label>
                    <Input
                      id="aggregate-api-username"
                      placeholder={aggregateApi?.id ? "留空则保持原值" : "请输入账号"}
                      value={username}
                      disabled={!isServiceReady}
                      onChange={(event) => setUsername(event.target.value)}
                    />
                  </div>
                  <div className="grid gap-2">
                    <Label htmlFor="aggregate-api-password">密码</Label>
                    <Input
                      id="aggregate-api-password"
                      type="password"
                      placeholder={aggregateApi?.id ? "留空则保持原值" : "请输入密码"}
                      value={password}
                      disabled={!isServiceReady}
                      onChange={(event) => setPassword(event.target.value)}
                    />
                  </div>
                </div>
              )}

              <div className="grid gap-2">
                <Label htmlFor="aggregate-api-sub2api">Sub2API 账户</Label>
                <Select value={sub2apiAccountId || "none"} disabled={!isServiceReady} onValueChange={(value) => setSub2apiAccountId(value === "none" || !value ? "" : value)}>
                  <SelectTrigger id="aggregate-api-sub2api" className="w-full">
                    <SelectValue>{resolveSub2apiAccountLabel}</SelectValue>
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="none">未绑定</SelectItem>
                    {sub2apiAccounts.map((account) => (
                      <SelectItem key={account.id} value={account.id}>
                        {formatSub2apiAccountLabel(account)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <p className="text-[11px] leading-4 text-muted-foreground">用量、余额和上游耗时将从所选 Sub2API 账户同步。</p>
              </div>

              <div className="grid gap-2">
                <Label htmlFor="aggregate-api-request-compression">请求体压缩</Label>
                <Select
                  value={requestCompression}
                  disabled={!isServiceReady}
                  onValueChange={(value) => {
                    setRequestCompression(
                      value === "gzip" || value === "zstd" ? value : "off"
                    );
                  }}
                >
                  <SelectTrigger
                    id="aggregate-api-request-compression"
                    className="w-full"
                  >
                    <SelectValue>
                      {(value) =>
                        String(value || "") === "gzip"
                          ? "gzip"
                          : String(value || "") === "zstd"
                            ? "zstd"
                            : "关闭"
                      }
                    </SelectValue>
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="off">关闭</SelectItem>
                    <SelectItem value="gzip">gzip</SelectItem>
                    <SelectItem value="zstd">zstd</SelectItem>
                  </SelectContent>
                </Select>
                <p className="text-[11px] leading-4 text-muted-foreground">
                  仅对大于 64KB 的请求体压缩；rayinai、xmapi 已验证支持，DeepSeek 不支持。上游拒绝压缩时自动回退明文重试。
                </p>
              </div>

              <div className="grid gap-3 rounded-xl border border-border/60 bg-muted/20 p-3">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <Label className="text-sm">限定平台密钥（可选）</Label>
                    <p className="text-[11px] text-muted-foreground">
                      勾选后仅这些平台密钥可以路由到该聚合 API，其他平台密钥的模型列表与轮转都不会包含它；不勾选表示对所有平台密钥开放。
                    </p>
                  </div>
                </div>
                {apiKeys.length > 0 ? (
                  <div className="grid max-h-44 grid-cols-6 gap-1 overflow-y-auto rounded-md border border-border/60 p-2">
                    {apiKeys.map((key) => {
                      const checked = allowedApiKeyIds.includes(key.id);
                      const label = key.name?.trim() || key.groupName?.trim() || key.id;
                      return (
                        <label
                          key={key.id}
                          className="flex min-w-0 items-center gap-2 rounded px-1.5 py-1 text-sm hover:bg-muted/50"
                        >
                          <Checkbox
                            checked={checked}
                            disabled={!isServiceReady}
                            onCheckedChange={(value) =>
                              toggleAllowedApiKey(key.id, Boolean(value))
                            }
                          />
                          <span
                            className="truncate text-xs"
                            title={`${label}\n${key.id}`}
                          >
                            {label}
                          </span>
                        </label>
                      );
                    })}
                  </div>
                ) : (
                  <div className="rounded-md border border-dashed border-border/60 px-3 py-2 text-xs text-muted-foreground">
                    暂无平台密钥
                  </div>
                )}
                {allowedApiKeyIds.length > 0 ? (
                  <p className="text-[11px] text-muted-foreground">
                    仅对已勾选的 {allowedApiKeyIds.length} 个平台密钥开放。
                  </p>
                ) : null}
              </div>

              <div className="grid gap-3 rounded-xl border border-border/60 bg-muted/20 p-3">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <Label className="text-sm">可用时间段</Label>
                    <p className="text-[11px] text-muted-foreground">
                      开启后仅在该时间段内参与聚合 API 轮转，支持跨天（如 23:00～07:30），按本机时区判断。
                    </p>
                  </div>
                  <Switch
                    checked={activeTimeEnabled}
                    disabled={!isServiceReady}
                    onCheckedChange={(checked) =>
                      setActiveTimeEnabled(Boolean(checked))
                    }
                  />
                </div>
                {activeTimeEnabled ? (
                  <div className="grid gap-3 md:grid-cols-2">
                    <div className="grid gap-2">
                      <Label className="text-xs" htmlFor="aggregate-api-active-start">
                        开始时间
                      </Label>
                      <Input
                        id="aggregate-api-active-start"
                        type="time"
                        value={activeTimeStart}
                        disabled={!isServiceReady}
                        onChange={(event) => setActiveTimeStart(event.target.value)}
                      />
                    </div>
                    <div className="grid gap-2">
                      <Label className="text-xs" htmlFor="aggregate-api-active-end">
                        结束时间
                      </Label>
                      <Input
                        id="aggregate-api-active-end"
                        type="time"
                        value={activeTimeEnd}
                        disabled={!isServiceReady}
                        onChange={(event) => setActiveTimeEnd(event.target.value)}
                      />
                    </div>
                  </div>
                ) : null}
              </div>

              <div className="grid gap-4 xl:grid-cols-2">
                <div className="grid gap-3 rounded-xl border border-border/60 bg-muted/20 p-3">
                  <div className="flex items-center justify-between gap-3">
                    <div>
                      <Label className="text-sm">自定义认证参数</Label>
                      <p className="text-[11px] text-muted-foreground">
                        关闭则按默认规则注入认证（APIKey=Bearer，账号密码=Basic）。
                      </p>
                    </div>
                    <Switch
                      checked={authCustomEnabled}
                      disabled={!isServiceReady}
                      onCheckedChange={(checked) =>
                        setAuthCustomEnabled(Boolean(checked))
                      }
                    />
                  </div>

                  {authCustomEnabled && authType === "apikey" ? (
                    <div className="grid gap-3">
                      <div className="grid gap-3 md:grid-cols-2">
                        <div className="grid gap-2">
                          <Label className="text-xs">位置</Label>
                          <Select
                            value={apiKeyLocation}
                            onValueChange={(value) =>
                              setApiKeyLocation(
                                value === "query" ? "query" : "header"
                              )
                            }
                            disabled={!isServiceReady}
                          >
                            <SelectTrigger className="w-full">
                              <SelectValue>
                                {(value) =>
                                  String(value || "") === "query"
                                    ? "Query"
                                    : "Header"
                                }
                              </SelectValue>
                            </SelectTrigger>
                            <SelectContent>
                              <SelectItem value="header">Header</SelectItem>
                              <SelectItem value="query">Query</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                        <div className="grid gap-2">
                          <Label className="text-xs">参数名</Label>
                          <Input
                            value={apiKeyName}
                            disabled={!isServiceReady}
                            placeholder={
                              apiKeyLocation === "query"
                                ? "api_key"
                                : "authorization"
                            }
                            onChange={(e) => setApiKeyName(e.target.value)}
                          />
                        </div>
                      </div>
                      {apiKeyLocation === "header" ? (
                        <div className="grid gap-2">
                          <Label className="text-xs">Header 格式</Label>
                          <Select
                            value={apiKeyHeaderValueFormat}
                            onValueChange={(value) =>
                              setApiKeyHeaderValueFormat(
                                value === "raw" ? "raw" : "bearer"
                              )
                            }
                            disabled={!isServiceReady}
                          >
                            <SelectTrigger className="w-full">
                              <SelectValue>
                                {(value) =>
                                  String(value || "") === "raw"
                                    ? "Raw"
                                    : "Bearer"
                                }
                              </SelectValue>
                            </SelectTrigger>
                            <SelectContent>
                              <SelectItem value="bearer">Bearer</SelectItem>
                              <SelectItem value="raw">Raw</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                      ) : null}
                    </div>
                  ) : null}

                  {authCustomEnabled && authType === "userpass" ? (
                    <div className="grid gap-3">
                      <div className="grid gap-2">
                        <Label className="text-xs">发送模式</Label>
                        <Select
                          value={userpassMode}
                          onValueChange={(value) => {
                            const next =
                              value === "headerPair" || value === "queryPair"
                                ? value
                                : "basic";
                            setUserpassMode(next);
                          }}
                          disabled={!isServiceReady}
                        >
                          <SelectTrigger className="w-full">
                            <SelectValue>
                              {(value) => {
                                const v = String(value || "");
                                if (v === "headerPair") return "Header 双字段";
                                if (v === "queryPair") return "Query 双字段";
                                return "HTTP Basic";
                              }}
                            </SelectValue>
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem value="basic">HTTP Basic</SelectItem>
                            <SelectItem value="headerPair">Header 双字段</SelectItem>
                            <SelectItem value="queryPair">Query 双字段</SelectItem>
                          </SelectContent>
                        </Select>
                      </div>
                      {userpassMode !== "basic" ? (
                        <div className="grid gap-3 md:grid-cols-2">
                          <div className="grid gap-2">
                            <Label className="text-xs">账号字段名</Label>
                            <Input
                              value={userpassUsernameName}
                              disabled={!isServiceReady}
                              onChange={(e) =>
                                setUserpassUsernameName(e.target.value)
                              }
                            />
                          </div>
                          <div className="grid gap-2">
                            <Label className="text-xs">密码字段名</Label>
                            <Input
                              value={userpassPasswordName}
                              disabled={!isServiceReady}
                              onChange={(e) =>
                                setUserpassPasswordName(e.target.value)
                              }
                            />
                          </div>
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </div>

                <div className="grid gap-3 rounded-xl border border-border/60 bg-muted/20 p-3">
                  <div className="flex items-center justify-between gap-3">
                    <div>
                      <Label className="text-sm">自定义 action</Label>
                      <p className="text-[11px] text-muted-foreground">
                        开启后将用该 path 覆盖转发 action（例如 GLM 前缀路径）。
                      </p>
                    </div>
                    <Switch
                      checked={actionCustomEnabled}
                      disabled={!isServiceReady}
                      onCheckedChange={(checked) =>
                        setActionCustomEnabled(Boolean(checked))
                      }
                    />
                  </div>
                  {actionCustomEnabled ? (
                    <div className="grid gap-2">
                      <Label className="text-xs">action path</Label>
                      <Input
                        value={action}
                        disabled={!isServiceReady}
                        placeholder="例如：/api/paas/v4/chat/completions"
                        onChange={(e) => setAction(e.target.value)}
                      />
                    </div>
                  ) : null}
                </div>
              </div>

              {generatedKey ? (
                <div className="space-y-2 border-t pt-2">
                  <Label className="flex items-center gap-1.5 text-xs text-primary">
                    <ShieldCheck className="h-3.5 w-3.5" /> 新密钥已生成
                    {generatedKey.split("\n").length > 1
                      ? `（${generatedKey.split("\n").length} 个）`
                      : ""}
                  </Label>
                  <div className="flex gap-2">
                    <div className="max-h-28 min-w-0 flex-1 overflow-y-auto whitespace-pre-wrap break-all rounded-md border border-input bg-primary/5 px-3 py-2 font-mono text-sm leading-5">
                      {generatedKey}
                    </div>
                    <Button
                      variant="outline"
                      onClick={() => void copyKey()}
                      disabled={!generatedKey}
                    >
                      <Clipboard className="h-4 w-4" />
                    </Button>
                  </div>
                </div>
              ) : null}
            </div>
          </div>

          <div className="border-t border-border/50 px-5 py-3">
            <DialogFooter>
              {!generatedKey ? (
                <DialogClose
                  className={buttonVariants({ variant: "ghost" })}
                  type="button"
                >
                  取消
                </DialogClose>
              ) : null}
              {!generatedKey ? (
                <Button
                  onClick={() => void handleSave()}
                  disabled={!isServiceReady || isLoading}
                >
                  {isLoading ? "保存中..." : "完成"}
                </Button>
              ) : null}
            </DialogFooter>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
