use codexmanager_core::rpc::types::{AggregateApiListResult, JsonRpcRequest, JsonRpcResponse};

use crate::{
    create_aggregate_api, delete_aggregate_api, disable_aggregate_api, enable_aggregate_api,
    list_aggregate_apis, read_aggregate_api_secret, test_aggregate_api_connection,
    read_aggregate_api_usage_summary, refresh_aggregate_api_model_catalog,
    save_aggregate_api_usage_credentials, sync_all_aggregate_api_usage, update_aggregate_api,
};

/// 函数 `api_id_param`
///
/// 作者: gaohongshun
///
/// 时间: 2026-04-02
///
/// # 参数
/// - req: 参数 req
///
/// # 返回
/// 返回函数执行结果
fn api_id_param(req: &JsonRpcRequest) -> Option<&str> {
    super::str_param(req, "id").or_else(|| super::str_param(req, "apiId"))
}

/// null/缺省表示不修改映射，空对象表示清空。
fn model_mapping_param(req: &JsonRpcRequest) -> Option<serde_json::Value> {
    req.params
        .as_ref()
        .and_then(|params| params.get("modelMapping"))
        .filter(|value| !value.is_null())
        .cloned()
}

/// 函数 `try_handle`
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
pub(super) fn try_handle(req: &JsonRpcRequest) -> Option<JsonRpcResponse> {
    let result = match req.method.as_str() {
        "aggregateApi/list" => super::value_or_error(
            list_aggregate_apis().map(|items| AggregateApiListResult { items }),
        ),
        "aggregateApi/create" => {
            let provider_type = super::string_param(req, "providerType");
            let supported_models = super::string_array_param(req, "supportedModels");
            let supplier_name = super::string_param(req, "supplierName");
            let sort = super::i64_param(req, "sort");
            let url = super::string_param(req, "url");
            let key = super::string_param(req, "key");
            let auth_type = super::string_param(req, "authType");
            let auth_custom_enabled = super::bool_param(req, "authCustomEnabled");
            let auth_params = req
                .params
                .as_ref()
                .and_then(|v| v.get("authParams"))
                .cloned();
            let action_custom_enabled = super::bool_param(req, "actionCustomEnabled");
            let action = super::string_param(req, "action");
            let username = super::string_param(req, "username");
            let password = super::string_param(req, "password");
            let sub2api_account_id = super::string_param(req, "sub2apiAccountId");
            let active_time_start = super::string_param(req, "activeTimeStart");
            let active_time_end = super::string_param(req, "activeTimeEnd");
            let request_compression = super::string_param(req, "requestCompression");
            let model_mapping = model_mapping_param(req);
            let keys = super::string_array_param(req, "keys");
            let allowed_api_key_ids = super::string_array_param(req, "allowedApiKeyIds");
            super::value_or_error(create_aggregate_api(
                url,
                key,
                provider_type,
                supported_models,
                supplier_name,
                sort,
                auth_type,
                auth_custom_enabled,
                auth_params,
                action_custom_enabled,
                action,
                username,
                password,
                sub2api_account_id,
                active_time_start,
                active_time_end,
                request_compression,
                model_mapping,
                keys,
                allowed_api_key_ids,
            ))
        }
        "aggregateApi/update" => {
            let api_id = api_id_param(req).unwrap_or("");
            let provider_type = super::string_param(req, "providerType");
            let supported_models = super::string_array_param(req, "supportedModels");
            let supplier_name = super::string_param(req, "supplierName");
            let sort = super::i64_param(req, "sort");
            let url = super::string_param(req, "url");
            let key = super::string_param(req, "key");
            let auth_type = super::string_param(req, "authType");
            let auth_custom_enabled = super::bool_param(req, "authCustomEnabled");
            let auth_params = req
                .params
                .as_ref()
                .and_then(|v| v.get("authParams"))
                .cloned();
            let action_custom_enabled = super::bool_param(req, "actionCustomEnabled");
            let action = super::string_param(req, "action");
            let username = super::string_param(req, "username");
            let password = super::string_param(req, "password");
            let sub2api_account_id = super::string_param(req, "sub2apiAccountId");
            let active_time_start = super::string_param(req, "activeTimeStart");
            let active_time_end = super::string_param(req, "activeTimeEnd");
            let request_compression = super::string_param(req, "requestCompression");
            let model_mapping = model_mapping_param(req);
            let keys = super::string_array_param(req, "keys");
            let allowed_api_key_ids = super::string_array_param(req, "allowedApiKeyIds");
            super::ok_or_error(update_aggregate_api(
                api_id,
                url,
                key,
                provider_type,
                supported_models,
                supplier_name,
                sort,
                auth_type,
                auth_custom_enabled,
                auth_params,
                action_custom_enabled,
                action,
                username,
                password,
                sub2api_account_id,
                active_time_start,
                active_time_end,
                request_compression,
                model_mapping,
                keys,
                allowed_api_key_ids,
            ))
        }
        "aggregateApi/readSecret" => {
            let api_id = api_id_param(req).unwrap_or("");
            super::value_or_error(read_aggregate_api_secret(api_id))
        }
        "aggregateApi/delete" => {
            let api_id = api_id_param(req).unwrap_or("");
            super::ok_or_error(delete_aggregate_api(api_id))
        }
        "aggregateApi/disable" => {
            let api_id = api_id_param(req).unwrap_or("");
            super::ok_or_error(disable_aggregate_api(api_id))
        }
        "aggregateApi/enable" => {
            let api_id = api_id_param(req).unwrap_or("");
            super::ok_or_error(enable_aggregate_api(api_id))
        }
        "aggregateApi/testConnection" => {
            let api_id = api_id_param(req).unwrap_or("");
            super::value_or_error(test_aggregate_api_connection(api_id))
        }
        "aggregateApi/refreshModels" => {
            let api_id = api_id_param(req).unwrap_or("");
            super::value_or_error(refresh_aggregate_api_model_catalog(api_id))
        }
        "aggregateApi/usageSummary" => super::value_or_error(read_aggregate_api_usage_summary()),
        "aggregateApi/usageSync" => super::value_or_error(sync_all_aggregate_api_usage()),
        "aggregateApi/usageCredentials/update" => {
            let api_id = api_id_param(req).unwrap_or("");
            let auth_token = super::string_param(req, "authToken");
            let refresh_token = super::string_param(req, "refreshToken");
            let token_expires_at = super::i64_param(req, "tokenExpiresAt");
            super::ok_or_error(save_aggregate_api_usage_credentials(
                api_id,
                auth_token,
                refresh_token,
                token_expires_at,
            ))
        }
        _ => return None,
    };

    Some(super::response(req, result))
}

#[cfg(test)]
mod tests {
    use super::try_handle;
    use codexmanager_core::rpc::types::JsonRpcRequest;

    /// 函数 `rpc_request`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - method: 参数 method
    /// - params: 参数 params
    ///
    /// # 返回
    /// 返回函数执行结果
    fn rpc_request(method: &str, params: serde_json::Value) -> JsonRpcRequest {
        JsonRpcRequest {
            id: 1.into(),
            method: method.to_string(),
            params: Some(params),
            trace: None,
        }
    }

    /// 函数 `error_message`
    ///
    /// 作者: gaohongshun
    ///
    /// 时间: 2026-04-02
    ///
    /// # 参数
    /// - resp: 参数 resp
    ///
    /// # 返回
    /// 返回函数执行结果
    fn error_message(resp: &codexmanager_core::rpc::types::JsonRpcResponse) -> String {
        resp.result
            .get("error")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string()
    }

    /// 函数 `aggregate_api_update_accepts_id_and_api_id`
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
    fn aggregate_api_update_accepts_id_and_api_id() {
        let missing = try_handle(&rpc_request(
            "aggregateApi/update",
            serde_json::json!({ "supplierName": "codex" }),
        ))
        .expect("response");
        assert_eq!(error_message(&missing), "aggregate api id required");

        let with_id = try_handle(&rpc_request(
            "aggregateApi/update",
            serde_json::json!({ "id": "ag_test", "supplierName": "codex" }),
        ))
        .expect("response");
        assert_ne!(error_message(&with_id), "aggregate api id required");

        let with_api_id = try_handle(&rpc_request(
            "aggregateApi/update",
            serde_json::json!({ "apiId": "ag_test", "supplierName": "codex" }),
        ))
        .expect("response");
        assert_ne!(error_message(&with_api_id), "aggregate api id required");
    }

    /// 函数 `aggregate_api_test_connection_accepts_id_and_api_id`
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
    fn aggregate_api_test_connection_accepts_id_and_api_id() {
        let missing = try_handle(&rpc_request(
            "aggregateApi/testConnection",
            serde_json::json!({}),
        ))
        .expect("response");
        assert_eq!(error_message(&missing), "aggregate api id required");

        let with_id = try_handle(&rpc_request(
            "aggregateApi/testConnection",
            serde_json::json!({ "id": "ag_test" }),
        ))
        .expect("response");
        assert_ne!(error_message(&with_id), "aggregate api id required");

        let with_api_id = try_handle(&rpc_request(
            "aggregateApi/testConnection",
            serde_json::json!({ "apiId": "ag_test" }),
        ))
        .expect("response");
        assert_ne!(error_message(&with_api_id), "aggregate api id required");
    }

    #[test]
    fn aggregate_api_disable_accepts_id_and_api_id() {
        let missing = try_handle(&rpc_request("aggregateApi/disable", serde_json::json!({})))
            .expect("response");
        assert_eq!(error_message(&missing), "aggregate api id required");

        let with_id = try_handle(&rpc_request(
            "aggregateApi/disable",
            serde_json::json!({ "id": "ag_test" }),
        ))
        .expect("response");
        assert_ne!(error_message(&with_id), "aggregate api id required");

        let with_api_id = try_handle(&rpc_request(
            "aggregateApi/disable",
            serde_json::json!({ "apiId": "ag_test" }),
        ))
        .expect("response");
        assert_ne!(error_message(&with_api_id), "aggregate api id required");
    }
}
