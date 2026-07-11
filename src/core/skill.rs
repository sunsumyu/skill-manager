use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

/// Which AI coding tool a skill belongs to or targets.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolKind {
    ZCode,
    Antigravity,
    ClaudeCode,
    CodexCli,
    Custom(String),
}

impl ToolKind {
    pub fn all_builtin() -> Vec<ToolKind> {
        vec![
            ToolKind::ZCode,
            ToolKind::Antigravity,
            ToolKind::ClaudeCode,
            ToolKind::CodexCli,
        ]
    }

    pub fn display_name(&self) -> &str {
        match self {
            ToolKind::ZCode => "ZCode",
            ToolKind::Antigravity => "Antigravity",
            ToolKind::ClaudeCode => "Claude Code",
            ToolKind::CodexCli => "Codex CLI",
            ToolKind::Custom(name) => name.as_str(),
        }
    }

    pub fn short_name(&self) -> &str {
        match self {
            ToolKind::ZCode => "ZC",
            ToolKind::Antigravity => "AG",
            ToolKind::ClaudeCode => "CC",
            ToolKind::CodexCli => "CX",
            ToolKind::Custom(name) => name,
        }
    }
}

impl fmt::Display for ToolKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.display_name())
    }
}

impl FromStr for ToolKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "zcode" | "zc" => Ok(ToolKind::ZCode),
            "antigravity" | "ag" => Ok(ToolKind::Antigravity),
            "claude" | "claude code" | "cc" => Ok(ToolKind::ClaudeCode),
            "codex" | "codex cli" | "cx" => Ok(ToolKind::CodexCli),
            other => Ok(ToolKind::Custom(other.to_string())),
        }
    }
}

/// Sync status for cross-machine tracking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncStatus {
    /// Not yet tracked by sync.
    Untracked,
    /// Synced (match with remote).
    Synced,
    /// Local changes not yet pushed.
    LocalChanges,
    /// Remote has newer version.
    RemoteChanges,
    /// Conflict between local and remote.
    Conflict,
}

impl fmt::Display for SyncStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncStatus::Untracked => write!(f, "○"),
            SyncStatus::Synced => write!(f, "✓"),
            SyncStatus::LocalChanges => write!(f, "▲"),
            SyncStatus::RemoteChanges => write!(f, "▼"),
            SyncStatus::Conflict => write!(f, "⚠"),
        }
    }
}

/// Unified YAML frontmatter parsed from a SKILL.md.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Frontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub risk: Option<String>,
    pub source: Option<String>,
    pub date_added: Option<String>,
    pub tags: Option<Vec<String>>,
    pub author: Option<String>,
    pub when_to_use: Option<String>,
    /// Whether this skill is user-invocable (shown in slash menu)
    pub user_invocable: Option<bool>,
    /// Whether model-invocation is disabled
    pub disable_model_invocation: Option<bool>,
    /// Tool-specific raw fields preserved
    pub raw: std::collections::HashMap<String, serde_json::Value>,
}

/// The unified skill representation across all tools.
#[derive(Debug, Clone)]
pub struct Skill {
    /// Name (directory name / command name).
    pub name: String,
    /// Human-readable description.
    pub description: String,
    /// Which tool this skill was discovered from.
    pub source_tool: ToolKind,
    /// Absolute path to the SKILL.md file.
    pub source_path: PathBuf,
    /// Parsed frontmatter metadata.
    pub frontmatter: Frontmatter,
    /// Full markdown body (after frontmatter).
    pub body: String,
    /// Tags derived from frontmatter.
    pub tags: Vec<String>,
    /// Whether the skill is currently enabled on its source tool.
    pub enabled: bool,
    /// Cross-machine sync status.
    pub sync_status: SyncStatus,
}

impl Skill {
    /// Check if this skill contains `query` string (case-insensitive search).
    pub fn matches(&self, query: &str) -> bool {
        let q = query.to_lowercase();
        self.name.to_lowercase().contains(&q)
            || self.description.to_lowercase().contains(&q)
            || self.tags.iter().any(|t| t.to_lowercase().contains(&q))
            || self
                .frontmatter
                .category
                .as_deref()
                .map_or(false, |c| c.to_lowercase().contains(&q))
    }

    /// A one-line summary for list display.
    pub fn summary(&self) -> String {
        let desc = if self.description.len() > 60 {
            format!("{}...", &self.description[..57])
        } else {
            self.description.clone()
        };
        format!("{} [{}] {}", self.name, self.source_tool.short_name(), desc)
    }
}
