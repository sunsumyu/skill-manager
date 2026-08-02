use async_trait::async_trait;
use std::path::PathBuf;

use super::fs::{parse_frontmatter, DisableStrategy, FsConnector};
use super::traits::{Connector, ConnectorError, RawSkill};
use crate::core::skill::{Frontmatter, Skill, ToolKind};

/// Connector for Codex CLI skills.
/// Codex stores skills at `~/.agents/skills/<name>/SKILL.md`
/// and `~/.codex/skills/<name>/SKILL.md`.
pub struct CodexConnector {
    fs: FsConnector,
}

impl CodexConnector {
    pub fn new(unified_dir: Option<PathBuf>) -> Self {
        let home = super::fs::home_dir();
        let dirs = vec![
            home.join(".agents").join("skills"),
            home.join(".codex").join("skills"),
        ];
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
        self.fs.add_dir(project_dir.join(".agents").join("skills"));
        self
    }
}

#[async_trait]
impl Connector for CodexConnector {
    fn tool_kind(&self) -> ToolKind {
        ToolKind::CodexCli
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

        if let Some(cat) = &skill.frontmatter.category {
            front.push_str(&format!("category: {}\n", cat));
        }
        if let Some(risk) = &skill.frontmatter.risk {
            front.push_str(&format!("risk: {}\n", risk));
        }
        if let Some(tags) = &skill.frontmatter.tags {
            front.push_str(&format!("tags: [{}]\n", tags.join(", ")));
        }
        // Preserve Codex-specific fields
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
