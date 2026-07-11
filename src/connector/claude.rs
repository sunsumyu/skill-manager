use async_trait::async_trait;
use std::path::PathBuf;
use tracing::debug;

use super::traits::{Connector, ConnectorError, RawSkill};
use crate::core::skill::{Frontmatter, Skill, ToolKind};

/// Connector for Claude Code skills.
/// Claude Code stores skills at `~/.claude/skills/<name>/SKILL.md`
/// and also at project-level `.claude/skills/<name>/SKILL.md`.
pub struct ClaudeConnector {
    /// User-level and project-level directories to scan.
    skill_dirs: Vec<PathBuf>,
}

impl ClaudeConnector {
    /// Create with default directories.
    pub fn new() -> Self {
        let home = dirs_or_default();
        Self {
            skill_dirs: vec![
                home.join(".claude").join("skills"),
                // Project-level is discovered dynamically
            ],
        }
    }

    /// Create with custom directories including project-level.
    pub fn with_dirs(dirs: Vec<PathBuf>) -> Self {
        Self { skill_dirs: dirs }
    }

    /// Add a project-level skill directory.
    pub fn add_project_dir(mut self, project_dir: PathBuf) -> Self {
        self.skill_dirs.push(project_dir.join(".claude").join("skills"));
        self
    }
}

fn dirs_or_default() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[async_trait]
impl Connector for ClaudeConnector {
    fn tool_kind(&self) -> ToolKind {
        ToolKind::ClaudeCode
    }

    async fn discover(&self) -> Result<Vec<RawSkill>, ConnectorError> {
        let mut skills = Vec::new();

        for dir in &self.skill_dirs {
            if !dir.exists() {
                debug!("Claude Code skill dir does not exist: {:?}", dir);
                continue;
            }

            let entries = std::fs::read_dir(dir)?;
            for entry in entries {
                let entry = entry?;
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }

                let skill_file = path.join("SKILL.md");
                if !skill_file.exists() {
                    continue;
                }

                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();

                let content = std::fs::read_to_string(&skill_file)?;
                skills.push(RawSkill {
                    name,
                    source_path: skill_file,
                    raw_content: content,
                });
            }
        }

        debug!("Discovered {} Claude Code skills", skills.len());
        Ok(skills)
    }

    async fn install(&self, skill: &Skill) -> Result<(), ConnectorError> {
        let target_dir = self.skill_dirs[0].join(&skill.name);
        let target_file = target_dir.join("SKILL.md");

        if target_file.exists() {
            return Err(ConnectorError::AlreadyExists(skill.name.clone()));
        }

        std::fs::create_dir_all(&target_dir)?;
        let content = self.to_tool_format(skill);
        std::fs::write(&target_file, content)?;
        debug!("Installed skill '{}' to Claude Code", skill.name);
        Ok(())
    }

    async fn uninstall(&self, name: &str) -> Result<(), ConnectorError> {
        let target_dir = self.skill_dirs[0].join(name);
        if !target_dir.exists() {
            return Err(ConnectorError::NotFound(name.to_string()));
        }
        std::fs::remove_dir_all(&target_dir)?;
        Ok(())
    }

    async fn set_enabled(&self, name: &str, enabled: bool) -> Result<(), ConnectorError> {
        let target_dir = self.skill_dirs[0].join(name);
        if enabled {
            // Re-enable: rename from .name.disabled to name
            let disabled = self.skill_dirs[0].join(format!("{}.disabled", name));
            if disabled.exists() {
                std::fs::rename(&disabled, &target_dir)?;
            }
        } else {
            if target_dir.exists() {
                let disabled = self.skill_dirs[0].join(format!("{}.disabled", name));
                std::fs::rename(&target_dir, &disabled)?;
            }
        }
        Ok(())
    }

    fn is_installed(&self, name: &str) -> bool {
        for dir in &self.skill_dirs {
            if dir.join(name).join("SKILL.md").exists()
                || dir.join(format!("{}.disabled", name)).exists()
            {
                return true;
            }
        }
        false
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
        let parsed: serde_yaml::Value = serde_yaml::from_str(raw_yaml)?;
        let mapping = parsed.as_mapping().ok_or_else(|| {
            ConnectorError::Parse("Frontmatter YAML is not a mapping".to_string())
        })?;

        let mut fm = Frontmatter::default();

        for (key, value) in mapping {
            let k = key.as_str().unwrap_or("");
            match k {
                "name" => fm.name = value.as_str().map(|s| s.to_string()),
                "description" => fm.description = value.as_str().map(|s| s.to_string()),
                "when_to_use" => fm.when_to_use = value.as_str().map(|s| s.to_string()),
                "disable-model-invocation" | "disable_model_invocation" => {
                    fm.disable_model_invocation = value.as_bool()
                }
                "user-invocable" | "user_invocable" => {
                    fm.user_invocable = value.as_bool()
                }
                "tags" => {
                    let tags: Vec<String> = value
                        .as_sequence()
                        .map(|seq| {
                            seq.iter()
                                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    fm.tags = Some(tags);
                }
                _ => {
                    fm.raw
                        .insert(k.to_string(), serde_json::to_value(value).unwrap_or_default());
                }
            }
        }

        Ok(fm)
    }
}
