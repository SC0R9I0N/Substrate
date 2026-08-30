//! Usage monitoring for Claude and GitHub Copilot.
//!
//! A background task polls the provider APIs every 60 seconds and stores the
//! latest stats. Missing credentials are reported as "not configured" rather
//! than treated as errors.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// A single provider's usage line.
#[derive(Debug, Clone, Serialize)]
pub struct UsageData {
    pub configured: bool,
    /// Human-readable status, e.g. "45k / 100k tokens" or "not configured".
    pub display: String,
}

impl Default for UsageData {
    fn default() -> Self {
        UsageData {
            configured: false,
            display: "not configured".to_string(),
        }
    }
}

/// Combined usage for the status bar.
#[derive(Debug, Clone, Default, Serialize)]
pub struct UsageStats {
    pub claude: UsageData,
    pub copilot: UsageData,
}

/// Spawn the polling loop. Returns immediately; the task runs until the app
/// exits. Uses Tauri's async runtime so it works from the (sync) setup hook.
pub fn spawn(app: AppHandle, stats: Arc<Mutex<UsageStats>>) {
    tauri::async_runtime::spawn(async move {
        let client = reqwest::Client::builder()
            .user_agent("ares-terminal/0.1")
            .build()
            .unwrap_or_default();
        loop {
            let next = poll(&client).await;
            if let Ok(mut guard) = stats.lock() {
                *guard = next.clone();
            }
            let _ = app.emit("usage-updated", &next);
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

/// Perform one polling cycle.
pub async fn poll(client: &reqwest::Client) -> UsageStats {
    UsageStats {
        claude: poll_claude(client).await,
        copilot: poll_copilot(client).await,
    }
}

async fn poll_claude(client: &reqwest::Client) -> UsageData {
    let key = match std::env::var("ANTHROPIC_API_KEY") {
        Ok(k) if !k.is_empty() => k,
        _ => return UsageData::default(),
    };
    match client
        .get("https://api.anthropic.com/v1/usage")
        .header("Authorization", format!("Bearer {key}"))
        .header("anthropic-version", "2023-06-01")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let json: serde_json::Value = resp.json().await.unwrap_or_default();
            let used = json
                .get("input_tokens")
                .and_then(|v| v.as_u64())
                .or_else(|| json.get("used").and_then(|v| v.as_u64()))
                .unwrap_or(0);
            let limit = json.get("limit").and_then(|v| v.as_u64()).unwrap_or(0);
            UsageData {
                configured: true,
                display: if limit > 0 {
                    format!("{} / {} tokens", short(used), short(limit))
                } else {
                    format!("{} tokens", short(used))
                },
            }
        }
        Ok(resp) => UsageData {
            configured: true,
            display: format!("unavailable (HTTP {})", resp.status().as_u16()),
        },
        Err(_) => UsageData {
            configured: true,
            display: "unreachable".to_string(),
        },
    }
}

async fn poll_copilot(client: &reqwest::Client) -> UsageData {
    let token = match std::env::var("GITHUB_TOKEN") {
        Ok(t) if !t.is_empty() => t,
        _ => return UsageData::default(),
    };
    match client
        .get("https://api.github.com/user/copilot_billing/usage")
        .header("Authorization", format!("Bearer {token}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let json: serde_json::Value = resp.json().await.unwrap_or_default();
            let suggestions = json
                .get("total_suggestions_count")
                .and_then(|v| v.as_u64())
                .or_else(|| json.get("suggestions").and_then(|v| v.as_u64()))
                .unwrap_or(0);
            UsageData {
                configured: true,
                display: format!("{suggestions} suggestions"),
            }
        }
        Ok(resp) => UsageData {
            configured: true,
            display: format!("unavailable (HTTP {})", resp.status().as_u16()),
        },
        Err(_) => UsageData {
            configured: true,
            display: "unreachable".to_string(),
        },
    }
}

/// Abbreviate large counts: 45000 -> "45k".
fn short(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{}k", n / 1_000)
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_not_configured() {
        let d = UsageData::default();
        assert!(!d.configured);
        assert_eq!(d.display, "not configured");
    }

    #[test]
    fn short_abbreviates() {
        assert_eq!(short(500), "500");
        assert_eq!(short(45_000), "45k");
        assert_eq!(short(2_000_000), "2.0M");
    }
}
