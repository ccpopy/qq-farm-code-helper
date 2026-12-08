use super::write_json_atomic;
use crate::certificates::TARGET_HOST;
use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, path::PathBuf};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Networking::{
            WinHttp::{
                ERROR_WINHTTP_AUTODETECTION_FAILED, WINHTTP_AUTO_DETECT_TYPE_DHCP,
                WINHTTP_AUTO_DETECT_TYPE_DNS_A, WinHttpDetectAutoProxyConfigUrl,
            },
            WinInet::{
                INTERNET_OPTION_PER_CONNECTION_OPTION, INTERNET_OPTION_REFRESH,
                INTERNET_OPTION_SETTINGS_CHANGED, INTERNET_PER_CONN,
                INTERNET_PER_CONN_AUTOCONFIG_URL, INTERNET_PER_CONN_FLAGS,
                INTERNET_PER_CONN_FLAGS_UI, INTERNET_PER_CONN_OPTION_LISTW,
                INTERNET_PER_CONN_OPTIONW, INTERNET_PER_CONN_OPTIONW_0,
                INTERNET_PER_CONN_PROXY_BYPASS, INTERNET_PER_CONN_PROXY_SERVER,
                InternetQueryOptionW, InternetSetOptionW, PROXY_TYPE_AUTO_DETECT,
                PROXY_TYPE_AUTO_PROXY_URL, PROXY_TYPE_PROXY,
            },
        },
    },
    core::{HRESULT, PWSTR, w},
};

mod registry;

pub(crate) const PAC_PATH: &str = "/qq-farm-helper.pac";

pub(crate) fn pac_script(port: u16) -> String {
    format!(
        r#"function FindProxyForURL(url, host) {{
    return host.toLowerCase() === "{TARGET_HOST}" ? "PROXY 127.0.0.1:{port}" : "DIRECT";
}}
"#
    )
}

pub(super) struct WindowsProxy {
    backup_path: PathBuf,
}

impl WindowsProxy {
    pub(super) fn new(backup_path: PathBuf) -> Self {
        Self { backup_path }
    }

    pub(super) fn enable(&self, port: u16) -> Result<(), String> {
        self.restore()?;
        let previous = ConnectionOptions::read()?;
        if previous.flags & (PROXY_TYPE_PROXY | PROXY_TYPE_AUTO_PROXY_URL) != 0 {
            return Err(
                "Windows 已配置手动代理或代理脚本。关闭该代理后可启动内置 PAC。".to_owned(),
            );
        }
        if previous.flags & PROXY_TYPE_AUTO_DETECT != 0 && has_discovered_proxy()? {
            return Err("当前网络自动发现了代理脚本。请在直连网络上使用内置 PAC。".to_owned());
        }
        let backup = ProxyBackup::new(previous, port)?;
        let next = ConnectionOptions {
            flags: backup.previous.flags | PROXY_TYPE_AUTO_PROXY_URL,
            pac_url: backup.url(),
            proxy_server: backup.previous.proxy_server.clone(),
            proxy_bypass: backup.previous.proxy_bypass.clone(),
        };
        write_json_atomic(&self.backup_path, &backup)?;
        next.apply(false)
            .map_err(|error| format!("启用农场 PAC 失败（{error}）"))
    }

    pub(super) fn enable_system_proxy(&self, port: u16) -> Result<(), String> {
        let current = ConnectionOptions::read()?;
        let automatic = self.load_backup()?;
        let mut backup = match automatic {
            Some(mut backup) if backup.port == port && current.pac_url == backup.url() => {
                // PAC 会话只拥有脚本设置，其他字段可能已被用户更新。
                backup.previous = backup.restore_pac_options(current);
                backup
            }
            Some(_) => {
                self.restore()?;
                ProxyBackup::new(ConnectionOptions::read()?, port)?
            }
            None => ProxyBackup::new(current, port)?,
        };
        backup.system_proxy = true;
        let next = ConnectionOptions {
            flags: (backup.previous.flags | PROXY_TYPE_PROXY)
                & !(PROXY_TYPE_AUTO_PROXY_URL | PROXY_TYPE_AUTO_DETECT),
            pac_url: String::new(),
            proxy_server: Some(backup.server()),
            proxy_bypass: backup.previous.proxy_bypass.clone(),
        };
        write_json_atomic(&self.backup_path, &backup)?;
        next.apply(true)
            .map_err(|error| format!("启用 Windows 系统代理失败（{error}）"))
    }

    fn load_backup(&self) -> Result<Option<ProxyBackup>, String> {
        let content = match fs::read(&self.backup_path) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("读取代理备份失败（{error}）")),
        };
        serde_json::from_slice(&content)
            .map(Some)
            .map_err(|error| format!("代理备份格式无效（{error}）"))
    }

    pub(super) fn restore(&self) -> Result<(), String> {
        let Some(backup) = self.load_backup()? else {
            return Ok(());
        };
        if let Some((restored, write_server)) = backup.restore_options(ConnectionOptions::read()?) {
            restored
                .apply(write_server)
                .map_err(|error| format!("恢复系统代理失败，备份已保留（{error}）"))?;
        }
        fs::remove_file(&self.backup_path).map_err(|error| format!("删除代理备份失败（{error}）"))
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ConnectionOptions {
    flags: u32,
    pac_url: String,
    #[serde(default)]
    proxy_server: Option<String>,
    #[serde(default)]
    proxy_bypass: Option<String>,
}

impl ConnectionOptions {
    fn read() -> Result<Self, String> {
        let mut options = [
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN(INTERNET_PER_CONN_FLAGS_UI),
                ..Default::default()
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_AUTOCONFIG_URL,
                ..Default::default()
            },
        ];
        let mut list = connection_list(&mut options);
        let mut size = list.dwSize;
        let result = unsafe {
            InternetQueryOptionW(
                None,
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                Some((&raw mut list).cast()),
                &mut size,
            )
        };
        let pac_url = take_native_string(unsafe { options[1].Value.pszValue });
        result.map_err(|error| format!("读取 Windows 代理配置失败（{error}）"))?;
        Ok(Self {
            flags: unsafe { options[0].Value.dwValue },
            pac_url: pac_url.map_err(|error| format!("读取 Windows PAC 地址失败（{error}）"))?,
            // WinINet 查询只返回生效的手动代理。禁用时仍需备份保存的地址和绕过列表。
            proxy_server: registry::read_text(w!("ProxyServer"))?,
            proxy_bypass: registry::read_text(w!("ProxyOverride"))?,
        })
    }

    fn apply(&self, write_server: bool) -> Result<(), String> {
        let mut url: Vec<_> = self.pac_url.encode_utf16().chain([0]).collect();
        let mut server: Vec<_> = self
            .proxy_server
            .as_deref()
            .unwrap_or("")
            .encode_utf16()
            .chain([0])
            .collect();
        let mut bypass: Vec<_> = self
            .proxy_bypass
            .as_deref()
            .unwrap_or("")
            .encode_utf16()
            .chain([0])
            .collect();
        let mut options = [
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_PROXY_SERVER,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    pszValue: PWSTR(server.as_mut_ptr()),
                },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_PROXY_BYPASS,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    pszValue: PWSTR(bypass.as_mut_ptr()),
                },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_AUTOCONFIG_URL,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    pszValue: PWSTR(url.as_mut_ptr()),
                },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_FLAGS,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    dwValue: self.flags,
                },
            },
        ];
        let list = connection_list(if write_server {
            &mut options
        } else {
            &mut options[2..]
        });
        unsafe {
            InternetSetOptionW(
                None,
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                Some((&raw const list).cast()),
                list.dwSize,
            )
        }
        .map_err(|error| format!("写入 Windows 代理配置失败（{error}）"))?;
        if write_server {
            registry::write_text(w!("ProxyServer"), self.proxy_server.as_deref())?;
            registry::write_text(w!("ProxyOverride"), self.proxy_bypass.as_deref())?;
        }
        unsafe {
            InternetSetOptionW(None, INTERNET_OPTION_SETTINGS_CHANGED, None, 0)
                .and_then(|()| InternetSetOptionW(None, INTERNET_OPTION_REFRESH, None, 0))
        }
        .map_err(|error| format!("刷新 Windows 代理配置失败（{error}）"))?;
        let actual = Self::read()?;
        if actual.flags != self.flags
            || actual.pac_url != self.pac_url
            || (write_server
                && (actual.proxy_server != self.proxy_server
                    || actual.proxy_bypass != self.proxy_bypass))
        {
            return Err("Windows 代理配置与预期不一致".to_owned());
        }
        Ok(())
    }
}

fn take_native_string(value: PWSTR) -> Result<String, std::string::FromUtf16Error> {
    if value.is_null() {
        return Ok(String::new());
    }
    let result = unsafe { value.to_string() };
    let _ = unsafe { GlobalFree(Some(HGLOBAL(value.0.cast()))) };
    result
}

fn connection_list(options: &mut [INTERNET_PER_CONN_OPTIONW]) -> INTERNET_PER_CONN_OPTION_LISTW {
    INTERNET_PER_CONN_OPTION_LISTW {
        dwSize: size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        dwOptionCount: options.len() as u32,
        pOptions: options.as_mut_ptr(),
        ..Default::default()
    }
}

fn has_discovered_proxy() -> Result<bool, String> {
    let mut url = PWSTR::null();
    match unsafe {
        WinHttpDetectAutoProxyConfigUrl(
            WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A,
            &mut url,
        )
    } {
        Ok(()) => {
            let _ = unsafe { GlobalFree(Some(HGLOBAL(url.0.cast()))) };
            Ok(true)
        }
        Err(error) if error.code() == HRESULT::from_win32(ERROR_WINHTTP_AUTODETECTION_FAILED) => {
            Ok(false)
        }
        Err(error) => Err(format!("检查 Windows 自动发现代理失败: {error}")),
    }
}

#[derive(Serialize, Deserialize)]
struct ProxyBackup {
    previous: ConnectionOptions,
    port: u16,
    id: u64,
    #[serde(default)]
    system_proxy: bool,
}

impl ProxyBackup {
    fn new(previous: ConnectionOptions, port: u16) -> Result<Self, String> {
        let mut id = [0_u8; 8];
        getrandom::fill(&mut id).map_err(|error| format!("生成代理会话标识失败（{error}）"))?;
        Ok(Self {
            previous,
            port,
            id: u64::from_ne_bytes(id),
            system_proxy: false,
        })
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}{PAC_PATH}?{:016x}", self.port, self.id)
    }

    fn server(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn restore_pac_options(&self, mut current: ConnectionOptions) -> ConnectionOptions {
        current.flags = (current.flags & !PROXY_TYPE_AUTO_PROXY_URL)
            | (self.previous.flags & PROXY_TYPE_AUTO_PROXY_URL);
        current.pac_url.clone_from(&self.previous.pac_url);
        current
    }

    fn restore_options(&self, mut current: ConnectionOptions) -> Option<(ConnectionOptions, bool)> {
        let owns_pac = current.pac_url == self.url();
        let owns_system_proxy =
            self.system_proxy && current.proxy_server.as_deref() == Some(self.server().as_str());
        if !owns_pac && !owns_system_proxy {
            return None;
        }
        if owns_pac || (owns_system_proxy && current.pac_url.is_empty()) {
            current = self.restore_pac_options(current);
        }
        if owns_system_proxy {
            current.proxy_server.clone_from(&self.previous.proxy_server);
            if current.flags & PROXY_TYPE_PROXY != 0 {
                current.flags =
                    (current.flags & !PROXY_TYPE_PROXY) | (self.previous.flags & PROXY_TYPE_PROXY);
            }
            current.flags |= self.previous.flags & PROXY_TYPE_AUTO_DETECT;
        }
        Some((current, owns_system_proxy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Networking::WinInet::PROXY_TYPE_DIRECT;

    fn options(flags: u32, pac_url: &str, proxy_server: &str) -> ConnectionOptions {
        ConnectionOptions {
            flags,
            pac_url: pac_url.to_owned(),
            proxy_server: (!proxy_server.is_empty()).then(|| proxy_server.to_owned()),
            proxy_bypass: Some("<local>".to_owned()),
        }
    }

    #[test]
    fn restores_a_backup_from_the_pac_trial_without_touching_the_proxy_server() {
        let backup: ProxyBackup = serde_json::from_str(
            r#"{"previous":{"flags":1,"pac_url":"http://example.test/disabled.pac"},"port":8899,"id":42}"#,
        )
        .unwrap();
        assert_eq!(
            backup.restore_options(options(
                PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_DETECT | PROXY_TYPE_AUTO_PROXY_URL,
                &backup.url(),
                "custom-proxy.test:8000",
            )),
            Some((
                options(
                    PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_DETECT,
                    "http://example.test/disabled.pac",
                    "custom-proxy.test:8000",
                ),
                false,
            ))
        );
    }

    #[test]
    fn restore_leaves_a_replacement_pac_owned_by_another_application() {
        let backup = ProxyBackup::new(options(PROXY_TYPE_DIRECT, "", ""), 8899).unwrap();
        assert_eq!(
            backup.restore_options(options(
                PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_PROXY_URL,
                "http://127.0.0.1:8899/other.pac",
                "",
            )),
            None
        );
    }

    #[test]
    fn system_proxy_restores_the_previous_address_script_and_auto_detection() {
        let mut backup = ProxyBackup::new(
            options(
                PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_PROXY_URL | PROXY_TYPE_AUTO_DETECT,
                "http://example.test/original.pac",
                "custom-proxy.test:8000",
            ),
            8899,
        )
        .unwrap();
        backup.system_proxy = true;
        assert_eq!(
            backup.restore_options(options(
                PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY,
                "",
                &backup.server()
            )),
            Some((backup.previous, true))
        );
    }

    #[test]
    fn manual_proxy_recovery_leaves_a_new_proxy_and_script_owned_by_another_application() {
        let mut backup = ProxyBackup::new(options(PROXY_TYPE_DIRECT, "", ""), 8899).unwrap();
        backup.system_proxy = true;
        assert_eq!(
            backup.restore_options(options(
                PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY | PROXY_TYPE_AUTO_PROXY_URL,
                "http://example.test/replaced.pac",
                "127.0.0.1:7890",
            )),
            None
        );
    }
}
