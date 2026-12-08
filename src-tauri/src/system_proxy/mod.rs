use std::{fs, path::Path};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::SystemProxyManager;
#[cfg(windows)]
mod windows_pac;
#[cfg(windows)]
pub(crate) use windows_pac::{PAC_PATH, pac_script};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::SystemProxyManager;

pub(super) fn write_json_atomic(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    let temporary = path.with_extension("json.tmp");
    let content =
        serde_json::to_vec_pretty(value).map_err(|error| format!("序列化代理备份失败: {error}"))?;
    fs::write(&temporary, content).map_err(|error| format!("写入代理备份失败: {error}"))?;
    fs::rename(&temporary, path).map_err(|error| format!("保存代理备份失败: {error}"))?;
    Ok(())
}
