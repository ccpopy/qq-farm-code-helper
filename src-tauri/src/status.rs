use crate::{proxy::CapturePlatform, server_sync::AccountProfile};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct StatusPayload {
    pub phase: &'static str,
    pub title: String,
    pub detail: String,
    pub code_available: bool,
    pub profile: Option<AccountProfile>,
    /// 本地代理会话是否运行；切换账号期间保持为 true。
    pub session_active: bool,
    /// 当前是否处于协议监听模式。
    pub protocol_mode: bool,
    /// 当前代理监听端口（仅会话运行期间有值）。
    pub proxy_port: Option<u16>,
    /// 当前正在等待进入农场的布防目标标识（QQ 号或 wx:<id> / wx:new）。
    pub armed_qq: Option<String>,
    /// 当前布防目标所属平台（"qq" / "wx"）。
    pub armed_platform: Option<&'static str>,
    /// 当前状态所属的目标标识，供前端把结果记到对应账号行。
    pub target_qq: Option<String>,
    /// 当前状态目标所属平台（"qq" / "wx"）。
    pub target_platform: Option<&'static str>,
    /// 协议会话的完整目录，独立于状态文案展示及复制。
    pub capture_directory: Option<String>,
}

impl StatusPayload {
    pub fn idle() -> Self {
        #[cfg(windows)]
        let (title, detail) = ("本地代理未启动", "客户端需主动连接本地代理。");
        #[cfg(target_os = "macos")]
        let (title, detail) = ("未接管网络", "启动代理，或选择账号开始同步。");
        Self::new("idle", title, detail, false)
    }

    pub fn new(
        phase: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        code_available: bool,
    ) -> Self {
        Self {
            phase,
            title: title.into(),
            detail: detail.into(),
            code_available,
            profile: None,
            session_active: false,
            protocol_mode: false,
            proxy_port: None,
            armed_qq: None,
            armed_platform: None,
            target_qq: None,
            target_platform: None,
            capture_directory: None,
        }
    }

    pub fn with_profile(mut self, profile: AccountProfile) -> Self {
        self.profile = Some(profile);
        self
    }

    pub fn with_target(mut self, target_key: impl Into<String>, platform: CapturePlatform) -> Self {
        self.target_qq = Some(target_key.into());
        self.target_platform = Some(platform.as_str());
        self
    }

    pub fn with_target_qq(self, qq: impl Into<String>) -> Self {
        self.with_target(qq, CapturePlatform::Qq)
    }

    pub fn with_capture_directory(mut self, directory: &Path) -> Self {
        self.capture_directory = Some(directory.to_string_lossy().into_owned());
        self
    }
}
