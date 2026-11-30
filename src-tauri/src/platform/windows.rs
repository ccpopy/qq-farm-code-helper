use super::LocalWeChatStatus;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct SnapshotHandle(HANDLE);

impl Drop for SnapshotHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub fn detect_local_wechat() -> LocalWeChatStatus {
    let Ok(raw_handle) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return LocalWeChatStatus::default();
    };
    if raw_handle == INVALID_HANDLE_VALUE || raw_handle.is_invalid() {
        return LocalWeChatStatus::default();
    }
    let handle = SnapshotHandle(raw_handle);

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut status = LocalWeChatStatus::default();

    unsafe {
        if Process32FirstW(handle.0, &mut entry).is_err() {
            return status;
        }
        loop {
            let len = entry
                .szExeFile
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            let lower = name.to_ascii_lowercase();
            match lower.as_str() {
                "weixin.exe" | "wechat.exe" => {
                    status.running = true;
                    status.process_name = name;
                }
                "wechatappex.exe" => {
                    status.running = true;
                    status.mini_program_running = true;
                    if status.process_name.is_empty() {
                        status.process_name = name;
                    }
                }
                _ => {}
            }
            if status.running
                && status.mini_program_running
                && !status.process_name.eq_ignore_ascii_case("wechatappex.exe")
            {
                break;
            }
            if Process32NextW(handle.0, &mut entry).is_err() {
                break;
            }
        }
    }
    status
}

pub fn run_powershell(script: &str) -> Result<String, String> {
    let encoded = encode_utf16_base64(&wrap_powershell_script(script));
    let mut command = Command::new(powershell_path());
    command.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-OutputFormat",
        "Text",
        "-EncodedCommand",
        &encoded,
    ]);
    command.creation_flags(CREATE_NO_WINDOW);

    let output = command
        .output()
        .map_err(|error| format!("无法启动 PowerShell: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("PowerShell 执行失败: {}", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim_start_matches('\u{feff}')
        .trim()
        .to_owned())
}

fn encode_utf16_base64(script: &str) -> String {
    let bytes = script
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    STANDARD.encode(bytes)
}

fn wrap_powershell_script(script: &str) -> String {
    format!(
        r#"
$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
try {{
  & {{
{script}
  }}
}} catch {{
  [Console]::Error.WriteLine($_.Exception.Message)
  exit 1
}}
"#
    )
}

fn powershell_path() -> String {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
    format!("{system_root}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe")
}
