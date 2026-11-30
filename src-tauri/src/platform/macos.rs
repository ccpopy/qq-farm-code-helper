use super::LocalWeChatStatus;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    path::PathBuf,
    process::{Command, Output, Stdio},
};

pub fn detect_local_wechat() -> LocalWeChatStatus {
    let wechat = pgrep_exact("WeChat");
    let mini_program = pgrep_exact("WeChatAppEx");
    let process_name = if wechat {
        "WeChat".to_owned()
    } else if mini_program {
        "WeChatAppEx".to_owned()
    } else {
        String::new()
    };
    LocalWeChatStatus {
        running: wechat || mini_program,
        mini_program_running: mini_program,
        process_name,
    }
}

fn pgrep_exact(name: &str) -> bool {
    Command::new("/usr/bin/pgrep")
        .args(["-x", name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn login_keychain_path() -> PathBuf {
    dirs_login_keychain().unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
            .join("Library/Keychains/login.keychain-db")
    })
}

fn dirs_login_keychain() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Keychains/login.keychain-db"))
}

pub fn run_admin_script(script: &str) -> Result<String, String> {
    let encoded = STANDARD.encode(script.as_bytes());
    let apple = format!(
        "do shell script \"echo {encoded} | base64 -D | /bin/bash --noprofile --norc\" with administrator privileges"
    );
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", &apple])
        .output()
        .map_err(|error| format!("无法请求系统授权: {error}"))?;
    if !output.status.success() {
        let message = command_failure_message("osascript", &output);
        if message.contains("User canceled") || message.contains("(-128)") {
            return Err("已取消系统授权，未能修改网络或证书".to_owned());
        }
        return Err(message);
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub fn run_command(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("无法启动 {program}: {error}"))?;
    if !output.status.success() {
        return Err(command_failure_message(program, &output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn command_failure_message(program: &str, output: &Output) -> String {
    combine_command_output(
        program,
        &output.status.to_string(),
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

fn combine_command_output(program: &str, status: &str, stdout: &str, stderr: &str) -> String {
    let stderr = stderr.trim();
    let stdout = stdout.trim();
    match (stderr.is_empty(), stdout.is_empty()) {
        (false, false) => format!("{stderr}\n{stdout}"),
        (false, true) => stderr.to_owned(),
        (true, false) => stdout.to_owned(),
        (true, true) => format!("{program} 执行失败: {status}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_real_command_output_over_empty_streams() {
        assert_eq!(
            combine_command_output(
                "/bin/bash",
                "exit status: 1",
                "You need administrator privileges",
                "/Users/demo/.bash_profile: line 12: java13: command not found"
            ),
            "/Users/demo/.bash_profile: line 12: java13: command not found\nYou need administrator privileges"
        );
        assert_eq!(
            combine_command_output("/usr/sbin/networksetup", "exit status: 1", "", ""),
            "/usr/sbin/networksetup 执行失败: exit status: 1"
        );
    }
}
