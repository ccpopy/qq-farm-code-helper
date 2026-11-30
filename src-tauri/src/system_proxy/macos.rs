use crate::platform::{run_admin_script, run_command};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, thread, time::Duration};

const APPLY_VERIFY_ATTEMPTS: usize = 3;
const APPLY_VERIFY_DELAY: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct HttpProxyState {
    enabled: bool,
    server: String,
    port: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct AutoProxyState {
    enabled: bool,
    url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ServiceProxyState {
    name: String,
    web: HttpProxyState,
    secure_web: HttpProxyState,
    #[serde(default)]
    socks: Option<HttpProxyState>,
    auto_proxy: AutoProxyState,
    auto_discovery: bool,
    bypass: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ProxySnapshot {
    services: Vec<ServiceProxyState>,
}

pub struct SystemProxyManager {
    backup_path: PathBuf,
}

impl SystemProxyManager {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            backup_path: data_dir.join("system-proxy-backup.json"),
        }
    }

    pub fn enable(&self, port: u16) -> Result<(), String> {
        self.recover_stale()?;
        let snapshot = capture_proxy_snapshot()?;
        if let Some(error) = conflicting_system_proxy(&snapshot, port) {
            return Err(error);
        }
        let value = serde_json::to_value(&snapshot)
            .map_err(|error| format!("序列化代理备份失败: {error}"))?;
        super::write_json_atomic(&self.backup_path, &value)?;
        if let Err(error) = apply_local_proxy_verified(port) {
            let _ = self.restore();
            return Err(error);
        }
        Ok(())
    }

    pub fn restore(&self) -> Result<(), String> {
        if !self.backup_path.exists() {
            return Ok(());
        }
        let content = fs::read_to_string(&self.backup_path)
            .map_err(|error| format!("读取代理备份失败: {error}"))?;
        let snapshot: ProxySnapshot =
            serde_json::from_str(&content).map_err(|error| format!("代理备份格式无效: {error}"))?;
        restore_proxy_snapshot_verified(&snapshot)?;
        fs::remove_file(&self.backup_path).map_err(|error| format!("删除代理备份失败: {error}"))?;
        Ok(())
    }

    pub fn recover_stale(&self) -> Result<(), String> {
        self.restore()
    }
}

fn capture_proxy_snapshot() -> Result<ProxySnapshot, String> {
    let names = enabled_network_services()?;
    let mut services = Vec::new();
    for name in names {
        services.push(capture_service(&name)?);
    }
    Ok(ProxySnapshot { services })
}

fn enabled_network_services() -> Result<Vec<String>, String> {
    let output = run_command("/usr/sbin/networksetup", &["-listallnetworkservices"])?;
    Ok(parse_network_services(&output))
}

fn parse_network_services(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| !line.starts_with("An asterisk"))
        .filter(|line| !line.starts_with('*'))
        .map(ToOwned::to_owned)
        .collect()
}

fn capture_service(name: &str) -> Result<ServiceProxyState, String> {
    Ok(ServiceProxyState {
        name: name.to_owned(),
        web: parse_http_proxy(&run_command(
            "/usr/sbin/networksetup",
            &["-getwebproxy", name],
        )?),
        secure_web: parse_http_proxy(&run_command(
            "/usr/sbin/networksetup",
            &["-getsecurewebproxy", name],
        )?),
        auto_proxy: parse_auto_proxy(&run_command(
            "/usr/sbin/networksetup",
            &["-getautoproxyurl", name],
        )?),
        auto_discovery: read_auto_discovery(name)?,
        socks: Some(parse_http_proxy(&run_command(
            "/usr/sbin/networksetup",
            &["-getsocksfirewallproxy", name],
        )?)),
        bypass: parse_bypass_domains(&run_command(
            "/usr/sbin/networksetup",
            &["-getproxybypassdomains", name],
        )?),
    })
}

fn parse_http_proxy(output: &str) -> HttpProxyState {
    let mut enabled = false;
    let mut server = String::new();
    let mut port = 0;
    for line in output.lines() {
        let (key, value) = split_field(line);
        match key {
            "Enabled" => enabled = is_yes(value),
            "Server" => server = value.to_owned(),
            "Port" => port = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    HttpProxyState {
        enabled,
        server,
        port,
    }
}

fn parse_auto_proxy(output: &str) -> AutoProxyState {
    let mut enabled = false;
    let mut url = String::new();
    for line in output.lines() {
        let (key, value) = split_field(line);
        match key {
            "Enabled" => enabled = is_yes(value),
            "URL" => {
                url = if value == "(null)" {
                    String::new()
                } else {
                    value.to_owned()
                }
            }
            _ => {}
        }
    }
    AutoProxyState { enabled, url }
}

fn parse_auto_discovery(output: &str) -> bool {
    output
        .lines()
        .any(|line| split_field(line).1.eq_ignore_ascii_case("On"))
}

fn read_auto_discovery(name: &str) -> Result<bool, String> {
    auto_discovery_from_result(run_command(
        "/usr/sbin/networksetup",
        &["-getproxyautodiscovery", name],
    ))
}

fn auto_discovery_from_result(result: Result<String, String>) -> Result<bool, String> {
    match result {
        Ok(output) => Ok(parse_auto_discovery(&output)),
        Err(error) if is_unsupported_networksetup(&error) => Ok(false),
        Err(error) => Err(error),
    }
}

fn is_unsupported_networksetup(error: &str) -> bool {
    error
        .to_ascii_lowercase()
        .contains("parameters were not valid")
}

fn parse_bypass_domains(output: &str) -> Vec<String> {
    if output.contains("aren't any bypass domains") {
        return Vec::new();
    }
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn split_field(line: &str) -> (&str, &str) {
    line.split_once(':')
        .map(|(key, value)| (key.trim(), value.trim()))
        .unwrap_or((line.trim(), ""))
}

fn is_yes(value: &str) -> bool {
    value.eq_ignore_ascii_case("Yes") || value.eq_ignore_ascii_case("On")
}

fn apply_local_proxy(port: u16) -> Result<(), String> {
    let names = enabled_network_services()?;
    if names.is_empty() {
        return Err("没有可用的网络服务，无法设置系统代理".to_owned());
    }
    let script = apply_local_script(&names, port);
    run_privileged_networksetup(&script)
}

fn apply_local_script(names: &[String], port: u16) -> String {
    let mut lines = vec![script_preamble()];
    for name in names {
        let quoted = shell_quote(name);
        lines.push(format!(
            "/usr/sbin/networksetup -setwebproxy {quoted} 127.0.0.1 {port} off"
        ));
        lines.push(format!(
            "/usr/sbin/networksetup -setwebproxystate {quoted} on"
        ));
        lines.push(format!(
            "/usr/sbin/networksetup -setsecurewebproxy {quoted} 127.0.0.1 {port} off"
        ));
        lines.push(format!(
            "/usr/sbin/networksetup -setsecurewebproxystate {quoted} on"
        ));
        lines.push(format!(
            "/usr/sbin/networksetup -setautoproxystate {quoted} off"
        ));
        lines.push(format!(
            "ignore_unsupported /usr/sbin/networksetup -setproxyautodiscovery {quoted} off"
        ));
    }
    lines.join("\n")
}

fn restore_proxy_snapshot(snapshot: &ProxySnapshot) -> Result<(), String> {
    if snapshot.services.is_empty() {
        return Ok(());
    }
    run_privileged_networksetup(&restore_script(snapshot))
}

fn restore_script(snapshot: &ProxySnapshot) -> String {
    let mut lines = vec![script_preamble()];
    for service in &snapshot.services {
        let quoted = shell_quote(&service.name);
        append_http_restore(&mut lines, &quoted, "web", &service.web);
        append_http_restore(&mut lines, &quoted, "secureweb", &service.secure_web);
        if service.auto_proxy.enabled && !service.auto_proxy.url.is_empty() {
            lines.push(format!(
                "/usr/sbin/networksetup -setautoproxyurl {quoted} {}",
                shell_quote(&service.auto_proxy.url)
            ));
            lines.push(format!(
                "/usr/sbin/networksetup -setautoproxystate {quoted} on"
            ));
        } else {
            lines.push(format!(
                "/usr/sbin/networksetup -setautoproxystate {quoted} off"
            ));
        }
        let discovery = if service.auto_discovery { "on" } else { "off" };
        lines.push(format!(
            "ignore_unsupported /usr/sbin/networksetup -setproxyautodiscovery {quoted} {discovery}"
        ));
        if service.bypass.is_empty() {
            lines.push(format!(
                "/usr/sbin/networksetup -setproxybypassdomains {quoted} Empty"
            ));
        } else {
            let domains = service
                .bypass
                .iter()
                .map(|domain| shell_quote(domain))
                .collect::<Vec<_>>()
                .join(" ");
            lines.push(format!(
                "/usr/sbin/networksetup -setproxybypassdomains {quoted} {domains}"
            ));
        }
    }
    lines.join("\n")
}

fn append_http_restore(lines: &mut Vec<String>, quoted: &str, kind: &str, state: &HttpProxyState) {
    let setter = if kind == "web" {
        "-setwebproxy"
    } else {
        "-setsecurewebproxy"
    };
    let state_flag = if kind == "web" {
        "-setwebproxystate"
    } else {
        "-setsecurewebproxystate"
    };
    if is_local_tool_proxy(state) {
        lines.push(format!("/usr/sbin/networksetup {state_flag} {quoted} off"));
        return;
    }
    if state.enabled {
        let server = if state.server.is_empty() {
            "127.0.0.1"
        } else {
            &state.server
        };
        lines.push(format!(
            "/usr/sbin/networksetup {setter} {quoted} {} {} off",
            shell_quote(server),
            state.port
        ));
        lines.push(format!("/usr/sbin/networksetup {state_flag} {quoted} on"));
    } else {
        lines.push(format!("/usr/sbin/networksetup {state_flag} {quoted} off"));
    }
}

fn is_local_tool_proxy(state: &HttpProxyState) -> bool {
    state.enabled
        && (state.server == "127.0.0.1"
            || state.server == "::1"
            || state.server.eq_ignore_ascii_case("localhost"))
}

fn run_privileged_networksetup(script: &str) -> Result<(), String> {
    match run_command("/bin/bash", &["--noprofile", "--norc", "-c", script]) {
        Ok(_) => Ok(()),
        Err(error) if needs_admin(&error) => run_admin_script(script).map(|_| ()),
        Err(error) => Err(error),
    }
}

fn needs_admin(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("admin privileges")
        || lower.contains("administrator privileges")
        || lower.contains("requires admin")
}

fn is_user_canceled(error: &str) -> bool {
    error.contains("已取消系统授权") || error.contains("User canceled") || error.contains("(-128)")
}

fn apply_local_proxy_verified(port: u16) -> Result<(), String> {
    let mut last_error = String::new();
    for attempt in 1..=APPLY_VERIFY_ATTEMPTS {
        match apply_local_proxy(port) {
            Ok(()) => {
                thread::sleep(APPLY_VERIFY_DELAY);
                match capture_proxy_snapshot() {
                    Ok(snapshot) if proxy_snapshot_matches_local(&snapshot, port) => return Ok(()),
                    Ok(snapshot) => {
                        last_error = format!(
                            "第 {attempt} 次写入后的系统代理仍为 {}",
                            proxy_snapshot_summary(&snapshot),
                        );
                    }
                    Err(error) => {
                        last_error = format!("第 {attempt} 次写入后无法读回系统代理: {error}");
                    }
                }
            }
            Err(error) if is_user_canceled(&error) => return Err(error),
            Err(error) => last_error = format!("第 {attempt} 次写入系统代理失败: {error}"),
        }
        if attempt < APPLY_VERIFY_ATTEMPTS {
            thread::sleep(APPLY_VERIFY_DELAY);
        }
    }
    Err(format!(
        "系统代理未能稳定切换到 127.0.0.1:{port}，已尝试 {APPLY_VERIFY_ATTEMPTS} 次；{last_error}"
    ))
}

fn restore_proxy_snapshot_verified(expected: &ProxySnapshot) -> Result<(), String> {
    let expected = snapshot_after_restore(expected);
    if capture_proxy_snapshot().is_ok_and(|snapshot| proxy_snapshots_match(&expected, &snapshot)) {
        return Ok(());
    }
    let mut last_error = String::new();
    for attempt in 1..=APPLY_VERIFY_ATTEMPTS {
        match restore_proxy_snapshot(&expected) {
            Ok(()) => {
                thread::sleep(APPLY_VERIFY_DELAY);
                match capture_proxy_snapshot() {
                    Ok(snapshot) if proxy_snapshots_match(&expected, &snapshot) => return Ok(()),
                    Ok(snapshot) => {
                        last_error = format!(
                            "第 {attempt} 次恢复后的系统代理仍为 {}",
                            proxy_snapshot_summary(&snapshot),
                        );
                    }
                    Err(error) => {
                        last_error = format!("第 {attempt} 次恢复后无法稳定读回系统代理: {error}");
                    }
                }
            }
            Err(error) if is_user_canceled(&error) => {
                last_error = error;
                break;
            }
            Err(error) => last_error = format!("第 {attempt} 次恢复系统代理失败: {error}"),
        }
        if attempt < APPLY_VERIFY_ATTEMPTS {
            thread::sleep(APPLY_VERIFY_DELAY);
        }
    }
    Err(format!(
        "系统代理未能恢复到启动前状态，备份文件已保留以便重试；{last_error}"
    ))
}

fn proxy_snapshot_matches_local(snapshot: &ProxySnapshot, port: u16) -> bool {
    !snapshot.services.is_empty()
        && snapshot.services.iter().all(|service| {
            http_is_local(&service.web, port)
                && http_is_local(&service.secure_web, port)
                && !service.auto_proxy.enabled
                && !service.auto_discovery
                && service.socks.as_ref().is_none_or(|socks| !socks.enabled)
        })
}

fn http_is_local(state: &HttpProxyState, port: u16) -> bool {
    state.enabled && state.server == "127.0.0.1" && state.port == port
}

fn proxy_snapshots_match(expected: &ProxySnapshot, actual: &ProxySnapshot) -> bool {
    expected.services.len() == actual.services.len()
        && expected
            .services
            .iter()
            .zip(&actual.services)
            .all(|(left, right)| {
                left.name == right.name
                    && http_matches(&left.web, &right.web)
                    && http_matches(&left.secure_web, &right.secure_web)
                    && left.auto_proxy == right.auto_proxy
                    && left.auto_discovery == right.auto_discovery
                    && left.bypass == right.bypass
            })
}

fn http_matches(expected: &HttpProxyState, actual: &HttpProxyState) -> bool {
    expected.enabled == actual.enabled
        && (!expected.enabled || (expected.server == actual.server && expected.port == actual.port))
}

fn snapshot_after_restore(snapshot: &ProxySnapshot) -> ProxySnapshot {
    let mut snapshot = snapshot.clone();
    for service in &mut snapshot.services {
        if is_local_tool_proxy(&service.web) {
            service.web.enabled = false;
        }
        if is_local_tool_proxy(&service.secure_web) {
            service.secure_web.enabled = false;
        }
    }
    snapshot
}

fn is_foreign_http_proxy(state: &HttpProxyState, port: u16) -> bool {
    state.enabled && !http_is_local(state, port)
}

fn conflicting_system_proxy(snapshot: &ProxySnapshot, port: u16) -> Option<String> {
    let mut reasons = Vec::new();
    for service in &snapshot.services {
        if is_foreign_http_proxy(&service.web, port) {
            reasons.push(format!(
                "{} 网页代理 {}:{}",
                service.name, service.web.server, service.web.port
            ));
        }
        if is_foreign_http_proxy(&service.secure_web, port) {
            reasons.push(format!(
                "{} 安全网页代理 {}:{}",
                service.name, service.secure_web.server, service.secure_web.port
            ));
        }
        if let Some(socks) = service.socks.as_ref().filter(|socks| socks.enabled) {
            reasons.push(format!(
                "{} SOCKS {}:{}",
                service.name, socks.server, socks.port
            ));
        }
        if service.auto_proxy.enabled {
            reasons.push(format!("{} 自动代理配置 (PAC)", service.name));
        }
        if service.auto_discovery {
            reasons.push(format!("{} 自动发现代理", service.name));
        }
    }
    if reasons.is_empty() {
        return None;
    }
    Some(format!(
        "检测到系统代理已被其他软件占用（{}）。本助手不会改动 Surge 或其他代理工具。请先手动关掉它们的系统代理，再点启动。\n\n若在用 Surge：点菜单栏 Surge 图标，取消「Set as System Proxy」或「设为系统代理」；也可以打开 Surge 窗口关掉 System Proxy。关好后到「系统设置 → 网络 → Wi-Fi → 详细信息 → 代理」，确认网页代理、安全网页代理、SOCKS 代理都是关闭，然后再回来启动。",
        reasons.join("；")
    ))
}

fn proxy_snapshot_summary(snapshot: &ProxySnapshot) -> String {
    snapshot
        .services
        .iter()
        .map(|service| {
            format!(
                "{} web={}:{}:{} socks={} pac={} discovery={}",
                service.name,
                service.web.enabled,
                service.web.server,
                service.web.port,
                service
                    .socks
                    .as_ref()
                    .map(|socks| {
                        if socks.enabled {
                            format!("{}:{}", socks.server, socks.port)
                        } else {
                            "off".to_owned()
                        }
                    })
                    .unwrap_or_else(|| "unknown".to_owned()),
                service.auto_proxy.enabled,
                service.auto_discovery
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn script_preamble() -> String {
    r#"set -euo pipefail
ignore_unsupported() {
  local output status
  set +e
  output="$("$@" 2>&1)"
  status=$?
  set -e
  if [ "$status" -eq 0 ]; then
    return 0
  fi
  case "$output" in
    *"The parameters were not valid"*) return 0 ;;
  esac
  printf '%s\n' "$output" >&2
  return "$status"
}"#
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_enabled_network_services_and_skips_disabled_ones() {
        let output = "An asterisk (*) denotes that a network service is disabled.\nThunderbolt Bridge\nWi-Fi\n* Bluetooth PAN\nCorporate VPN\n";
        assert_eq!(
            parse_network_services(output),
            vec!["Thunderbolt Bridge", "Wi-Fi", "Corporate VPN"]
        );
    }

    #[test]
    fn parses_http_proxy_and_pac_and_bypass_output() {
        let web = parse_http_proxy(
            "Enabled: Yes\nServer: 127.0.0.1\nPort: 6152\nAuthenticated Proxy Enabled: 0\n",
        );
        assert_eq!(
            web,
            HttpProxyState {
                enabled: true,
                server: "127.0.0.1".to_owned(),
                port: 6152,
            }
        );
        let pac = parse_auto_proxy("URL: (null)\nEnabled: No\n");
        assert!(!pac.enabled);
        assert!(pac.url.is_empty());
        assert!(!parse_auto_discovery("Auto Proxy Discovery: Off\n"));
        assert_eq!(
            parse_bypass_domains("dns.google\none.one.one.one\n"),
            vec!["dns.google", "one.one.one.one"]
        );
        assert!(parse_bypass_domains("There aren't any bypass domains set on Wi-Fi.\n").is_empty());
    }

    #[test]
    fn local_apply_script_sets_http_proxies_and_disables_pac() {
        let script =
            apply_local_script(&["Wi-Fi".to_owned(), "Thunderbolt Bridge".to_owned()], 8899);
        assert!(script.contains("-setwebproxy 'Wi-Fi' 127.0.0.1 8899 off"));
        assert!(script.contains("-setsecurewebproxy 'Thunderbolt Bridge' 127.0.0.1 8899 off"));
        assert!(script.contains("-setautoproxystate 'Wi-Fi' off"));
        assert!(script.contains(
            "ignore_unsupported /usr/sbin/networksetup -setproxyautodiscovery 'Wi-Fi' off"
        ));
        assert!(!script.contains("-setsocksfirewallproxystate"));
        assert!(!script.contains("ProxyOverride"));
    }

    #[test]
    fn restore_script_reapplies_pac_bypass_and_disabled_proxy() {
        let snapshot = ProxySnapshot {
            services: vec![ServiceProxyState {
                name: "Wi-Fi".to_owned(),
                web: HttpProxyState {
                    enabled: true,
                    server: "127.0.0.1".to_owned(),
                    port: 6152,
                },
                secure_web: HttpProxyState {
                    enabled: false,
                    server: String::new(),
                    port: 0,
                },
                auto_proxy: AutoProxyState {
                    enabled: true,
                    url: "http://example.com/proxy.pac".to_owned(),
                },
                socks: Some(HttpProxyState {
                    enabled: true,
                    server: "127.0.0.1".to_owned(),
                    port: 6153,
                }),
                auto_discovery: true,
                bypass: vec!["dns.google".to_owned()],
            }],
        };
        let script = restore_script(&snapshot);
        assert!(script.contains("-setwebproxystate 'Wi-Fi' off"));
        assert!(!script.contains("6152"));
        assert!(script.contains("-setsecurewebproxystate 'Wi-Fi' off"));
        assert!(script.contains("-setautoproxyurl 'Wi-Fi' 'http://example.com/proxy.pac'"));
        assert!(script.contains(
            "ignore_unsupported /usr/sbin/networksetup -setproxyautodiscovery 'Wi-Fi' on"
        ));
        assert!(script.contains("-setproxybypassdomains 'Wi-Fi' 'dns.google'"));
        assert!(!script.contains("-setsocksfirewallproxy"));
        assert!(!script.contains("-setsocksfirewallproxystate"));
    }

    #[test]
    fn treats_networksetup_admin_wording_as_elevation() {
        assert!(needs_admin("** Error: Command requires admin privileges."));
        assert!(needs_admin("You need administrator privileges"));
        assert!(!needs_admin(
            "/Users/demo/.bash_profile: line 12: java13: command not found"
        ));
    }

    #[test]
    fn detects_user_canceled_elevation_error() {
        assert!(is_user_canceled("已取消系统授权，未能修改网络或证书"));
        assert!(is_user_canceled("execution error: User canceled. (-128)"));
        assert!(!is_user_canceled(
            "** Error: Command requires admin privileges."
        ));
    }

    #[test]
    fn treats_broken_autodiscovery_query_as_disabled() {
        assert!(is_unsupported_networksetup(
            "** Error: The parameters were not valid."
        ));
        assert!(
            !auto_discovery_from_result(Err("** Error: The parameters were not valid.".to_owned()))
                .unwrap()
        );
        assert!(
            auto_discovery_from_result(Err(
                "** Error: Command requires admin privileges.".to_owned()
            ))
            .is_err()
        );
        assert!(auto_discovery_from_result(Ok("Auto Proxy Discovery: On\n".to_owned())).unwrap());
    }

    #[test]
    fn local_match_requires_both_http_proxies_and_disabled_pac() {
        let ok = ProxySnapshot {
            services: vec![ServiceProxyState {
                name: "Wi-Fi".to_owned(),
                web: HttpProxyState {
                    enabled: true,
                    server: "127.0.0.1".to_owned(),
                    port: 8899,
                },
                secure_web: HttpProxyState {
                    enabled: true,
                    server: "127.0.0.1".to_owned(),
                    port: 8899,
                },
                auto_proxy: AutoProxyState {
                    enabled: false,
                    url: String::new(),
                },
                socks: Some(HttpProxyState {
                    enabled: false,
                    server: String::new(),
                    port: 0,
                }),
                auto_discovery: false,
                bypass: vec!["dns.google".to_owned()],
            }],
        };
        assert!(proxy_snapshot_matches_local(&ok, 8899));
        let mut pac_on = ok.clone();
        pac_on.services[0].auto_proxy.enabled = true;
        assert!(!proxy_snapshot_matches_local(&pac_on, 8899));
        let mut socks_on = ok.clone();
        socks_on.services[0].socks = Some(HttpProxyState {
            enabled: true,
            server: "127.0.0.1".to_owned(),
            port: 6153,
        });
        assert!(!proxy_snapshot_matches_local(&socks_on, 8899));
        assert!(proxy_snapshots_match(&ok, &ok));
    }

    #[test]
    fn refuses_to_overwrite_surge_or_other_system_proxies() {
        let surge = ProxySnapshot {
            services: vec![ServiceProxyState {
                name: "Wi-Fi".to_owned(),
                web: HttpProxyState {
                    enabled: true,
                    server: "127.0.0.1".to_owned(),
                    port: 6152,
                },
                secure_web: HttpProxyState {
                    enabled: true,
                    server: "127.0.0.1".to_owned(),
                    port: 6152,
                },
                auto_proxy: AutoProxyState {
                    enabled: false,
                    url: String::new(),
                },
                socks: Some(HttpProxyState {
                    enabled: true,
                    server: "127.0.0.1".to_owned(),
                    port: 6153,
                }),
                auto_discovery: false,
                bypass: Vec::new(),
            }],
        };
        let error = conflicting_system_proxy(&surge, 8899).expect("surge should conflict");
        assert!(error.contains("6152"));
        assert!(error.contains("SOCKS"));
        assert!(error.contains("不会改动 Surge"));
        assert!(error.contains("Set as System Proxy"));
        assert!(
            conflicting_system_proxy(
                &ProxySnapshot {
                    services: vec![ServiceProxyState {
                        name: "Wi-Fi".to_owned(),
                        web: HttpProxyState {
                            enabled: false,
                            server: String::new(),
                            port: 0,
                        },
                        secure_web: HttpProxyState {
                            enabled: false,
                            server: String::new(),
                            port: 0,
                        },
                        auto_proxy: AutoProxyState {
                            enabled: false,
                            url: String::new(),
                        },
                        socks: Some(HttpProxyState {
                            enabled: false,
                            server: String::new(),
                            port: 0,
                        }),
                        auto_discovery: false,
                        bypass: Vec::new(),
                    }],
                },
                8899
            )
            .is_none()
        );
    }
}
