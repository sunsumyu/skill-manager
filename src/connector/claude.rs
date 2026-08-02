use async_trait::async_trait;
use std::path::PathBuf;

use super::fs::{parse_frontmatter, DisableStrategy, FsConnector};
use super::traits::{Connector, ConnectorError, RawSkill};
use crate::core::skill::{Frontmatter, Skill, ToolKind};

/// Connector for Claude Code skills.
/// Claude Code stores skills at `~/.claude/skills/<name>/SKILL.md`.
pub struct ClaudeConnector {
    fs: FsConnector,
}

impl ClaudeConnector {
    pub fn new(unified_dir: Option<PathBuf>) -> Self {
        let home = super::fs::home_dir();
        let dirs = vec![home.join(".claude").join("skills")];
        if let Some(u) = unified_dir {
            Self {
                fs: FsConnector::with_unified_dir(dirs, DisableStrategy::DisabledSuffix, u),
            }
        } else {
            Self {
                fs: FsConnector::new(dirs, DisableStrategy::DisabledSuffix),
            }
        }
    }

    pub fn with_dirs(dirs: Vec<PathBuf>) -> Self {
        Self {
            fs: FsConnector::new(dirs, DisableStrategy::DisabledSuffix),
        }
    }

    pub fn add_project_dir(mut self, project_dir: PathBuf) -> Self {
        self.fs.add_dir(project_dir.join(".claude").join("skills"));
        self
    }
}

#[async_trait]
impl Connector for ClaudeConnector {
    fn tool_kind(&self) -> ToolKind {
        ToolKind::ClaudeCode
    }

    async fn discover(&self) -> Result<Vec<RawSkill>, ConnectorError> {
        self.fs.discover().await
    }

    async fn install(&self, skill: &Skill) -> Result<(), ConnectorError> {
        let content = self.to_tool_format(skill);
        self.fs.install(skill, &content).await
    }

    async fn uninstall(&self, name: &str) -> Result<(), ConnectorError> {
        self.fs.uninstall(name).await
    }

    async fn set_enabled(&self, name: &str, enabled: bool) -> Result<(), ConnectorError> {
        self.fs.set_enabled(name, enabled).await
    }

    fn is_installed(&self, name: &str) -> bool {
        self.fs.is_installed(name)
    }

    fn to_tool_format(&self, skill: &Skill) -> String {
        let mut front = String::new();
        front.push_str("---\n");
        front.push_str(&format!("name: {}\n", skill.name));
        front.push_str(&format!("description: \"{}\"\n", skill.description));

        if let Some(when) = &skill.frontmatter.when_to_use {
            front.push_str(&format!("when_to_use: \"{}\"\n", when));
        }
        if let Some(val) = &skill.frontmatter.disable_model_invocation {
            front.push_str(&format!("disable-model-invocation: {}\n", val));
        }
        if let Some(val) = &skill.frontmatter.user_invocable {
            front.push_str(&format!("user-invocable: {}\n", val));
        }
        // Preserve Claude-specific fields from raw frontmatter
        for (k, v) in &skill.frontmatter.raw {
            if let Ok(s) = serde_yaml::to_string(&v) {
                front.push_str(&format!("{}: {}", k, s.trim()));
                front.push('\n');
            }
        }
        front.push_str("---\n\n");
        front.push_str(&skill.body);
        front
    }

    fn parse_frontmatter(&self, raw_yaml: &str) -> Result<Frontmatter, ConnectorError> {
        parse_frontmatter(raw_yaml)
    }
}
