use async_trait::async_trait;
use std::path::PathBuf;

use super::format::{self, ToolFormat};
use super::fs::{parse_frontmatter, DisableStrategy, FsConnector};
use super::traits::{Connector, ConnectorError, RawSkill};
use crate::core::skill::{Frontmatter, Skill, ToolKind};

/// Connector for ZCode skills.
/// ZCode stores skills at `~/.agents/skills/<name>/SKILL.md`.
pub struct ZCodeConnector {
    fs: FsConnector,
}

impl ZCodeConnector {
    /// Create a new ZCode connector with default directories.
    pub fn new(unified_dir: Option<PathBuf>) -> Self {
        let home = super::fs::home_dir();
        let mut dirs = vec![home.join(".agents").join("skills")];

        // Plugin cache: each plugin has its own skills/ subdir.
        let plugin_cache = home
            .join(".zcode")
            .join("cli")
            .join("plugins")
            .join("cache")
            .join("zcode-plugins-official");
        if plugin_cache.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&plugin_cache) {
                for entry in entries.flatten() {
                    let plugin_dir = entry.path();
                    if !plugin_dir.is_dir() {
                        continue;
                    }
                    if let Ok(ver_entries) = std::fs::read_dir(&plugin_dir) {
                        for ver_entry in ver_entries.flatten() {
                            let skills_dir = ver_entry.path().join("skills");
                            if skills_dir.is_dir() {
                                dirs.push(skills_dir);
                            }
                        }
                    }
                }
            }
        }

        if let Some(u) = unified_dir {
            Self {
                fs: FsConnector::with_unified_dir(dirs, DisableStrategy::DotPrefix, u, ToolKind::ZCode.key()),
            }
        } else {
            Self {
                fs: FsConnector::new(dirs, DisableStrategy::DotPrefix),
            }
        }
    }

    /// Create with custom directories.
    pub fn with_dirs(dirs: Vec<PathBuf>) -> Self {
        Self {
            fs: FsConnector::new(dirs, DisableStrategy::DotPrefix),
        }
    }
}

#[async_trait]
impl Connector for ZCodeConnector {
    fn tool_kind(&self) -> ToolKind {
        ToolKind::ZCode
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
        format::to_tool_format(skill, ToolFormat::Standard)
    }

    fn parse_frontmatter(&self, raw_yaml: &str) -> Result<Frontmatter, ConnectorError> {
        parse_frontmatter(raw_yaml)
    }
}
