#[cfg(windows)]
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{path::Path, process::Command};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{detect_local_wechat, run_powershell};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{detect_local_wechat, login_keychain_path, run_admin_script, run_command};

#[derive(Debug, Clone, Default, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalWeChatStatus {
    pub running: bool,
    pub mini_program_running: bool,
    pub process_name: String,
}

#[cfg(windows)]
pub fn utf8_base64(value: &str) -> String {
    STANDARD.encode(value.as_bytes())
}

pub fn open_directory(directory: &Path) -> Result<(), String> {
    directory_open_command(directory)?
        .spawn()
        .map_err(|error| format!("打开日志目录失败: {error}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn open_url(url: &str) -> Result<(), String> {
    let validated = validate_release_url(url)?;
    Command::new("/usr/bin/open")
        .arg(validated.as_str())
        .spawn()
        .map_err(|error| format!("打开下载页失败: {error}"))?;
    Ok(())
}

#[cfg(any(test, target_os = "macos"))]
fn validate_release_url(url: &str) -> Result<url::Url, String> {
    let parsed = url::Url::parse(url.trim()).map_err(|_| "更新页面地址无效".to_owned())?;
    let path = parsed.path();
    let valid_repo =
        path == "/ccpopy/qq-farm-code-helper" || path.starts_with("/ccpopy/qq-farm-code-helper/");
    if parsed.scheme() != "https" || parsed.host_str() != Some("github.com") || !valid_repo {
        return Err("拒绝打开非本项目的发布页面".to_owned());
    }
    Ok(parsed)
}

fn directory_open_command(directory: &Path) -> Result<Command, String> {
    if !directory.is_dir() {
        return Err("日志目录不存在或已被移动，请重新开始监听".to_owned());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
        let mut command = Command::new(Path::new(&system_root).join("explorer.exe"));
        command.arg(directory);
        command.creation_flags(0x0800_0000);
        Ok(command)
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("/usr/bin/open");
        command.arg(directory);
        Ok(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_with_spaces_and_unicode_is_passed_as_one_literal_argument() {
        let root =
            std::env::temp_dir().join(format!("qq-farm-directory-test-{}", std::process::id()));
        let directory = root.join("中文目录 & Farmer's logs");
        std::fs::create_dir_all(&directory).unwrap();
        let command = directory_open_command(&directory).unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![directory.as_os_str()]
        );
        #[cfg(windows)]
        assert!(Path::new(command.get_program()).ends_with("explorer.exe"));
        #[cfg(target_os = "macos")]
        assert_eq!(command.get_program(), std::ffi::OsStr::new("/usr/bin/open"));
        std::fs::remove_dir(&directory).unwrap();
        std::fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn opening_a_missing_directory_reports_an_error() {
        let directory =
            std::env::temp_dir().join(format!("qq-farm-missing-directory-{}", std::process::id()));
        assert!(directory_open_command(&directory).is_err());
    }

    #[test]
    fn accepts_only_project_github_release_urls() {
        assert!(
            validate_release_url(
                "https://github.com/ccpopy/qq-farm-code-helper/releases/tag/v0.2.9"
            )
            .is_ok()
        );
        assert!(
            validate_release_url("https://github.com/ccpopy/qq-farm-code-helper-evil/releases")
                .is_err()
        );
        assert!(
            validate_release_url("http://github.com/ccpopy/qq-farm-code-helper/releases").is_err()
        );
        assert!(validate_release_url("file:///Applications/Calculator.app").is_err());
    }
}
