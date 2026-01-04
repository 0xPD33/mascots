//! tmux session monitoring
//!
//! Detects and monitors tmux sessions in attached terminal windows.
//! Captures rich context from all panes including content, running commands,
//! working directories, and provides analysis of what's happening.

use std::process::Command;
use std::time::Instant;

/// tmux session monitor
#[derive(Debug)]
pub struct TmuxMonitor {
    /// Currently monitored session name
    pub session: Option<String>,
    /// Cached pane content (legacy single-pane)
    cached_content: Option<String>,
    /// Full session context with all panes
    pub session_context: Option<SessionContext>,
    /// Last time we refreshed context
    last_refresh: Option<Instant>,
}

/// Aggregated context from a tmux session
#[derive(Debug, Clone)]
pub struct SessionContext {
    /// Session name
    pub session_name: String,
    /// All windows in the session
    pub windows: Vec<WindowInfo>,
    /// Analysis/thoughts about what's happening
    pub analysis: SessionAnalysis,
    /// When this context was captured
    pub captured_at: Instant,
}

/// Information about a tmux window
#[derive(Debug, Clone)]
pub struct WindowInfo {
    /// Window index
    pub index: u32,
    /// Window name
    pub name: String,
    /// Whether this window is active
    pub active: bool,
    /// Panes in this window
    pub panes: Vec<PaneInfo>,
}

/// Analysis of session activity
#[derive(Debug, Clone, Default)]
pub struct SessionAnalysis {
    /// Overall assessment
    pub summary: String,
    /// Detected activities
    pub activities: Vec<Activity>,
    /// Any errors detected
    pub errors: Vec<String>,
    /// Mood/state suggestion for mascot
    pub mood: Mood,
}

/// Detected activity in a pane
#[derive(Debug, Clone)]
pub struct Activity {
    pub pane_id: String,
    pub activity_type: ActivityType,
    pub description: String,
}

/// Types of activities we can detect
#[derive(Debug, Clone, PartialEq)]
pub enum ActivityType {
    Idle,
    Editing,
    Building,
    Testing,
    Running,
    Error,
    GitOperation,
    ShellPrompt,
}

/// Suggested mood for the mascot based on session state
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Mood {
    #[default]
    Neutral,
    Happy,      // Tests passing, builds succeeding
    Curious,    // Watching activity
    Concerned,  // Errors detected
    Excited,    // Lots of activity
}

impl TmuxMonitor {
    pub fn new() -> Self {
        Self {
            session: None,
            cached_content: None,
            session_context: None,
            last_refresh: None,
        }
    }

    /// Try to detect an active tmux session
    pub fn detect_session(&mut self) -> bool {
        self.detect_session_for_window(None)
    }

    /// Detect tmux session, optionally matching against a window caption
    pub fn detect_session_for_window(&mut self, window_caption: Option<&str>) -> bool {
        let output = Command::new("tmux")
            .args(["list-sessions", "-F", "#{session_name}"])
            .output();

        if let Ok(out) = output {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let sessions: Vec<String> = stdout
                    .lines()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();

                // If we have a window caption, try to match it to a session
                if let Some(caption) = window_caption {
                    let caption_lower = caption.to_lowercase();
                    for session in &sessions {
                        if caption_lower.contains(&session.to_lowercase()) {
                            tracing::info!("Matched tmux session '{}' from window caption", session);
                            self.session = Some(session.clone());
                            return true;
                        }
                    }
                    tracing::debug!(
                        "No session matched caption '{}', available: {:?}",
                        caption,
                        sessions
                    );
                }

                // Fallback: take the first session
                if let Some(first) = sessions.first() {
                    tracing::info!("Using first tmux session: {}", first);
                    self.session = Some(first.clone());
                    return true;
                }
            }
        }

        tracing::debug!("No tmux session detected");
        false
    }

    /// Capture current pane content
    pub fn capture_pane(&mut self) -> Option<&str> {
        let session = self.session.as_ref()?;

        let output = Command::new("tmux")
            .args(["capture-pane", "-t", session, "-p"])
            .output()
            .ok()?;

        if output.status.success() {
            self.cached_content = Some(String::from_utf8_lossy(&output.stdout).to_string());
            self.cached_content.as_deref()
        } else {
            None
        }
    }

    /// Get list of panes in the current session with full metadata
    pub fn list_panes(&self) -> Vec<PaneInfo> {
        let Some(ref session) = self.session else {
            return vec![];
        };

        // Fetch rich pane information using multiple format variables
        // Using | as delimiter since paths may contain colons
        let format = "#{pane_id}|#{pane_index}|#{pane_width}|#{pane_height}|#{pane_active}|#{pane_current_command}|#{pane_current_path}|#{pane_title}";

        let output = Command::new("tmux")
            .args(["list-panes", "-t", session, "-a", "-F", format])
            .output();

        let Ok(out) = output else {
            return vec![];
        };

        if !out.status.success() {
            return vec![];
        }

        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.split('|').collect();
                if parts.len() >= 8 {
                    Some(PaneInfo {
                        id: parts[0].to_string(),
                        index: parts[1].parse().unwrap_or(0),
                        width: parts[2].parse().unwrap_or(0),
                        height: parts[3].parse().unwrap_or(0),
                        active: parts[4] == "1",
                        current_command: non_empty(parts[5]),
                        current_path: non_empty(parts[6]),
                        title: non_empty(parts[7]),
                        content: None, // Filled by capture_all_panes
                    })
                } else {
                    None
                }
            })
            .collect()
    }

    /// List windows in the current session
    fn list_windows(&self) -> Vec<(u32, String, bool)> {
        let Some(ref session) = self.session else {
            return vec![];
        };

        let output = Command::new("tmux")
            .args([
                "list-windows",
                "-t",
                session,
                "-F",
                "#{window_index}|#{window_name}|#{window_active}",
            ])
            .output();

        let Ok(out) = output else {
            return vec![];
        };

        if !out.status.success() {
            return vec![];
        }

        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.split('|').collect();
                if parts.len() >= 3 {
                    Some((
                        parts[0].parse().unwrap_or(0),
                        parts[1].to_string(),
                        parts[2] == "1",
                    ))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Capture content from a specific pane
    fn capture_pane_content(&self, pane_id: &str) -> Option<String> {
        let output = Command::new("tmux")
            .args(["capture-pane", "-t", pane_id, "-p", "-e"]) // -e preserves escape sequences
            .output()
            .ok()?;

        if output.status.success() {
            Some(String::from_utf8_lossy(&output.stdout).to_string())
        } else {
            None
        }
    }

    /// Capture all panes and build full session context
    pub fn refresh_context(&mut self) -> Option<&SessionContext> {
        let session_name = self.session.as_ref()?.clone();

        // Get all windows
        let windows_raw = self.list_windows();

        // Get all panes with metadata
        let mut all_panes = self.list_panes();

        // Capture content for each pane
        for pane in &mut all_panes {
            pane.content = self.capture_pane_content(&pane.id);
        }

        // Group panes by window (using session:window.pane format)
        // For now, put all panes in windows based on the pane target format
        let windows: Vec<WindowInfo> = windows_raw
            .into_iter()
            .map(|(index, name, active)| {
                // Filter panes for this window
                // Pane IDs from -a include session:window.pane, we need to match by window index
                let window_panes: Vec<PaneInfo> = all_panes
                    .iter()
                    .filter(|p| {
                        // Pane IDs like %0, %1 are global, we need to query per-window
                        // For simplicity, we'll re-query panes per window
                        true // Include all for now, will refine
                    })
                    .cloned()
                    .collect();

                WindowInfo {
                    index,
                    name,
                    active,
                    panes: window_panes,
                }
            })
            .collect();

        // Actually, let's query panes per window for proper grouping
        let windows = self.list_windows_with_panes();

        // Analyze the session
        let analysis = self.analyze_session(&windows);

        // Log the analysis
        self.log_thoughts(&analysis);

        let context = SessionContext {
            session_name,
            windows,
            analysis,
            captured_at: Instant::now(),
        };

        self.session_context = Some(context);
        self.last_refresh = Some(Instant::now());

        self.session_context.as_ref()
    }

    /// List windows with their panes properly grouped
    fn list_windows_with_panes(&self) -> Vec<WindowInfo> {
        let Some(ref session) = self.session else {
            return vec![];
        };

        let windows_raw = self.list_windows();

        windows_raw
            .into_iter()
            .map(|(index, name, active)| {
                let target = format!("{}:{}", session, index);

                // Query panes for this specific window
                let format = "#{pane_id}|#{pane_index}|#{pane_width}|#{pane_height}|#{pane_active}|#{pane_current_command}|#{pane_current_path}|#{pane_title}";

                let output = Command::new("tmux")
                    .args(["list-panes", "-t", &target, "-F", format])
                    .output();

                let panes: Vec<PaneInfo> = output
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| {
                        String::from_utf8_lossy(&o.stdout)
                            .lines()
                            .filter_map(|line| {
                                let parts: Vec<&str> = line.split('|').collect();
                                if parts.len() >= 8 {
                                    let pane_id = parts[0].to_string();
                                    let content = self.capture_pane_content(&pane_id);

                                    Some(PaneInfo {
                                        id: pane_id,
                                        index: parts[1].parse().unwrap_or(0),
                                        width: parts[2].parse().unwrap_or(0),
                                        height: parts[3].parse().unwrap_or(0),
                                        active: parts[4] == "1",
                                        current_command: non_empty(parts[5]),
                                        current_path: non_empty(parts[6]),
                                        title: non_empty(parts[7]),
                                        content,
                                    })
                                } else {
                                    None
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                WindowInfo {
                    index,
                    name,
                    active,
                    panes,
                }
            })
            .collect()
    }

    /// Analyze session activity and generate thoughts
    fn analyze_session(&self, windows: &[WindowInfo]) -> SessionAnalysis {
        let mut activities = Vec::new();
        let mut errors = Vec::new();
        let mut has_builds = false;
        let mut has_tests = false;
        let mut has_errors = false;
        let mut active_count = 0;

        for window in windows {
            for pane in &window.panes {
                let activity = self.detect_activity(pane);

                match activity.activity_type {
                    ActivityType::Building => has_builds = true,
                    ActivityType::Testing => has_tests = true,
                    ActivityType::Error => {
                        has_errors = true;
                        if let Some(ref content) = pane.content {
                            // Extract error lines
                            for line in content.lines() {
                                let lower = line.to_lowercase();
                                if lower.contains("error") || lower.contains("failed") || lower.contains("panic") {
                                    errors.push(format!("[{}] {}", pane.id, line.trim()));
                                    if errors.len() >= 5 {
                                        break; // Limit to 5 errors
                                    }
                                }
                            }
                        }
                    }
                    ActivityType::Idle | ActivityType::ShellPrompt => {}
                    _ => active_count += 1,
                }

                activities.push(activity);
            }
        }

        // Determine mood
        let mood = if has_errors {
            Mood::Concerned
        } else if has_tests || has_builds {
            if active_count > 2 {
                Mood::Excited
            } else {
                Mood::Curious
            }
        } else if active_count == 0 {
            Mood::Neutral
        } else {
            Mood::Curious
        };

        // Generate summary
        let total_panes: usize = windows.iter().map(|w| w.panes.len()).sum();
        let summary = self.generate_summary(windows, &activities, has_errors);

        SessionAnalysis {
            summary,
            activities,
            errors,
            mood,
        }
    }

    /// Detect what activity is happening in a pane
    fn detect_activity(&self, pane: &PaneInfo) -> Activity {
        let cmd = pane.current_command.as_deref().unwrap_or("");
        let content = pane.content.as_deref().unwrap_or("");
        let lower_content = content.to_lowercase();

        // Check for errors first
        if lower_content.contains("error:")
            || lower_content.contains("error[e")  // Rust errors
            || lower_content.contains("failed")
            || lower_content.contains("panic")
            || lower_content.contains("exception")
            || lower_content.contains("traceback")
        {
            return Activity {
                pane_id: pane.id.clone(),
                activity_type: ActivityType::Error,
                description: format!("Errors detected in {}", cmd),
            };
        }

        // Check command-based activity
        let activity_type = match cmd.to_lowercase().as_str() {
            "vim" | "nvim" | "nano" | "emacs" | "code" | "hx" | "helix" => ActivityType::Editing,
            "cargo" | "rustc" | "make" | "cmake" | "gcc" | "clang" | "npm" | "yarn" | "pnpm" | "go" | "tsc" => {
                if lower_content.contains("test") || lower_content.contains("testing") {
                    ActivityType::Testing
                } else {
                    ActivityType::Building
                }
            }
            "pytest" | "jest" | "mocha" | "rspec" | "go test" => ActivityType::Testing,
            "git" => ActivityType::GitOperation,
            "bash" | "zsh" | "fish" | "sh" => {
                // Check if at prompt or running something
                let lines: Vec<&str> = content.lines().collect();
                if let Some(last) = lines.last() {
                    if last.contains("$") || last.contains("❯") || last.contains(">") {
                        ActivityType::ShellPrompt
                    } else {
                        ActivityType::Running
                    }
                } else {
                    ActivityType::Idle
                }
            }
            _ => {
                if cmd.is_empty() {
                    ActivityType::Idle
                } else {
                    ActivityType::Running
                }
            }
        };

        let description = match activity_type {
            ActivityType::Editing => format!("Editing with {}", cmd),
            ActivityType::Building => format!("Building with {}", cmd),
            ActivityType::Testing => format!("Running tests with {}", cmd),
            ActivityType::GitOperation => "Git operation".to_string(),
            ActivityType::Running => format!("Running {}", cmd),
            ActivityType::ShellPrompt => "At shell prompt".to_string(),
            ActivityType::Idle => "Idle".to_string(),
            ActivityType::Error => format!("Errors in {}", cmd),
        };

        Activity {
            pane_id: pane.id.clone(),
            activity_type,
            description,
        }
    }

    /// Generate a human-readable summary
    fn generate_summary(&self, windows: &[WindowInfo], activities: &[Activity], has_errors: bool) -> String {
        let total_panes: usize = windows.iter().map(|w| w.panes.len()).sum();
        let editing: Vec<_> = activities.iter().filter(|a| a.activity_type == ActivityType::Editing).collect();
        let building: Vec<_> = activities.iter().filter(|a| a.activity_type == ActivityType::Building).collect();
        let testing: Vec<_> = activities.iter().filter(|a| a.activity_type == ActivityType::Testing).collect();

        let mut parts = Vec::new();

        parts.push(format!("{} window(s), {} pane(s)", windows.len(), total_panes));

        if !editing.is_empty() {
            parts.push(format!("{} editing", editing.len()));
        }
        if !building.is_empty() {
            parts.push(format!("{} building", building.len()));
        }
        if !testing.is_empty() {
            parts.push(format!("{} testing", testing.len()));
        }
        if has_errors {
            parts.push("⚠ errors detected".to_string());
        }

        parts.join(" | ")
    }

    /// Log thoughts about the session (for now, just tracing)
    fn log_thoughts(&self, analysis: &SessionAnalysis) {
        let mood_emoji = match analysis.mood {
            Mood::Neutral => "😐",
            Mood::Happy => "😊",
            Mood::Curious => "🤔",
            Mood::Concerned => "😟",
            Mood::Excited => "🤩",
        };

        tracing::info!(
            "{} Session thoughts: {}",
            mood_emoji,
            analysis.summary
        );

        for activity in &analysis.activities {
            tracing::debug!(
                "  [{}] {:?}: {}",
                activity.pane_id,
                activity.activity_type,
                activity.description
            );
        }

        if !analysis.errors.is_empty() {
            tracing::warn!("Detected errors:");
            for err in &analysis.errors {
                tracing::warn!("  {}", err);
            }
        }
    }

    /// Get the current session context
    pub fn context(&self) -> Option<&SessionContext> {
        self.session_context.as_ref()
    }

    /// Get the current mood
    pub fn mood(&self) -> Mood {
        self.session_context
            .as_ref()
            .map(|c| c.analysis.mood.clone())
            .unwrap_or_default()
    }

    /// Check if content contains an error pattern
    pub fn has_error(&self) -> bool {
        self.session_context
            .as_ref()
            .map(|c| !c.analysis.errors.is_empty())
            .unwrap_or(false)
    }

    /// Clear the session
    pub fn clear(&mut self) {
        self.session = None;
        self.cached_content = None;
        self.session_context = None;
        self.last_refresh = None;
    }
}

/// Helper to convert empty strings to None
fn non_empty(s: &str) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

impl Default for TmuxMonitor {
    fn default() -> Self {
        Self::new()
    }
}

/// Information about a tmux pane
#[derive(Debug, Clone)]
pub struct PaneInfo {
    /// Pane ID (e.g., %0, %1)
    pub id: String,
    /// Pane width in columns
    pub width: u32,
    /// Pane height in rows
    pub height: u32,
    /// Whether this pane is active
    pub active: bool,
    /// Current command running in the pane
    pub current_command: Option<String>,
    /// Current working directory
    pub current_path: Option<String>,
    /// Pane title
    pub title: Option<String>,
    /// Captured pane content (visible text)
    pub content: Option<String>,
    /// Pane index within window
    pub index: u32,
}
