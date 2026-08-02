use crate::core::utils::truncate_with_ellipsis;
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

    pub fn key(&self) -> String {
        match self {
            ToolKind::ZCode => "zcode".into(),
            ToolKind::Antigravity => "antigravity".into(),
            ToolKind::ClaudeCode => "claude-code".into(),
            ToolKind::CodexCli => "codex-cli".into(),
            ToolKind::Custom(name) => name.clone(),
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
            "claude" | "claude code" | "claude-code" | "cc" => Ok(ToolKind::ClaudeCode),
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
        let desc = truncate_with_ellipsis(&self.description, 60);
        format!("{} [{}] {}", self.name, self.source_tool.short_name(), desc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::str::FromStr;

    #[test]
    fn test_tool_kind_parses_claude_code_alias() {
        assert_eq!(ToolKind::from_str("claude-code").unwrap(), ToolKind::ClaudeCode);
        assert_eq!(ToolKind::from_str("claude code").unwrap(), ToolKind::ClaudeCode);
        assert_eq!(ToolKind::from_str("cc").unwrap(), ToolKind::ClaudeCode);
    }

    #[test]
    fn test_tool_kind_key() {
        assert_eq!(ToolKind::ZCode.key(), "zcode");
        assert_eq!(ToolKind::Antigravity.key(), "antigravity");
        assert_eq!(ToolKind::ClaudeCode.key(), "claude-code");
        assert_eq!(ToolKind::CodexCli.key(), "codex-cli");
        assert_eq!(ToolKind::Custom("cursor".into()).key(), "cursor");
    }

    #[test]
    fn test_summary_multibyte_no_panic() {
        let desc = "中文描述é".repeat(24); // 14 bytes per repeat (12 CJK + 2-byte é), 336 bytes / 120 chars total
        let skill = Skill {
            name: "s".into(),
            description: desc,
            source_tool: ToolKind::ZCode,
            source_path: PathBuf::from("/tmp/s/SKILL.md"),
            frontmatter: Frontmatter::default(),
            body: String::new(),
            tags: vec![],
            enabled: true,
            sync_status: SyncStatus::Untracked,
        };
        let out = skill.summary();
        assert!(out.contains("..."), "summary should end with ellipsis for long text");
    }
}
