use async_trait::async_trait;
use std::path::PathBuf;

use super::fs::{parse_frontmatter, DisableStrategy, FsConnector};
use super::traits::{Connector, ConnectorError, RawSkill};
use crate::core::skill::{Frontmatter, Skill, ToolKind};

/// Connector for Antigravity skills.
/// Antigravity stores skills at `~/.autohand/skills/<name>/SKILL.md`.
pub struct AntigravityConnector {
    fs: FsConnector,
}

impl AntigravityConnector {
    /// Create a new Antigravity connector with default directories.
    pub fn new(unified_dir: Option<PathBuf>) -> Self {
        let home = super::fs::home_dir();
        let mut dirs = vec![home.join(".autohand").join("skills")];

        // Discover built-in SecureCoder skills from the Antigravity install dir.
        let candidates = [
            PathBuf::from("D:/Program Files/Antigravity"),
            std::env::var("LOCALAPPDATA")
                .map(PathBuf::from)
                .map(|p| p.join("Antigravity"))
                .unwrap_or_else(|_| PathBuf::new()),
            std::env::var("ProgramFiles")
                .map(PathBuf::from)
                .map(|p| p.join("Antigravity"))
                .unwrap_or_else(|_| PathBuf::new()),
        ];

        for base in &candidates {
            if base.as_os_str().is_empty() || !base.is_dir() {
                continue;
            }
            let builtin = base
                .join("resources")
                .join("app")
                .join("extensions")
                .join("securecoder")
                .join("plugins")
                .join("securecoder")
                .join("skills");
            if builtin.is_dir() {
                dirs.push(builtin);
                break;
            }
        }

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
}

#[async_trait]
impl Connector for AntigravityConnector {
    fn tool_kind(&self) -> ToolKind {
        ToolKind::Antigravity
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
        } else {
            front.push_str("category: general\n");
        }
        if let Some(risk) = &skill.frontmatter.risk {
            front.push_str(&format!("risk: {}\n", risk));
        } else {
            front.push_str("risk: safe\n");
        }
        if let Some(src) = &skill.frontmatter.source {
            front.push_str(&format!("source: {}\n", src));
        } else {
            front.push_str("source: community\n");
        }
        if let Some(tags) = &skill.frontmatter.tags {
            front.push_str(&format!("tags: [{}]\n", tags.join(", ")));
        }
        if let Some(date) = &skill.frontmatter.date_added {
            front.push_str(&format!("date_added: \"{}\"\n", date));
        } else {
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            front.push_str(&format!("date_added: \"{}\"\n", today));
        }
        // Preserve tool-specific fields from raw frontmatter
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
