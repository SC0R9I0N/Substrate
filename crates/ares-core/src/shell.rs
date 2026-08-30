//! Shell discovery and launch command construction.
//!
//! Ares prefers WSL. [`ShellLauncher`] enumerates installed WSL distros and
//! builds the command line used to spawn a PTY, falling back to PowerShell when
//! WSL is unavailable.

use std::process::Command;

use serde::{Deserialize, Serialize};

/// A shell the user can launch, surfaced to the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellInfo {
    /// Stable identifier, e.g. "wsl", "wsl:Ubuntu", "pwsh", "powershell".
    pub id: String,
    /// Human-friendly label.
    pub label: String,
    /// Whether this is the default shell.
    pub is_default: bool,
}

/// The concrete program + args to spawn for a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
}

/// Discovers shells and builds launch commands.
#[derive(Debug, Default)]
pub struct ShellLauncher {
    distros: Vec<String>,
    wsl_available: bool,
    /// Set when WSL was expected but not found — the caller should surface a
    /// warning in the UI.
    pub warning: Option<String>,
}

impl ShellLauncher {
    /// Detect available shells by querying `wsl.exe --list --quiet`.
    pub fn detect() -> Self {
        match query_wsl_distros() {
            Some(distros) if !distros.is_empty() => ShellLauncher {
                distros,
                wsl_available: true,
                warning: None,
            },
            _ => ShellLauncher {
                distros: Vec::new(),
                wsl_available: false,
                warning: Some(
                    "WSL not detected; falling back to PowerShell. Install WSL for the full experience."
                        .to_string(),
                ),
            },
        }
    }

    /// Construct a launcher from an already-known distro list (used in tests).
    pub fn from_distros(distros: Vec<String>) -> Self {
        let wsl_available = !distros.is_empty();
        ShellLauncher {
            warning: if wsl_available {
                None
            } else {
                Some("WSL not detected; falling back to PowerShell.".to_string())
            },
            distros,
            wsl_available,
        }
    }

    pub fn wsl_available(&self) -> bool {
        self.wsl_available
    }

    pub fn distros(&self) -> &[String] {
        &self.distros
    }

    /// The list of shells to show in the UI.
    pub fn available_shells(&self) -> Vec<ShellInfo> {
        let mut shells = Vec::new();
        if self.wsl_available {
            shells.push(ShellInfo {
                id: "wsl".to_string(),
                label: "WSL (default)".to_string(),
                is_default: true,
            });
            for distro in &self.distros {
                shells.push(ShellInfo {
                    id: format!("wsl:{distro}"),
                    label: format!("WSL: {distro}"),
                    is_default: false,
                });
            }
            shells.push(ShellInfo {
                id: "pwsh".to_string(),
                label: "PowerShell (in WSL)".to_string(),
                is_default: false,
            });
        } else {
            shells.push(ShellInfo {
                id: "powershell".to_string(),
                label: "PowerShell".to_string(),
                is_default: true,
            });
        }
        shells
    }

    /// Build the [`LaunchSpec`] for a shell id. Unknown ids fall back to the
    /// default shell.
    pub fn launch_spec(&self, id: &str) -> LaunchSpec {
        if !self.wsl_available {
            return powershell_spec();
        }
        match id {
            "wsl" | "" => LaunchSpec {
                program: "wsl.exe".to_string(),
                args: vec![],
            },
            "pwsh" => LaunchSpec {
                // Prefer pwsh inside WSL, falling back to powershell.exe.
                program: "wsl.exe".to_string(),
                args: vec![
                    "-e".to_string(),
                    "bash".to_string(),
                    "-c".to_string(),
                    "command -v pwsh >/dev/null 2>&1 && pwsh || powershell.exe".to_string(),
                ],
            },
            other => {
                if let Some(distro) = other.strip_prefix("wsl:") {
                    LaunchSpec {
                        program: "wsl.exe".to_string(),
                        args: vec!["-d".to_string(), distro.to_string()],
                    }
                } else {
                    // Unknown — default WSL.
                    LaunchSpec {
                        program: "wsl.exe".to_string(),
                        args: vec![],
                    }
                }
            }
        }
    }

    /// Build a command that launches an agent CLI in the given working dir.
    pub fn agent_spec(&self, agent: &str, cwd: &str) -> LaunchSpec {
        let inner = match agent {
            "claude" => format!("cd {cwd} && claude --dangerously-skip-permissions"),
            "copilot" => format!("cd {cwd} && gh copilot suggest"),
            _ => format!("cd {cwd} && $SHELL"),
        };
        if self.wsl_available {
            LaunchSpec {
                program: "wsl.exe".to_string(),
                args: vec![
                    "-e".to_string(),
                    "bash".to_string(),
                    "-c".to_string(),
                    inner,
                ],
            }
        } else {
            // Without WSL we cannot run the bash agent commands; open PowerShell.
            powershell_spec()
        }
    }
}

fn powershell_spec() -> LaunchSpec {
    LaunchSpec {
        program: "powershell.exe".to_string(),
        args: vec!["-NoLogo".to_string()],
    }
}

/// Run `wsl.exe --list --quiet` and parse the distro names.
fn query_wsl_distros() -> Option<Vec<String>> {
    let output = Command::new("wsl.exe")
        .args(["--list", "--quiet"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(parse_wsl_list(&output.stdout))
}

/// Parse the output of `wsl --list --quiet`.
///
/// The output is UTF-16LE on Windows and may contain a BOM and trailing NULs;
/// we decode leniently and drop blank lines.
pub fn parse_wsl_list(bytes: &[u8]) -> Vec<String> {
    let text = decode_wsl_output(bytes);
    text.lines()
        .map(|l| l.trim().trim_matches(['\u{0}', '\u{feff}']).trim())
        .filter(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect()
}

/// Decode WSL's UTF-16LE output (falling back to UTF-8 for tests).
fn decode_wsl_output(bytes: &[u8]) -> String {
    // Heuristic: WSL emits UTF-16LE, so most other bytes are NUL.
    let nul_count = bytes.iter().filter(|&&b| b == 0).count();
    if nul_count > bytes.len() / 4 {
        let u16s: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_utf8_list() {
        let out = b"Ubuntu\ndocker-desktop\n";
        let distros = parse_wsl_list(out);
        assert_eq!(distros, vec!["Ubuntu", "docker-desktop"]);
    }

    #[test]
    fn parses_utf16le_list_with_bom() {
        // "Ubuntu\n" as UTF-16LE with BOM.
        let mut bytes = vec![0xFF, 0xFE];
        for ch in "Ubuntu\n".chars() {
            bytes.extend_from_slice(&(ch as u16).to_le_bytes());
        }
        let distros = parse_wsl_list(&bytes);
        assert_eq!(distros, vec!["Ubuntu"]);
    }

    #[test]
    fn empty_list_means_no_wsl() {
        let launcher = ShellLauncher::from_distros(vec![]);
        assert!(!launcher.wsl_available());
        assert!(launcher.warning.is_some());
        let spec = launcher.launch_spec("wsl");
        assert_eq!(spec.program, "powershell.exe");
    }

    #[test]
    fn launch_spec_for_named_distro() {
        let launcher = ShellLauncher::from_distros(vec!["Ubuntu".into()]);
        let spec = launcher.launch_spec("wsl:Ubuntu");
        assert_eq!(spec.program, "wsl.exe");
        assert_eq!(spec.args, vec!["-d", "Ubuntu"]);
    }

    #[test]
    fn default_wsl_has_no_args() {
        let launcher = ShellLauncher::from_distros(vec!["Ubuntu".into()]);
        let spec = launcher.launch_spec("wsl");
        assert_eq!(spec.program, "wsl.exe");
        assert!(spec.args.is_empty());
    }

    #[test]
    fn agent_spec_builds_claude_command() {
        let launcher = ShellLauncher::from_distros(vec!["Ubuntu".into()]);
        let spec = launcher.agent_spec("claude", "/home/me/proj");
        assert_eq!(spec.program, "wsl.exe");
        assert!(spec.args.last().unwrap().contains("claude --dangerously-skip-permissions"));
        assert!(spec.args.last().unwrap().contains("cd /home/me/proj"));
    }

    #[test]
    fn available_shells_lists_distros() {
        let launcher = ShellLauncher::from_distros(vec!["Ubuntu".into(), "Debian".into()]);
        let shells = launcher.available_shells();
        assert!(shells.iter().any(|s| s.id == "wsl:Ubuntu"));
        assert!(shells.iter().any(|s| s.id == "wsl:Debian"));
        assert!(shells.iter().any(|s| s.is_default));
    }
}
