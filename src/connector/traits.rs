use async_trait::async_trait;
use std::path::PathBuf;
use thiserror::Error;

use super::format::split_frontmatter;
use crate::core::skill::{Frontmatter, Skill, ToolKind};

/// Errors that can occur in connector operations.
#[derive(Error, Debug)]
pub enum ConnectorError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Parse error: {0}")]
    Parse(String),
    #[error("YAML error: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("Skill not found: {0}")]
    NotFound(String),
    #[error("Skill already exists: {0}")]
    AlreadyExists(String),
    #[error("{0}")]
    Other(String),
}

/// A raw skill as discovered from filesystem, before full parsing.
#[derive(Debug, Clone)]
pub struct RawSkill {
    pub name: String,
    pub source_path: PathBuf,
    pub raw_content: String,
}

/// Connector trait — each AI coding tool implements this.
#[async_trait]
pub trait Connector: Send + Sync {
    /// Which tool this connector handles.
    fn tool_kind(&self) -> ToolKind;

    /// Discover all skills available for this tool.
    async fn discover(&self) -> Result<Vec<RawSkill>, ConnectorError>;

    /// Install a skill into this tool's skill directory.
    async fn install(&self, skill: &Skill) -> Result<(), ConnectorError>;

    /// Uninstall a skill by name from this tool.
    async fn uninstall(&self, name: &str) -> Result<(), ConnectorError>;

    /// Enable or disable a skill.
    async fn set_enabled(&self, name: &str, enabled: bool) -> Result<(), ConnectorError>;

    /// Check if a skill is installed.
    fn is_installed(&self, name: &str) -> bool;

    /// Translate unified Frontmatter to this tool's specific format.
    fn to_tool_format(&self, skill: &Skill) -> String;

    /// Parse this tool's specific frontmatter format into unified Frontmatter.
    fn parse_frontmatter(&self, raw_yaml: &str) -> Result<Frontmatter, ConnectorError>;

    /// Parse a raw SKILL.md content (frontmatter + body) into a Skill.
    fn parse_skill(
        &self,
        raw: &RawSkill,
        frontmatter: Frontmatter,
    ) -> Result<Skill, ConnectorError> {
        let (_, body) = split_frontmatter(&raw.raw_content);
        Ok(Skill {
            name: frontmatter
                .name
                .clone()
                .unwrap_or_else(|| raw.name.clone()),
            description: frontmatter
                .description
                .clone()
                .unwrap_or_default(),
            source_tool: self.tool_kind(),
            source_path: raw.source_path.clone(),
            frontmatter,
            body: body.to_string(),
            tags: Vec::new(),
            enabled: true,
            sync_status: crate::core::skill::SyncStatus::Untracked,
        })
    }
}
