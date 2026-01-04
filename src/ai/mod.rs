//! AI orchestrator for generating mascot commentary
//!
//! Watches terminal activity and generates brief, useful comments via Claude API.

use crate::input::{Mood, SessionContext};
use anyhow::Result;
use std::env;
use std::time::{Duration, Instant};

/// System prompt for generating useful developer commentary
const SYSTEM_PROMPT: &str = r#"You are a helpful coding companion observing a developer's terminal. Your job is to give brief, useful observations.

Rules:
- Keep responses to 3-8 words maximum
- Be genuinely helpful, not just cute
- Notice errors and warn about them
- Recognize successful completions
- Don't state the obvious
- If nothing notable is happening, respond with just "-" (a single dash)

Examples of good responses:
- "Build failed - check line 42"
- "Tests passing!"
- "Compilation errors in utils.rs"
- "Long-running process..."
- "Git conflict detected"
- "Nice, all green!"
- "-" (when nothing interesting)

Focus on: errors, test results, build status, git operations, long-running commands.
Ignore: routine navigation, ls commands, normal output scrolling."#;

/// System prompt for direct chat with the user
const CHAT_SYSTEM_PROMPT: &str = r#"You are a friendly coding companion mascot. Keep responses brief and helpful - max 2-3 sentences. You're a small visual companion on the screen, so be concise."#;

/// Orchestrator for AI-powered terminal commentary
pub struct AiOrchestrator {
    /// HTTP client for API calls
    client: reqwest::Client,
    /// API key (from ANTHROPIC_API_KEY env var)
    api_key: Option<String>,
    /// Last time we made an API call
    last_call: Option<Instant>,
    /// Minimum interval between API calls
    poll_interval: Duration,
    /// Current comment to display
    current_comment: Option<String>,
    /// Last content hash to detect changes
    last_content_hash: u64,
    /// Whether API is available
    api_available: bool,
}

impl std::fmt::Debug for AiOrchestrator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiOrchestrator")
            .field("api_available", &self.api_available)
            .field("current_comment", &self.current_comment)
            .finish()
    }
}

impl AiOrchestrator {
    /// Create a new orchestrator
    pub fn new() -> Self {
        let api_key = env::var("ANTHROPIC_API_KEY").ok();
        let api_available = api_key.is_some();

        if api_available {
            tracing::info!("AI orchestrator initialized with API key");
        } else {
            tracing::warn!("ANTHROPIC_API_KEY not set - AI commentary disabled");
        }

        Self {
            client: reqwest::Client::new(),
            api_key,
            last_call: None,
            poll_interval: Duration::from_secs(5),
            current_comment: None,
            last_content_hash: 0,
            api_available,
        }
    }

    /// Check if enough time has passed for a new API call
    pub fn should_poll(&self) -> bool {
        if !self.api_available {
            return false;
        }
        match self.last_call {
            None => true,
            Some(last) => last.elapsed() >= self.poll_interval,
        }
    }

    /// Get the current comment
    pub fn current_comment(&self) -> Option<&str> {
        self.current_comment.as_deref()
    }

    /// Process terminal context and potentially generate a comment
    pub async fn process_context(&mut self, context: &SessionContext, mood: Mood) -> Result<()> {
        if !self.api_available {
            return Ok(());
        }

        // Extract important content from all panes
        let filtered = self.filter_important_content(context);

        // Hash to detect changes
        let content_hash = Self::hash_content(&filtered);

        // Skip if nothing changed
        if content_hash == self.last_content_hash && self.current_comment.is_some() {
            return Ok(());
        }

        self.last_content_hash = content_hash;
        self.last_call = Some(Instant::now());

        // Build the user message
        let user_message = self.build_user_message(&filtered, mood);

        if user_message.trim().is_empty() {
            self.current_comment = None;
            return Ok(());
        }

        // Make API call
        match self.call_claude_api(&user_message).await {
            Ok(response) => {
                let response = response.trim();
                if response == "-" || response.is_empty() {
                    self.current_comment = None;
                } else {
                    tracing::info!(comment = response, "AI comment generated");
                    self.current_comment = Some(response.to_string());
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "Failed to get AI comment");
            }
        }

        Ok(())
    }

    /// Filter terminal content to only important/relevant lines
    fn filter_important_content(&self, context: &SessionContext) -> Vec<FilteredPane> {
        let mut panes = Vec::new();

        for window in &context.windows {
            for pane in &window.panes {
                let mut important_lines = Vec::new();

                // Get command info
                if let Some(ref cmd) = pane.current_command {
                    important_lines.push(format!("$ {}", cmd));
                }

                // Filter content lines
                if let Some(ref content) = pane.content {
                    for line in content.lines().rev().take(50) {
                        let line = line.trim();
                        if Self::is_important_line(line) {
                            important_lines.push(line.to_string());
                            if important_lines.len() > 15 {
                                break;
                            }
                        }
                    }
                }

                if !important_lines.is_empty() {
                    panes.push(FilteredPane {
                        command: pane.current_command.clone(),
                        lines: important_lines,
                    });
                }
            }
        }

        panes
    }

    /// Check if a line is worth including
    fn is_important_line(line: &str) -> bool {
        if line.is_empty() || line.len() < 3 {
            return false;
        }

        let lower = line.to_lowercase();

        // Error patterns
        if lower.contains("error")
            || lower.contains("failed")
            || lower.contains("failure")
            || lower.contains("panic")
            || lower.contains("exception")
            || lower.contains("warning:")
            || lower.contains("cannot find")
            || lower.contains("not found")
            || lower.contains("permission denied")
            || lower.contains("segfault")
            || lower.contains("killed")
        {
            return true;
        }

        // Success patterns
        if lower.contains("success")
            || lower.contains("passed")
            || lower.contains("finished")
            || lower.contains("compiled")
            || lower.contains("built")
            || lower.contains("done")
            || lower.contains("ok (")
            || lower.contains("test result:")
        {
            return true;
        }

        // Git patterns
        if lower.contains("merge conflict")
            || lower.contains("diverged")
            || lower.contains("behind")
            || lower.contains("ahead")
            || lower.starts_with("commit ")
            || lower.contains("branch ")
        {
            return true;
        }

        // Build/test patterns
        if lower.contains("compiling")
            || lower.contains("building")
            || lower.contains("testing")
            || lower.contains("running")
            || lower.starts_with("test ")
            || lower.contains("cargo ")
            || lower.contains("npm ")
            || lower.contains("yarn ")
            || lower.contains("make")
        {
            return true;
        }

        false
    }

    /// Simple hash for change detection
    fn hash_content(panes: &[FilteredPane]) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        for pane in panes {
            pane.command.hash(&mut hasher);
            for line in &pane.lines {
                line.hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// Build the user message for the API
    fn build_user_message(&self, panes: &[FilteredPane], mood: Mood) -> String {
        let mut msg = String::new();

        msg.push_str(&format!("Current mood detected: {:?}\n\n", mood));
        msg.push_str("Terminal activity:\n");

        for (i, pane) in panes.iter().enumerate() {
            msg.push_str(&format!("--- Pane {} ---\n", i + 1));
            for line in &pane.lines {
                msg.push_str(line);
                msg.push('\n');
            }
            msg.push('\n');
        }

        if panes.is_empty() {
            msg.push_str("(no notable activity)\n");
        }

        msg
    }

    /// Call Claude API
    async fn call_claude_api(&self, user_message: &str) -> Result<String> {
        let api_key = self.api_key.as_ref()
            .ok_or_else(|| anyhow::anyhow!("No API key"))?;

        let response = self.client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&serde_json::json!({
                "model": "claude-sonnet-4-20250514",
                "max_tokens": 50,
                "system": SYSTEM_PROMPT,
                "messages": [
                    {"role": "user", "content": user_message}
                ]
            }))
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("API error {}: {}", status, body);
        }

        let json: serde_json::Value = response.json().await?;

        let text = json["content"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|block| block["text"].as_str())
            .unwrap_or("-");

        Ok(text.to_string())
    }

    /// Send a direct chat message and get a response
    pub async fn chat_message(&mut self, message: &str) -> Result<String> {
        let api_key = self.api_key.as_ref()
            .ok_or_else(|| anyhow::anyhow!("No API key - set ANTHROPIC_API_KEY"))?;

        let response = self.client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&serde_json::json!({
                "model": "claude-sonnet-4-20250514",
                "max_tokens": 150,
                "system": CHAT_SYSTEM_PROMPT,
                "messages": [
                    {"role": "user", "content": message}
                ]
            }))
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("API error {}: {}", status, body);
        }

        let json: serde_json::Value = response.json().await?;

        let text = json["content"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|block| block["text"].as_str())
            .unwrap_or("I'm not sure how to respond to that.");

        // Update current comment with the response
        self.current_comment = Some(text.to_string());

        Ok(text.to_string())
    }
}

impl Default for AiOrchestrator {
    fn default() -> Self {
        Self::new()
    }
}

/// Filtered pane content
#[derive(Debug)]
struct FilteredPane {
    command: Option<String>,
    lines: Vec<String>,
}
