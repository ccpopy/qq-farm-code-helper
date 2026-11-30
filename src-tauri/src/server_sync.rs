use crate::settings::normalize_server_url;
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, time::Duration};
use tokio::time::sleep;

#[derive(Debug, Serialize)]
struct AccountPayload<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<&'a str>,
    name: &'a str,
    code: &'a str,
    platform: &'static str,
    #[serde(rename = "loginType")]
    login_type: &'static str,
    uin: &'a str,
    qq: &'a str,
    nick: &'a str,
    avatar: &'a str,
}

#[derive(Debug, Serialize)]
struct WeChatAccountPayload<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<&'a str>,
    name: &'a str,
    code: &'a str,
    platform: &'static str,
    #[serde(rename = "loginType")]
    login_type: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    uin: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    nick: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    avatar: &'a str,
}

#[derive(Debug)]
struct ExistingAccount {
    id: String,
    name: String,
    gid: String,
}

#[derive(Debug, Deserialize)]
struct ApiEnvelope {
    ok: bool,
    error: Option<String>,
    data: Option<Value>,
    #[serde(default, rename = "addedCount")]
    added_count: Option<usize>,
    #[serde(default, rename = "removedCount")]
    removed_count: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct ConnectionInfo {
    pub username: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub account_id: String,
    pub account_name: String,
    pub nickname: String,
    pub platform: String,
    pub qq_number: String,
    pub gid: String,
    pub open_id: String,
    pub avatar_url: String,
    pub running: bool,
}

pub struct SyncAccountInput<'a> {
    pub account_name: &'a str,
    pub qq_number: &'a str,
    pub nickname: &'a str,
    pub avatar_url: &'a str,
    pub code: &'a str,
    pub expected_gid: Option<&'a str>,
}

pub struct WeChatSyncInput<'a> {
    pub account_id: Option<&'a str>,
    pub account_name: &'a str,
    pub code: &'a str,
    pub captured_gid: Option<&'a str>,
    pub captured_open_id: Option<&'a str>,
    pub captured_nickname: Option<&'a str>,
    pub captured_avatar_url: Option<&'a str>,
    pub expected_gid: Option<&'a str>,
    pub expected_open_id: Option<&'a str>,
}

#[derive(Debug, Serialize)]
struct FriendGidsPayload<'a> {
    gids: &'a [String],
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FriendGidSyncResult {
    pub submitted_count: usize,
    pub added_count: usize,
    pub known_friend_gid_count: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FriendGidCleanupResult {
    pub removed_count: usize,
    pub known_friend_gid_count: usize,
}

pub struct ServerClient {
    client: Client,
}

impl ServerClient {
    pub fn new() -> Result<Self, String> {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .no_proxy()
            .build()
            .map_err(|error| format!("创建服务器连接失败: {error}"))?;
        Ok(Self { client })
    }

    pub async fn test_connection(
        &self,
        server_url: &str,
        token: &str,
    ) -> Result<ConnectionInfo, String> {
        self.get_connection_info(server_url, token).await
    }

    async fn get_connection_info(
        &self,
        server_url: &str,
        token: &str,
    ) -> Result<ConnectionInfo, String> {
        let endpoint = endpoint(server_url, "/api/user/me")?;
        let response = self
            .send_with_retry("连接服务器失败", true, |client| {
                client.get(endpoint.as_str()).header("x-admin-token", token)
            })
            .await?;
        let envelope = parse_response(response).await?;
        let data = envelope
            .data
            .ok_or_else(|| "服务器没有返回用户信息".to_owned())?;
        let username = first_value(&data, &["username"]);
        if username.is_empty() {
            return Err("服务器没有返回当前用户名，已停止同步以避免覆盖其他用户账号".to_owned());
        }
        Ok(ConnectionInfo {
            username,
            role: first_value(&data, &["role"]),
        })
    }

    pub async fn sync_code(
        &self,
        server_url: &str,
        token: &str,
        input: SyncAccountInput<'_>,
    ) -> Result<AccountProfile, String> {
        let qq_number = validated_qq_number(input.qq_number)?;
        let connection = self.get_connection_info(server_url, token).await?;
        let accounts = self.get_accounts_data(server_url, token).await?;
        let existing = existing_qq_account(&accounts, qq_number, &connection);
        if let (Some(expected_gid), Some(existing)) = (input.expected_gid, existing.as_ref()) {
            let expected_gid = expected_gid.trim();
            if !expected_gid.is_empty() && !existing.gid.is_empty() && existing.gid != expected_gid
            {
                return Err(format!(
                    "服务器账号 {} 的 GID 与本次登录不符，已拒绝写入 Code",
                    existing.id
                ));
            }
        }
        let endpoint = endpoint(server_url, "/api/accounts")?;
        let fallback_avatar = qq_avatar_url(qq_number);
        let avatar = if input.avatar_url.trim().is_empty() {
            fallback_avatar.as_str()
        } else {
            input.avatar_url.trim()
        };
        let new_account_name;
        let account_name = if let Some(account) = &existing {
            let name = account.name.trim();
            if name.is_empty() {
                input.account_name
            } else {
                name
            }
        } else {
            // 服务端会把同名备注视为重新登录，首次同步时用 QQ 号区分账号。
            new_account_name = format!("{} ({qq_number})", input.account_name);
            let account_list = accounts
                .get("accounts")
                .and_then(Value::as_array)
                .ok_or_else(|| "服务器返回的账号列表格式无效".to_owned())?;
            if account_list
                .iter()
                .any(|account| first_value(account, &["name"]).trim() == new_account_name)
            {
                return Err("服务器已有同名账号，请修改账号备注后重试".to_owned());
            }
            &new_account_name
        };
        let payload = AccountPayload {
            id: existing.as_ref().map(|account| account.id.as_str()),
            name: account_name,
            code: input.code,
            platform: "qq",
            login_type: "manual",
            uin: qq_number,
            qq: qq_number,
            nick: input.nickname,
            avatar,
        };
        let response = self
            .send_with_retry("同步 Code 失败", false, |client| {
                client
                    .post(endpoint.as_str())
                    .header("x-admin-token", token)
                    .json(&payload)
            })
            .await?;
        let envelope = parse_response(response).await?;
        let data = envelope
            .data
            .ok_or_else(|| "服务器没有返回账号信息".to_owned())?;
        let profile = if let Some(existing) = &existing {
            account_profile_by_id(&data, &existing.id)
        } else {
            data.get("accounts")
                .and_then(Value::as_array)
                .and_then(|list| {
                    list.iter().find(|account| {
                        first_value(account, &["uin", "qq"]) == qq_number
                            && first_value(account, &["name"]) == account_name
                    })
                })
                .and_then(account_profile_from_value)
        }
        .filter(|profile| profile.qq_number == qq_number)
        .ok_or_else(|| format!("服务器没有返回 QQ {qq_number} 的账号信息"))?;

        self.start_and_poll_account(server_url, token, profile)
            .await
    }

    pub async fn list_platform_accounts(
        &self,
        server_url: &str,
        token: &str,
        platform: &str,
    ) -> Result<Vec<AccountProfile>, String> {
        let expected_platform = platform.trim().to_ascii_lowercase();
        let connection = self.get_connection_info(server_url, token).await?;
        let accounts = self.get_accounts_data(server_url, token).await?;
        let account_list = accounts
            .get("accounts")
            .and_then(Value::as_array)
            .ok_or_else(|| "服务器返回的账号列表格式无效".to_owned())?;
        let mut profiles = account_list
            .iter()
            .filter(|account| {
                normalized_account_platform(account) == expected_platform
                    && is_account_owned_by(account, &connection)
            })
            .filter_map(account_profile_from_value)
            .collect::<Vec<_>>();
        profiles.sort_by(|left, right| {
            let left_id = left.account_id.parse::<u64>().unwrap_or(u64::MAX);
            let right_id = right.account_id.parse::<u64>().unwrap_or(u64::MAX);
            left_id
                .cmp(&right_id)
                .then_with(|| left.account_id.cmp(&right.account_id))
        });
        Ok(profiles)
    }

    pub async fn sync_wechat_code(
        &self,
        server_url: &str,
        token: &str,
        input: WeChatSyncInput<'_>,
    ) -> Result<AccountProfile, String> {
        let code = input.code.trim();
        if code.is_empty() {
            return Err("没有可同步的微信登录 Code".to_owned());
        }
        let captured_gid = normalized_optional(input.captured_gid);
        let captured_open_id = normalized_optional(input.captured_open_id);
        let captured_nickname = normalized_optional(input.captured_nickname);
        let captured_avatar_url = normalized_optional(input.captured_avatar_url);

        let connection = self.get_connection_info(server_url, token).await?;
        let accounts = self.get_accounts_data(server_url, token).await?;
        let account_list = accounts
            .get("accounts")
            .and_then(Value::as_array)
            .ok_or_else(|| "服务器返回的账号列表格式无效".to_owned())?;

        let existing = if let Some(account_id) = normalized_optional(input.account_id) {
            Some(validate_existing_wechat_account(
                account_list,
                account_id,
                &connection,
                captured_gid,
                captured_open_id,
                input.expected_gid,
                input.expected_open_id,
            )?)
        } else {
            find_matching_wechat_account(account_list, &connection, captured_gid, captured_open_id)
        };

        let previous_ids = if existing.is_none() {
            account_list
                .iter()
                .filter_map(|account| {
                    let id = value_string(account.get("id"));
                    (!id.is_empty()).then_some(id)
                })
                .collect::<HashSet<_>>()
        } else {
            HashSet::new()
        };

        let new_account_name;
        let account_name = if let Some(account) = &existing {
            let existing_name = account.name.trim();
            if !existing_name.is_empty() {
                existing_name
            } else {
                normalized_optional(Some(input.account_name))
                    .or(captured_nickname)
                    .unwrap_or("微信农场")
            }
        } else {
            new_account_name = resolve_new_wechat_account_name(
                account_list,
                input.account_name,
                captured_nickname,
                captured_gid,
            )?;
            &new_account_name
        };

        let wechat_uin = captured_gid
            .map(|gid| format!("GID {gid}"))
            .unwrap_or_default();
        let endpoint = endpoint(server_url, "/api/accounts")?;
        let payload = WeChatAccountPayload {
            id: existing.as_ref().map(|account| account.id.as_str()),
            name: account_name,
            code,
            platform: "wx",
            login_type: "manual",
            uin: &wechat_uin,
            nick: captured_nickname.unwrap_or(""),
            avatar: captured_avatar_url.unwrap_or(""),
        };
        let response = self
            .send_with_retry("同步微信 Code 失败", false, |client| {
                client
                    .post(endpoint.as_str())
                    .header("x-admin-token", token)
                    .json(&payload)
            })
            .await?;
        let envelope = parse_response(response).await?;
        let data = envelope
            .data
            .ok_or_else(|| "服务器没有返回账号信息".to_owned())?;

        let profile = if let Some(existing) = &existing {
            account_profile_by_id(&data, &existing.id)
                .ok_or_else(|| format!("服务器没有返回微信账号 {} 的最新信息", existing.id))?
        } else {
            find_created_wechat_account(&data, &previous_ids, account_name)
                .ok_or_else(|| "服务器没有返回新增的微信账号信息".to_owned())?
        };

        self.start_and_poll_account(server_url, token, profile)
            .await
    }

    async fn start_and_poll_account(
        &self,
        server_url: &str,
        token: &str,
        mut profile: AccountProfile,
    ) -> Result<AccountProfile, String> {
        self.start_account(server_url, token, &profile.account_id)
            .await?;

        for _ in 0..30 {
            if profile.running {
                break;
            }
            sleep(Duration::from_millis(500)).await;
            if let Some(updated) = self
                .get_account_profile(server_url, token, &profile.account_id)
                .await?
            {
                profile = updated;
            }
        }
        Ok(profile)
    }

    pub async fn batch_add_friend_gids(
        &self,
        server_url: &str,
        token: &str,
        account_id: &str,
        gids: &[String],
    ) -> Result<FriendGidSyncResult, String> {
        validate_friend_gids(gids)?;
        let endpoint = endpoint(server_url, "/api/friend-known-gids/batch-add")?;
        let response = self
            .send_with_retry("批量同步好友 GID 失败", false, |client| {
                client
                    .post(endpoint.as_str())
                    .header("x-admin-token", token)
                    .header("x-account-id", account_id)
                    .json(&FriendGidsPayload { gids })
            })
            .await?;
        let envelope = parse_response(response).await?;
        let data = envelope
            .data
            .ok_or_else(|| "服务器没有返回好友 GID 设置".to_owned())?;
        let known_friend_gid_count = known_friend_gid_count(&data)?;
        Ok(FriendGidSyncResult {
            submitted_count: gids.len(),
            added_count: envelope.added_count.unwrap_or_default(),
            known_friend_gid_count,
        })
    }

    pub async fn batch_remove_friend_gids(
        &self,
        server_url: &str,
        token: &str,
        account_id: &str,
        gids: &[String],
    ) -> Result<FriendGidCleanupResult, String> {
        validate_friend_gids(gids)?;
        let endpoint = endpoint(server_url, "/api/friend-known-gids/batch-remove")?;
        let response = self
            .send_with_retry("清理自身 GID 失败", false, |client| {
                client
                    .post(endpoint.as_str())
                    .header("x-admin-token", token)
                    .header("x-account-id", account_id)
                    .json(&FriendGidsPayload { gids })
            })
            .await?;
        let envelope = parse_response(response).await?;
        let data = envelope
            .data
            .ok_or_else(|| "服务器没有返回好友 GID 设置".to_owned())?;
        Ok(FriendGidCleanupResult {
            removed_count: envelope.removed_count.unwrap_or_default(),
            known_friend_gid_count: known_friend_gid_count(&data)?,
        })
    }

    async fn start_account(
        &self,
        server_url: &str,
        token: &str,
        account_id: &str,
    ) -> Result<(), String> {
        let path = format!("/api/accounts/{account_id}/start");
        let endpoint = endpoint(server_url, &path)
            .map_err(|error| format!("Code 已同步，但自动启动远程账号失败: {error}"))?;
        let response = self
            .send_with_retry(
                "Code 已同步，但自动启动远程账号失败",
                false,
                |client| {
                    client
                        .post(endpoint.as_str())
                        .header("x-admin-token", token)
                },
            )
            .await?;
        parse_response(response)
            .await
            .map(|_| ())
            .map_err(|error| format!("Code 已同步，但自动启动远程账号失败: {error}"))
    }

    async fn get_account_profile(
        &self,
        server_url: &str,
        token: &str,
        account_id: &str,
    ) -> Result<Option<AccountProfile>, String> {
        let data = self.get_accounts_data(server_url, token).await?;
        Ok(account_profile_by_id(&data, account_id))
    }

    async fn get_accounts_data(&self, server_url: &str, token: &str) -> Result<Value, String> {
        let endpoint = endpoint(server_url, "/api/accounts")?;
        let response = self
            .send_with_retry("读取远程账号信息失败", true, |client| {
                client.get(endpoint.as_str()).header("x-admin-token", token)
            })
            .await?;
        let envelope = parse_response(response).await?;
        envelope
            .data
            .ok_or_else(|| "服务器没有返回账号列表".to_owned())
    }

    async fn send_with_retry<F>(
        &self,
        prefix: &str,
        retry_on_reset: bool,
        build: F,
    ) -> Result<reqwest::Response, String>
    where
        F: Fn(&Client) -> reqwest::RequestBuilder,
    {
        let mut remaining_retries = 2;
        loop {
            match build(&self.client).send().await {
                Ok(response) => return Ok(response),
                Err(error)
                    if remaining_retries > 0
                        && (error.is_connect()
                            || (retry_on_reset && is_connection_reset(&error))) =>
                {
                    remaining_retries -= 1;
                    sleep(Duration::from_millis(40)).await;
                }
                Err(error) => return Err(format_request_error(prefix, error)),
            }
        }
    }
}

fn validated_qq_number(value: &str) -> Result<&str, String> {
    let value = value.trim();
    if (5..=12).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(value)
    } else {
        Err("拒绝同步：当前 QQ 号未通过本地身份确认，服务器不会创建账号".to_owned())
    }
}

fn validate_friend_gids(gids: &[String]) -> Result<(), String> {
    if gids.is_empty() || gids.len() > 500 {
        return Err("好友 GID 数量必须在 1 到 500 之间".to_owned());
    }
    if gids.iter().any(|gid| {
        let gid = gid.trim();
        gid.is_empty()
            || gid.len() > 19
            || !gid.bytes().all(|byte| byte.is_ascii_digit())
            || gid.bytes().all(|byte| byte == b'0')
    }) {
        return Err("好友 GID 格式无效".to_owned());
    }
    Ok(())
}

fn known_friend_gid_count(data: &Value) -> Result<usize, String> {
    data.get("knownFriendGids")
        .and_then(Value::as_array)
        .map(Vec::len)
        .ok_or_else(|| "服务器返回的好友 GID 设置无效".to_owned())
}

impl AccountProfile {
    pub(crate) fn has_game_identity(&self) -> bool {
        !self.nickname.is_empty() && (!self.gid.is_empty() || !self.open_id.is_empty())
    }
}

fn existing_qq_account(
    data: &Value,
    qq_number: &str,
    connection: &ConnectionInfo,
) -> Option<ExistingAccount> {
    data.get("accounts")
        .and_then(Value::as_array)?
        .iter()
        .filter_map(|account| {
            if normalized_account_platform(account) != "qq" {
                return None;
            }
            if first_value(account, &["uin", "qq"]) != qq_number {
                return None;
            }
            if !is_account_owned_by(account, connection) {
                return None;
            }

            let id = value_string(account.get("id"));
            if id.is_empty() {
                return None;
            }
            Some(ExistingAccount {
                id,
                name: first_value(account, &["name"]),
                gid: first_value(account, &["gid"]),
            })
        })
        // qq-farm-bot 的数字 ID 按创建顺序递增；已有重复项时优先复用最早账号，
        // 以最大概率保留用户最初绑定在该 ID 下的策略与配置。
        .min_by_key(|account| account.id.parse::<u64>().unwrap_or(u64::MAX))
}

fn normalized_account_platform(account: &Value) -> String {
    let platform = first_value(account, &["platform"]).to_ascii_lowercase();
    if platform.is_empty() {
        "qq".to_owned()
    } else {
        platform
    }
}

fn is_account_owned_by(account: &Value, connection: &ConnectionInfo) -> bool {
    let username = first_value(account, &["username"]);
    username == connection.username
        || (username.is_empty() && connection.role.eq_ignore_ascii_case("admin"))
}

fn normalized_optional(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

fn extract_wechat_gid(account: &Value) -> String {
    let explicit = first_value(account, &["gid"]);
    if !explicit.is_empty() {
        return explicit;
    }
    if normalized_account_platform(account) != "wx" {
        return String::new();
    }
    parse_gid_from_uin(&first_value(account, &["uin"])).unwrap_or_default()
}

fn parse_gid_from_uin(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let candidate = if trimmed
        .get(..3)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("gid"))
    {
        trimmed[3..].trim_start_matches([':', ' ']).trim()
    } else {
        trimmed
    };
    (!candidate.is_empty()
        && candidate.len() <= 19
        && candidate.bytes().all(|byte| byte.is_ascii_digit())
        && candidate.bytes().any(|byte| byte != b'0'))
    .then(|| candidate.to_owned())
}

fn validate_existing_wechat_account(
    account_list: &[Value],
    account_id: &str,
    connection: &ConnectionInfo,
    captured_gid: Option<&str>,
    captured_open_id: Option<&str>,
    expected_gid: Option<&str>,
    expected_open_id: Option<&str>,
) -> Result<ExistingAccount, String> {
    let account = account_list
        .iter()
        .find(|candidate| value_string(candidate.get("id")) == account_id)
        .ok_or_else(|| format!("服务器微信账号 {account_id} 不存在，请刷新列表后重试"))?;

    if normalized_account_platform(account) != "wx" {
        return Err(format!(
            "服务器账号 {account_id} 不是微信账号，已拒绝写入 Code"
        ));
    }
    if !is_account_owned_by(account, connection) {
        return Err(format!(
            "服务器账号 {account_id} 不属于当前用户，已拒绝写入 Code"
        ));
    }

    let server_gid = extract_wechat_gid(account);
    let remote_gid = if server_gid.is_empty() {
        normalized_optional(expected_gid).unwrap_or("")
    } else {
        server_gid.as_str()
    };
    if let Some(captured_gid) = captured_gid
        && !remote_gid.is_empty()
        && remote_gid != captured_gid
    {
        return Err(format!(
            "服务器微信账号 {account_id} 的 GID 与本次登录不符，已拒绝写入 Code"
        ));
    }

    let server_open_id = first_value(account, &["openId", "open_id"]);
    let remote_open_id = if server_open_id.is_empty() {
        normalized_optional(expected_open_id).unwrap_or("")
    } else {
        server_open_id.as_str()
    };
    if let Some(captured_open_id) = captured_open_id
        && !remote_open_id.is_empty()
        && remote_open_id != captured_open_id
    {
        return Err(format!(
            "服务器微信账号 {account_id} 的 OpenID 与本次登录不符，已拒绝写入 Code"
        ));
    }

    Ok(ExistingAccount {
        id: account_id.to_owned(),
        name: first_value(account, &["name"]),
        gid: server_gid,
    })
}

fn find_matching_wechat_account(
    account_list: &[Value],
    connection: &ConnectionInfo,
    captured_gid: Option<&str>,
    captured_open_id: Option<&str>,
) -> Option<ExistingAccount> {
    if captured_gid.is_none() && captured_open_id.is_none() {
        return None;
    }
    account_list
        .iter()
        .filter_map(|account| {
            if normalized_account_platform(account) != "wx"
                || !is_account_owned_by(account, connection)
            {
                return None;
            }
            let id = value_string(account.get("id"));
            if id.is_empty() {
                return None;
            }
            let remote_gid = extract_wechat_gid(account);
            let remote_open_id = first_value(account, &["openId", "open_id"]);
            if let Some(gid) = captured_gid
                && !remote_gid.is_empty()
                && remote_gid != gid
            {
                return None;
            }
            if let Some(open_id) = captured_open_id
                && !remote_open_id.is_empty()
                && remote_open_id != open_id
            {
                return None;
            }
            let gid_matches =
                captured_gid.is_some_and(|gid| !remote_gid.is_empty() && remote_gid == gid);
            let open_id_matches = captured_open_id
                .is_some_and(|open_id| !remote_open_id.is_empty() && remote_open_id == open_id);
            (gid_matches || open_id_matches).then(|| ExistingAccount {
                id,
                name: first_value(account, &["name"]),
                gid: remote_gid,
            })
        })
        .min_by_key(|account| account.id.parse::<u64>().unwrap_or(u64::MAX))
}

fn resolve_new_wechat_account_name(
    account_list: &[Value],
    requested_name: &str,
    captured_nickname: Option<&str>,
    captured_gid: Option<&str>,
) -> Result<String, String> {
    let has_name = |candidate: &str| {
        account_list
            .iter()
            .any(|account| first_value(account, &["name"]).trim() == candidate)
    };
    if let Some(requested) = normalized_optional(Some(requested_name)) {
        if has_name(requested) {
            return Err(format!(
                "服务器已有同名账号「{requested}」，请修改备注后重试"
            ));
        }
        return Ok(requested.to_owned());
    }
    let base = captured_nickname.unwrap_or("微信农场");
    if !has_name(base) {
        return Ok(base.to_owned());
    }
    if let Some(gid) = captured_gid {
        let disambiguated = format!("{base} ({gid})");
        if !has_name(&disambiguated) {
            return Ok(disambiguated);
        }
    }
    Err("服务器已有同名账号，请填写不同的微信备注后重试".to_owned())
}

fn find_created_wechat_account(
    data: &Value,
    previous_ids: &HashSet<String>,
    account_name: &str,
) -> Option<AccountProfile> {
    let accounts = data.get("accounts").and_then(Value::as_array)?;
    let new_wechat = accounts
        .iter()
        .filter(|account| {
            let id = value_string(account.get("id"));
            !id.is_empty()
                && !previous_ids.contains(&id)
                && normalized_account_platform(account) == "wx"
        })
        .collect::<Vec<_>>();
    let exact_name_matches = new_wechat
        .iter()
        .copied()
        .filter(|account| first_value(account, &["name"]).trim() == account_name.trim())
        .collect::<Vec<_>>();
    if exact_name_matches.len() == 1 {
        return account_profile_from_value(exact_name_matches[0]);
    }
    if new_wechat.len() == 1 {
        return account_profile_from_value(new_wechat[0]);
    }
    None
}

fn account_profile_by_id(data: &Value, account_id: &str) -> Option<AccountProfile> {
    data.get("accounts")
        .and_then(Value::as_array)?
        .iter()
        .find(|account| value_string(account.get("id")) == account_id)
        .and_then(account_profile_from_value)
}

fn account_profile_from_value(account: &Value) -> Option<AccountProfile> {
    let account_id = value_string(account.get("id"));
    if account_id.is_empty() {
        return None;
    }
    let platform = normalized_account_platform(account);
    let qq_number = if platform == "qq" {
        first_value(account, &["uin", "qq"])
    } else {
        String::new()
    };
    let avatar = first_value(account, &["avatar", "avatarUrl", "avatar_url"]);
    let avatar_url = if avatar.is_empty() && platform == "qq" {
        qq_avatar_url(&qq_number)
    } else {
        avatar
    };
    let gid = if platform == "wx" {
        extract_wechat_gid(account)
    } else {
        first_value(account, &["gid"])
    };
    Some(AccountProfile {
        account_id,
        account_name: first_value(account, &["name"]),
        nickname: first_value(account, &["nick", "nickname"]),
        platform,
        qq_number,
        gid,
        open_id: first_value(account, &["openId", "open_id"]),
        avatar_url,
        running: account
            .get("running")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn first_value(value: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| {
            let value = value_string(value.get(*key));
            (!value.is_empty()).then_some(value)
        })
        .unwrap_or_default()
}

fn value_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(value)) => value.trim().to_owned(),
        Some(Value::Number(value)) => value.to_string(),
        _ => String::new(),
    }
}

fn qq_avatar_url(qq_number: &str) -> String {
    let qq_number = qq_number.trim();
    if qq_number.is_empty() {
        String::new()
    } else {
        format!("https://q1.qlogo.cn/g?b=qq&nk={qq_number}&s=100")
    }
}

async fn parse_response(response: reqwest::Response) -> Result<ApiEnvelope, String> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| format!("读取服务器响应失败: {error}"))?;
    let envelope: ApiEnvelope = serde_json::from_str(&text)
        .map_err(|_| format!("服务器返回了非 JSON 响应 (HTTP {})", status.as_u16()))?;
    if status == StatusCode::UNAUTHORIZED {
        return Err("Token 已失效，请从 qq-farm-bot 侧边栏重新复制".to_owned());
    }
    if !status.is_success() || !envelope.ok {
        return Err(envelope
            .error
            .unwrap_or_else(|| format!("服务器请求失败 (HTTP {})", status.as_u16())));
    }
    Ok(envelope)
}

fn endpoint(server_url: &str, path: &str) -> Result<String, String> {
    let base = normalize_server_url(server_url)?;
    if base.is_empty() {
        return Err("请先填写服务器地址".to_owned());
    }
    Ok(format!("{base}{path}"))
}

fn is_connection_reset(error: &reqwest::Error) -> bool {
    use std::{error::Error, io};

    let mut current = error.source();
    while let Some(source) = current {
        if let Some(io_error) = source.downcast_ref::<io::Error>()
            && matches!(
                io_error.kind(),
                io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::BrokenPipe
            )
        {
            return true;
        }
        current = source.source();
    }
    false
}

fn format_request_error(prefix: &str, error: reqwest::Error) -> String {
    use std::{error::Error, fmt::Write};

    let mut message = format!("{prefix}: {error}");
    let mut current = error.source();
    while let Some(source) = current {
        let _ = write!(message, " ({source})");
        current = source.source();
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::VecDeque,
        sync::{Arc, Mutex},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        sync::oneshot,
    };
    use tokio_util::sync::CancellationToken;

    #[test]
    fn builds_api_endpoint() {
        assert_eq!(
            endpoint("https://farm.example.com/", "/api/accounts").unwrap(),
            "https://farm.example.com/api/accounts"
        );
    }

    #[test]
    fn admin_can_reuse_a_legacy_unowned_qq_account() {
        let data: Value = serde_json::from_str(
            r#"{"accounts":[{"id":"3","name":"旧版账号","username":"","platform":"qq","uin":"12345678"}]}"#,
        )
        .unwrap();
        let connection = ConnectionInfo {
            username: "admin".to_owned(),
            role: "admin".to_owned(),
        };

        let account = existing_qq_account(&data, "12345678", &connection).unwrap();
        assert_eq!(account.id, "3");
    }

    #[tokio::test]
    async fn sync_creates_account_when_qq_is_not_present() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"6","name":"Windows QQ","username":"admin","uin":"88888888","running":true}],"nextId":7}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"6","name":"Windows QQ","username":"admin","uin":"88888888","running":true},{"id":"7","name":"Windows QQ (12345678)","username":"admin","nick":"测试农夫","uin":"12345678","gid":1027000001,"openId":"openid-test","avatar":"https://example.com/avatar.png","running":true},{"id":"8","name":"Windows QQ (99999999)","username":"admin","uin":"99999999","running":true}]}}"#,
            r#"{"ok":true}"#,
        ])
        .await;

        let profile = ServerClient::new()
            .unwrap()
            .sync_code(
                &server_url,
                "synthetic-token",
                SyncAccountInput {
                    account_name: "Windows QQ",
                    qq_number: "12345678",
                    nickname: "本机昵称",
                    avatar_url: "https://example.com/local-avatar.png",
                    code: "testcode0123456789abcdef0123456789",
                    expected_gid: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(profile.account_id, "7");
        assert_eq!(profile.nickname, "测试农夫");
        assert_eq!(profile.gid, "1027000001");
        assert_eq!(profile.qq_number, "12345678");
        let requests = request_receiver.await.unwrap();
        assert_eq!(requests.len(), 4);
        assert!(requests[0].starts_with("GET /api/user/me HTTP/1.1"));
        assert!(requests[1].starts_with("GET /api/accounts HTTP/1.1"));
        let request = &requests[2];
        assert!(request.starts_with("POST /api/accounts HTTP/1.1"));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("x-admin-token: synthetic-token")
        );
        assert!(request.contains("\"platform\":\"qq\""));
        assert!(request.contains("\"loginType\":\"manual\""));
        assert!(request.contains("\"name\":\"Windows QQ (12345678)\""));
        assert!(request.contains("\"uin\":\"12345678\""));
        assert!(request.contains("\"nick\":\"本机昵称\""));
        assert!(request.contains("example.com/local-avatar.png"));
        assert!(!request.contains("\"id\":"));
        assert!(requests[3].starts_with("POST /api/accounts/7/start HTTP/1.1"));
        assert!(
            requests[3]
                .to_ascii_lowercase()
                .contains("x-admin-token: synthetic-token")
        );
    }

    #[tokio::test]
    async fn sync_updates_oldest_matching_qq_account_and_preserves_its_name() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"2","name":"主号原配置","username":"admin","platform":"qq","uin":"12345678","running":false},{"id":"7","name":"重复账号","username":"admin","platform":"qq","uin":"12345678","running":true},{"id":"8","name":"其他用户账号","username":"alice","platform":"qq","uin":"12345678","running":true}]}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"2","name":"主号原配置","username":"admin","platform":"qq","nick":"测试农夫","uin":"12345678","gid":1027000001,"openId":"openid-test","running":false},{"id":"7","name":"重复账号","username":"admin","platform":"qq","uin":"12345678","running":true}]}}"#,
            r#"{"ok":true}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"2","name":"主号原配置","username":"admin","platform":"qq","nick":"测试农夫","uin":"12345678","gid":1027000001,"openId":"openid-test","running":true},{"id":"7","name":"重复账号","username":"admin","platform":"qq","uin":"12345678","running":true}]}}"#,
        ])
        .await;

        let profile = ServerClient::new()
            .unwrap()
            .sync_code(
                &server_url,
                "synthetic-token",
                SyncAccountInput {
                    account_name: "Windows QQ",
                    qq_number: "12345678",
                    nickname: "本机昵称",
                    avatar_url: "",
                    code: "newcode0123456789abcdef0123456789",
                    expected_gid: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(profile.account_id, "2");
        assert_eq!(profile.account_name, "主号原配置");
        assert!(profile.running);
        let requests = request_receiver.await.unwrap();
        let request = &requests[2];
        assert!(request.contains("\"id\":\"2\""));
        assert!(request.contains("\"name\":\"主号原配置\""));
        assert!(request.contains("\"code\":\"newcode0123456789abcdef0123456789\""));
        assert!(!request.contains("\"id\":\"7\""));
        assert!(requests[3].starts_with("POST /api/accounts/2/start HTTP/1.1"));
        assert!(requests[4].starts_with("GET /api/accounts HTTP/1.1"));
    }

    #[tokio::test]
    async fn sync_does_not_update_same_qq_owned_by_another_user() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"5","name":"其他用户账号","username":"alice","platform":"qq","uin":"12345678","running":true}]}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"5","name":"其他用户账号","username":"alice","platform":"qq","uin":"12345678","running":true},{"id":"6","name":"Windows QQ (12345678)","username":"admin","platform":"qq","nick":"测试农夫","uin":"12345678","gid":1027000001,"openId":"openid-new","running":true}]}}"#,
            r#"{"ok":true}"#,
        ])
        .await;

        let profile = ServerClient::new()
            .unwrap()
            .sync_code(
                &server_url,
                "synthetic-token",
                SyncAccountInput {
                    account_name: "Windows QQ",
                    qq_number: "12345678",
                    nickname: "本机昵称",
                    avatar_url: "",
                    code: "newcode0123456789abcdef0123456789",
                    expected_gid: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(profile.account_id, "6");
        let requests = request_receiver.await.unwrap();
        assert!(!requests[2].contains("\"id\":"));
        assert!(requests[3].starts_with("POST /api/accounts/6/start HTTP/1.1"));
    }

    #[tokio::test]
    async fn sync_reports_when_account_was_saved_but_auto_start_failed() {
        let (server_url, _request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[],"nextId":7}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"7","name":"Windows QQ (12345678)","username":"admin","uin":"12345678","running":false}]}}"#,
            r#"{"ok":false,"error":"Account not found"}"#,
        ])
        .await;

        let error = ServerClient::new()
            .unwrap()
            .sync_code(
                &server_url,
                "synthetic-token",
                SyncAccountInput {
                    account_name: "Windows QQ",
                    qq_number: "12345678",
                    nickname: "本机昵称",
                    avatar_url: "",
                    code: "newcode0123456789abcdef0123456789",
                    expected_gid: None,
                },
            )
            .await
            .unwrap_err();

        assert_eq!(
            error,
            "Code 已同步，但自动启动远程账号失败: Account not found"
        );
    }

    #[tokio::test]
    async fn rejects_sync_without_a_confirmed_qq_number() {
        let result = ServerClient::new()
            .unwrap()
            .sync_code(
                "http://127.0.0.1:9",
                "synthetic-token",
                SyncAccountInput {
                    account_name: "Windows QQ",
                    qq_number: "",
                    nickname: "未确认账号",
                    avatar_url: "",
                    code: "testcode0123456789abcdef0123456789",
                    expected_gid: None,
                },
            )
            .await;
        assert!(result.unwrap_err().contains("服务器不会创建账号"));
    }

    #[tokio::test]
    async fn rejects_sync_when_expected_gid_does_not_match_existing_account() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"2","name":"主号原配置","username":"admin","platform":"qq","uin":"12345678","gid":1027000001,"running":false}]}}"#,
        ])
        .await;

        let error = ServerClient::new()
            .unwrap()
            .sync_code(
                &server_url,
                "synthetic-token",
                SyncAccountInput {
                    account_name: "Windows QQ",
                    qq_number: "12345678",
                    nickname: "本机昵称",
                    avatar_url: "",
                    code: "newcode0123456789abcdef0123456789",
                    expected_gid: Some("9999999999"),
                },
            )
            .await
            .unwrap_err();

        assert!(error.contains("GID"));
        assert!(error.contains("已拒绝写入 Code"));
        let requests = request_receiver.await.unwrap();
        assert_eq!(requests.len(), 2);
        assert!(
            requests
                .iter()
                .all(|request| !request.contains("POST /api/accounts HTTP/1.1"))
        );
    }

    #[tokio::test]
    async fn friend_sync_posts_only_gids_to_the_selected_account() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"knownFriendGids":[10001,10002,10003]},"addedCount":2}"#,
        ])
        .await;
        let gids = vec!["10001".to_owned(), "10002".to_owned()];

        let result = ServerClient::new()
            .unwrap()
            .batch_add_friend_gids(&server_url, "synthetic-token", "7", &gids)
            .await
            .unwrap();

        assert_eq!(
            result,
            FriendGidSyncResult {
                submitted_count: 2,
                added_count: 2,
                known_friend_gid_count: 3,
            }
        );
        let requests = request_receiver.await.unwrap();
        let request = &requests[0];
        assert!(request.starts_with("POST /api/friend-known-gids/batch-add HTTP/1.1"));
        assert!(request.to_ascii_lowercase().contains("x-account-id: 7"));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("x-admin-token: synthetic-token")
        );
        assert!(request.contains(r#"{"gids":["10001","10002"]}"#));
        assert!(!request.contains("nickname"));
        assert!(!request.contains("openId"));
    }

    #[tokio::test]
    async fn friend_sync_rejects_invalid_gids_before_connecting() {
        let result = ServerClient::new()
            .unwrap()
            .batch_add_friend_gids(
                "http://127.0.0.1:9",
                "token",
                "7",
                &["not-a-gid".to_owned()],
            )
            .await;

        assert!(result.unwrap_err().contains("GID"));
    }

    #[tokio::test]
    async fn friend_cleanup_removes_the_current_gid_from_the_selected_account() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"knownFriendGids":[10001,10003]},"removedCount":1}"#,
        ])
        .await;
        let gids = vec!["10002".to_owned()];

        let result = ServerClient::new()
            .unwrap()
            .batch_remove_friend_gids(&server_url, "synthetic-token", "7", &gids)
            .await
            .unwrap();

        assert_eq!(
            result,
            FriendGidCleanupResult {
                removed_count: 1,
                known_friend_gid_count: 2,
            }
        );
        let requests = request_receiver.await.unwrap();
        let request = &requests[0];
        assert!(request.starts_with("POST /api/friend-known-gids/batch-remove HTTP/1.1"));
        assert!(request.to_ascii_lowercase().contains("x-account-id: 7"));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("x-admin-token: synthetic-token")
        );
        assert!(request.contains(r#"{"gids":["10002"]}"#));
    }

    #[tokio::test]
    async fn lists_only_owned_wechat_accounts_sorted_by_id() {
        let (server_url, _request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"farmer","role":"user"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"15","name":"微信二号","username":"farmer","platform":"wx","nick":"二号昵称","gid":2002,"openId":"wx-open-2","running":false},{"id":"3","name":"QQ主号","username":"farmer","platform":"qq","uin":"100001","running":true},{"id":"9","name":"别人微信","username":"alice","platform":"wx","gid":2003,"running":true},{"id":"7","name":"微信一号","username":"farmer","platform":"WX","nick":"一号昵称","gid":2001,"openId":"wx-open-1","avatar":"https://example.com/wx1.png","running":true}]}}"#,
        ])
        .await;

        let accounts = ServerClient::new()
            .unwrap()
            .list_platform_accounts(&server_url, "synthetic-token", "wx")
            .await
            .unwrap();

        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].account_id, "7");
        assert_eq!(accounts[0].platform, "wx");
        assert_eq!(accounts[0].qq_number, "");
        assert_eq!(accounts[0].gid, "2001");
        assert_eq!(accounts[0].open_id, "wx-open-1");
        assert_eq!(accounts[0].avatar_url, "https://example.com/wx1.png");
        assert!(accounts[0].running);
        assert_eq!(accounts[1].account_id, "15");
    }

    #[tokio::test]
    async fn sync_wechat_updates_existing_account_without_qq_fields() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"12","name":"微信小号原名","username":"admin","platform":"wx","gid":3001,"openId":"wx-open-12","running":false}]}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"12","name":"微信小号原名","username":"admin","platform":"wx","nick":"微信昵称","gid":3001,"openId":"wx-open-12","avatar":"https://example.com/wx12.png","running":false}]}}"#,
            r#"{"ok":true}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"12","name":"微信小号原名","username":"admin","platform":"wx","nick":"微信昵称","gid":3001,"openId":"wx-open-12","avatar":"https://example.com/wx12.png","running":true}]}}"#,
        ])
        .await;

        let profile = ServerClient::new()
            .unwrap()
            .sync_wechat_code(
                &server_url,
                "synthetic-token",
                WeChatSyncInput {
                    account_id: Some("12"),
                    account_name: "新填写的备注不该覆盖原名",
                    code: "syntheticwxcode0123456789abcdef",
                    captured_gid: Some("3001"),
                    captured_open_id: Some("wx-open-12"),
                    captured_nickname: Some("微信昵称"),
                    captured_avatar_url: Some("https://example.com/wx12.png"),
                    expected_gid: Some("3001"),
                    expected_open_id: Some("wx-open-12"),
                },
            )
            .await
            .unwrap();

        assert_eq!(profile.account_id, "12");
        assert_eq!(profile.account_name, "微信小号原名");
        assert_eq!(profile.platform, "wx");
        assert!(profile.running);
        let requests = request_receiver.await.unwrap();
        let post = &requests[2];
        assert!(post.starts_with("POST /api/accounts HTTP/1.1"));
        assert!(post.contains("\"id\":\"12\""));
        assert!(post.contains("\"name\":\"微信小号原名\""));
        assert!(post.contains("\"platform\":\"wx\""));
        assert!(post.contains("\"loginType\":\"manual\""));
        assert!(post.contains("\"uin\":\"GID 3001\""));
        assert!(post.contains("\"nick\":\"微信昵称\""));
        assert!(!post.contains("\"qq\""));
        assert!(requests[3].starts_with("POST /api/accounts/12/start HTTP/1.1"));
    }

    #[tokio::test]
    async fn sync_wechat_rejects_mismatched_gid_or_open_id() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"12","name":"微信账号","username":"admin","platform":"wx","gid":3001,"openId":"wx-open-12","running":false}]}}"#,
        ])
        .await;

        let gid_error = ServerClient::new()
            .unwrap()
            .sync_wechat_code(
                &server_url,
                "synthetic-token",
                WeChatSyncInput {
                    account_id: Some("12"),
                    account_name: "",
                    code: "syntheticwxcode0123456789abcdef",
                    captured_gid: Some("9999"),
                    captured_open_id: Some("wx-open-12"),
                    captured_nickname: None,
                    captured_avatar_url: None,
                    expected_gid: None,
                    expected_open_id: None,
                },
            )
            .await
            .unwrap_err();
        assert!(gid_error.contains("GID"));
        assert!(gid_error.contains("已拒绝写入 Code"));
        let requests = request_receiver.await.unwrap();
        assert!(
            requests
                .iter()
                .all(|req| !req.starts_with("POST /api/accounts HTTP/1.1"))
        );

        let (server_url2, request_receiver2) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"12","name":"微信账号","username":"admin","platform":"wx","gid":3001,"openId":"wx-open-12","running":false}]}}"#,
        ])
        .await;

        let openid_error = ServerClient::new()
            .unwrap()
            .sync_wechat_code(
                &server_url2,
                "synthetic-token",
                WeChatSyncInput {
                    account_id: Some("12"),
                    account_name: "",
                    code: "syntheticwxcode0123456789abcdef",
                    captured_gid: Some("3001"),
                    captured_open_id: Some("wx-open-other"),
                    captured_nickname: None,
                    captured_avatar_url: None,
                    expected_gid: None,
                    expected_open_id: None,
                },
            )
            .await
            .unwrap_err();
        assert!(openid_error.contains("OpenID"));
        assert!(openid_error.contains("已拒绝写入 Code"));
        let requests2 = request_receiver2.await.unwrap();
        assert!(
            requests2
                .iter()
                .all(|req| !req.starts_with("POST /api/accounts HTTP/1.1"))
        );
    }

    #[tokio::test]
    async fn sync_wechat_reuses_existing_account_matching_captured_gid_or_open_id() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"5","name":"别人的微信","username":"alice","platform":"wx","gid":4001,"openId":"wx-open-4001","running":true},{"id":"9","name":"旧微信主号","username":"admin","platform":"wx","gid":4001,"openId":"wx-open-4001","running":true}]}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"5","name":"别人的微信","username":"alice","platform":"wx","gid":4001,"openId":"wx-open-4001","running":true},{"id":"9","name":"旧微信主号","username":"admin","platform":"wx","gid":4001,"openId":"wx-open-4001","running":true}]}}"#,
            r#"{"ok":true}"#,
        ])
        .await;

        let profile = ServerClient::new()
            .unwrap()
            .sync_wechat_code(
                &server_url,
                "synthetic-token",
                WeChatSyncInput {
                    account_id: None,
                    account_name: "新填备注",
                    code: "syntheticwxcode0123456789abcdef",
                    captured_gid: Some("4001"),
                    captured_open_id: Some("wx-open-4001"),
                    captured_nickname: Some("新昵称"),
                    captured_avatar_url: None,
                    expected_gid: None,
                    expected_open_id: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(profile.account_id, "9");
        assert_eq!(profile.account_name, "旧微信主号");
        let requests = request_receiver.await.unwrap();
        assert!(requests[2].contains("\"id\":\"9\""));
        assert!(requests[3].starts_with("POST /api/accounts/9/start HTTP/1.1"));
    }

    #[tokio::test]
    async fn sync_wechat_creates_new_account_and_starts_it() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"3","name":"绿意农夫","username":"admin","platform":"qq","uin":"100001","running":true}]}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"3","name":"绿意农夫","username":"admin","platform":"qq","uin":"100001","running":true},{"id":"10","name":"绿意农夫 (5001)","username":"admin","platform":"wx","nick":"绿意农夫","gid":5001,"openId":"wx-open-5001","avatar":"https://example.com/wx5001.png","running":true}]}}"#,
            r#"{"ok":true}"#,
        ])
        .await;

        let profile = ServerClient::new()
            .unwrap()
            .sync_wechat_code(
                &server_url,
                "synthetic-token",
                WeChatSyncInput {
                    account_id: None,
                    account_name: "",
                    code: "syntheticwxcode0123456789abcdef",
                    captured_gid: Some("5001"),
                    captured_open_id: Some("wx-open-5001"),
                    captured_nickname: Some("绿意农夫"),
                    captured_avatar_url: Some("https://example.com/wx5001.png"),
                    expected_gid: None,
                    expected_open_id: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(profile.account_id, "10");
        assert_eq!(profile.account_name, "绿意农夫 (5001)");
        assert_eq!(profile.platform, "wx");
        let requests = request_receiver.await.unwrap();
        let post = &requests[2];
        assert!(!post.contains("\"id\":"));
        assert!(post.contains("\"name\":\"绿意农夫 (5001)\""));
        assert!(post.contains("\"platform\":\"wx\""));
        assert!(post.contains("\"uin\":\"GID 5001\""));
        assert!(!post.contains("\"qq\""));
        assert!(requests[3].starts_with("POST /api/accounts/10/start HTTP/1.1"));
    }

    #[tokio::test]
    async fn sync_wechat_omits_uin_when_captured_gid_is_missing() {
        let (server_url, request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"12","name":"微信小号","username":"admin","platform":"wx","uin":"GID 3001","running":true}]}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"12","name":"微信小号","username":"admin","platform":"wx","uin":"GID 3001","running":true}]}}"#,
            r#"{"ok":true}"#,
        ])
        .await;

        let profile = ServerClient::new()
            .unwrap()
            .sync_wechat_code(
                &server_url,
                "synthetic-token",
                WeChatSyncInput {
                    account_id: Some("12"),
                    account_name: "微信小号",
                    code: "syntheticwxcode0123456789abcdef",
                    captured_gid: None,
                    captured_open_id: None,
                    captured_nickname: None,
                    captured_avatar_url: None,
                    expected_gid: None,
                    expected_open_id: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(profile.gid, "3001");
        let requests = request_receiver.await.unwrap();
        let post = &requests[2];
        assert!(!post.contains("\"uin\""));
        assert!(!post.contains("\"qq\""));
    }

    #[tokio::test]
    async fn parses_wechat_gid_from_uin_label_when_server_omits_gid_field() {
        let (server_url, _request_receiver) = serve_http_responses(vec![
            r#"{"ok":true,"data":{"username":"admin","role":"admin"}}"#,
            r#"{"ok":true,"data":{"accounts":[{"id":"21","name":"小兔和鹿","username":"admin","platform":"wx","uin":"GID 6001","running":true}]}}"#,
        ])
        .await;

        let accounts = ServerClient::new()
            .unwrap()
            .list_platform_accounts(&server_url, "synthetic-token", "wx")
            .await
            .unwrap();

        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_id, "21");
        assert_eq!(accounts[0].gid, "6001");
        assert_eq!(accounts[0].qq_number, "");
    }

    struct MockServerState {
        bodies: VecDeque<&'static str>,
        requests: Vec<String>,
        sender: Option<oneshot::Sender<Vec<String>>>,
    }

    async fn read_http_request(
        socket: &mut tokio::net::TcpStream,
        pending: &mut Vec<u8>,
    ) -> Option<String> {
        tokio::time::timeout(Duration::from_secs(5), async {
            let mut buffer = [0_u8; 1024];
            let expected_length = loop {
                if let Some(length) = total_request_length(pending)
                    && pending.len() >= length
                {
                    break length;
                }
                let read = socket.read(&mut buffer).await.ok()?;
                if read == 0 {
                    return None;
                }
                pending.extend_from_slice(&buffer[..read]);
            };
            let bytes: Vec<u8> = pending.drain(..expected_length).collect();
            let request = String::from_utf8(bytes).ok()?;
            request
                .lines()
                .next()
                .is_some_and(|line| line.contains(" /api/"))
                .then_some(request)
        })
        .await
        .ok()
        .flatten()
    }

    async fn serve_http_responses(
        bodies: Vec<&'static str>,
    ) -> (String, oneshot::Receiver<Vec<String>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (request_sender, request_receiver) = oneshot::channel();
        let state = Arc::new(Mutex::new(MockServerState {
            bodies: VecDeque::from(bodies),
            requests: Vec::new(),
            sender: Some(request_sender),
        }));
        let done = CancellationToken::new();

        tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    _ = done.cancelled() => break,
                    accepted = listener.accept() => accepted,
                };
                let Ok((mut socket, _)) = accepted else {
                    break;
                };
                let state = Arc::clone(&state);
                let done = done.clone();
                tokio::spawn(async move {
                    let mut pending = Vec::new();
                    while let Some(request) = read_http_request(&mut socket, &mut pending).await {
                        let (body, completed) = {
                            let mut guard = state
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            let Some(body) = guard.bodies.pop_front() else {
                                return;
                            };
                            guard.requests.push(request);
                            let completed = if guard.bodies.is_empty() {
                                guard
                                    .sender
                                    .take()
                                    .map(|sender| (sender, std::mem::take(&mut guard.requests)))
                            } else {
                                None
                            };
                            (body, completed)
                        };
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        if socket.write_all(response.as_bytes()).await.is_err() {
                            break;
                        }
                        if socket.flush().await.is_err() {
                            break;
                        }
                        if let Some((sender, requests)) = completed {
                            let _ = sender.send(requests);
                        }
                    }
                    if state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .bodies
                        .is_empty()
                    {
                        done.cancel();
                    }
                });
            }
        });
        (format!("http://127.0.0.1:{port}"), request_receiver)
    }

    fn total_request_length(bytes: &[u8]) -> Option<usize> {
        let header_end = bytes.windows(4).position(|window| window == b"\r\n\r\n")? + 4;
        let headers = std::str::from_utf8(&bytes[..header_end]).ok()?;
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())?
            })
            .unwrap_or(0);
        Some(header_end + content_length)
    }
}
