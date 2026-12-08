use super::windows_pac::WindowsProxy;
use crate::platform::{run_powershell, utf8_base64};
use serde_json::Value;
use std::{fs, io::ErrorKind, path::PathBuf};

pub struct SystemProxyManager {
    backup_path: PathBuf,
    managed: WindowsProxy,
}

impl SystemProxyManager {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            backup_path: data_dir.join("system-proxy-backup.json"),
            managed: WindowsProxy::new(data_dir.join("system-pac-backup.json")),
        }
    }

    pub fn enable(&self, port: u16) -> Result<(), String> {
        self.managed.enable(port)
    }

    pub fn enable_system_proxy(&self, port: u16) -> Result<(), String> {
        self.managed.enable_system_proxy(port)
    }

    pub fn recover_stale(
        &self,
        load_port: impl FnOnce() -> Result<u16, String>,
    ) -> Result<(), String> {
        let managed_result = self.managed.restore();
        let legacy_result = self.restore_legacy(load_port);
        managed_result.and(legacy_result)
    }

    pub fn restore_legacy(
        &self,
        load_port: impl FnOnce() -> Result<u16, String>,
    ) -> Result<(), String> {
        let content = match fs::read_to_string(&self.backup_path) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("读取旧版系统代理备份失败: {error}")),
        };
        let snapshot: Value =
            serde_json::from_str(&content).map_err(|error| format!("代理备份格式无效: {error}"))?;
        for (name, valid_value) in [
            (
                "ProxyEnable",
                snapshot["ProxyEnable"]["value"]
                    .as_u64()
                    .is_some_and(|n| n <= 1),
            ),
            ("ProxyServer", snapshot["ProxyServer"]["value"].is_string()),
        ] {
            match snapshot[name]["exists"].as_bool() {
                Some(false) => {}
                Some(true) if valid_value => {}
                _ => return Err(format!("代理备份中的 {name} 无效")),
            }
        }
        let port = load_port()?;
        run_powershell(&restore_legacy_script(&snapshot, port, REFRESH_WININET))
            .map_err(|error| format!("恢复旧版系统代理失败，备份已保留: {error}"))?;
        fs::remove_file(&self.backup_path).map_err(|error| format!("删除代理备份失败: {error}"))
    }
}

fn restore_legacy_script(snapshot: &Value, port: u16, refresh: &str) -> String {
    let encoded = utf8_base64(&snapshot.to_string());
    format!(
        r#"
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$current = Get-ItemProperty -LiteralPath $path
if ($current.ProxyEnable -ne 1 -or $current.ProxyServer -cne '127.0.0.1:{port}') {{ return }}

$json = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{encoded}'))
$backup = $json | ConvertFrom-Json
function Test-ProxyValue($snapshot, $name) {{
  $entry = $backup.$name
  $property = $snapshot.PSObject.Properties[$name]
  if ($entry.exists) {{ return $null -ne $property -and $property.Value -ceq $entry.value }}
  return $null -eq $property
}}

# 旧版助手只写入这两项。保留旁路列表、PAC 和自动检测设置。
$changed = $false
foreach ($name in @('ProxyServer', 'ProxyEnable')) {{
  if (Test-ProxyValue $current $name) {{ continue }}
  $entry = $backup.$name
  if ($entry.exists) {{
    $type = if ($name -eq 'ProxyEnable') {{ 'DWord' }} else {{ 'String' }}
    New-ItemProperty -LiteralPath $path -Name $name -PropertyType $type -Value $entry.value -Force | Out-Null
  }} else {{
    Remove-ItemProperty -LiteralPath $path -Name $name
  }}
  $changed = $true
}}
if ($changed) {{
  {refresh}
  $restored = Get-ItemProperty -LiteralPath $path
  if (-not (Test-ProxyValue $restored 'ProxyEnable') -or -not (Test-ProxyValue $restored 'ProxyServer')) {{
    throw '系统代理未恢复到备份中的状态'
  }}
}}
"#
    )
}

const REFRESH_WININET: &str = r#"
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class QqFarmWinInetRefresh {
  [DllImport("wininet.dll", SetLastError = true)]
  public static extern bool InternetSetOption(IntPtr hInternet, int option, IntPtr buffer, int length);
}
'@
[QqFarmWinInetRefresh]::InternetSetOption([IntPtr]::Zero, 39, [IntPtr]::Zero, 0) | Out-Null
[QqFarmWinInetRefresh]::InternetSetOption([IntPtr]::Zero, 37, [IntPtr]::Zero, 0) | Out-Null
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn without_legacy_backup_does_not_load_settings_or_consult_registry() {
        let root = std::env::temp_dir().join(format!(
            "farm-helper-no-proxy-backup-{}",
            std::process::id()
        ));
        let manager = SystemProxyManager::new(root);
        manager
            .restore_legacy(|| panic!("no legacy proxy to restore"))
            .unwrap();
    }

    #[test]
    fn legacy_cleanup_only_restores_the_assistants_active_proxy() {
        let backup = json!({
            "ProxyEnable": { "exists": true, "value": 0 },
            "ProxyServer": { "exists": false, "value": null },
            "AutoConfigURL": { "exists": true, "value": "https://old.example/pac" },
            "ProxyOverride": { "exists": true, "value": "<local>" }
        });
        for (enabled, server, expected) in [
            (1, "127.0.0.1:8899", json!({"ProxyEnable": 0})),
            (
                0,
                "127.0.0.1:8899",
                json!({"ProxyEnable": 0, "ProxyServer": "127.0.0.1:8899"}),
            ),
            (
                1,
                "127.0.0.1:7890",
                json!({"ProxyEnable": 1, "ProxyServer": "127.0.0.1:7890"}),
            ),
        ] {
            // The script only has access to an in-memory registry substitute.
            let script = format!(
                r#"
$values = [ordered]@{{ProxyEnable={enabled}; ProxyServer='{server}'; AutoConfigURL='https://new.example/pac'; ProxyOverride='new-bypass'}}
function Get-ItemProperty($LiteralPath) {{ return [pscustomobject]$values }}
function New-ItemProperty($LiteralPath, $Name, $PropertyType, $Value, [switch]$Force) {{ $values[$Name] = $Value }}
function Remove-ItemProperty($LiteralPath, $Name) {{ $values.Remove($Name) }}
& {{
{restore}
}}
$values | ConvertTo-Json -Compress
"#,
                restore = restore_legacy_script(&backup, 8899, "")
            );
            let actual: Value = serde_json::from_str(&run_powershell(&script).unwrap()).unwrap();
            let mut expected = expected;
            expected["AutoConfigURL"] = json!("https://new.example/pac");
            expected["ProxyOverride"] = json!("new-bypass");
            assert_eq!(actual, expected);
        }
    }
}
