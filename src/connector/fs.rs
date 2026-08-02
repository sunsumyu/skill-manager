use std::path::PathBuf;
use tracing::debug;

use super::traits::{ConnectorError, RawSkill};
use crate::core::skill::{Frontmatter, Skill};

/// Strategy for disabling a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisableStrategy {
    /// Rename directory to `.name` (hidden prefix).
    DotPrefix,
    /// Rename directory to `name.disabled`.
    DisabledSuffix,
}

/// File-system based skill connector with common operations.
#[derive(Debug, Clone)]
pub struct FsConnector {
    pub skill_dirs: Vec<PathBuf>,
    pub disable_strategy: DisableStrategy,
    /// Unified skills directory (shared pool). When set, install/uninstall
    /// operations target this directory instead of the tool-specific directory.
    pub unified_dir: Option<PathBuf>,
    /// Tool key that namespaces this connector's unified directory
    /// (`unified_dir/<tool_key>/`). Used to keep each tool's copies separate.
    pub tool_key: Option<String>,
}

impl FsConnector {
    pub fn new(skill_dirs: Vec<PathBuf>, disable_strategy: DisableStrategy) -> Self {
        Self {
            skill_dirs,
            disable_strategy,
            unified_dir: None,
            tool_key: None,
        }
    }

    pub fn with_unified_dir(
        skill_dirs: Vec<PathBuf>,
        disable_strategy: DisableStrategy,
        unified_dir: PathBuf,
        tool_key: String,
    ) -> Self {
        Self {
            skill_dirs,
            disable_strategy,
            unified_dir: Some(unified_dir),
            tool_key: Some(tool_key),
        }
    }

    pub fn primary_dir(&self) -> PathBuf {
        match (&self.unified_dir, &self.tool_key) {
            (Some(dir), Some(key)) => dir.join(key),
            _ => self.skill_dirs[0].clone(),
        }
    }

    /// Discover all skills from all configured directories.
    /// Includes disabled skills (they will be shown in the list but marked as disabled).
    pub async fn discover(&self) -> Result<Vec<RawSkill>, ConnectorError> {
        let mut skills = Vec::new();
        let mut dirs: Vec<PathBuf> = self.skill_dirs.clone();
        // Scan this tool's unified namespace (per-tool subdirectory)
        if let (Some(ref unified), Some(ref key)) = (&self.unified_dir, &self.tool_key) {
            dirs.push(unified.join(key));
        }

        for dir in &dirs {
            if !dir.exists() {
                continue;
            }

            let entries = match std::fs::read_dir(dir) {
                Ok(e) => e,
                Err(e) => {
                    debug!("Failed to read dir {:?}: {}", dir, e);
                    continue;
                }
            };

            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }

                let file_name = path.file_name().unwrap_or_default().to_string_lossy();

                // Skip hidden/system directories (but not disabled skill directories)
                if file_name.starts_with('.') && !self.is_disabled_name(&file_name) {
                    continue;
                }

                let skill_file = path.join("SKILL.md");
                if !skill_file.exists() {
                    continue;
                }

                // Get the original skill name (strip disable prefix/suffix)
                let name = self.get_original_name(&file_name);

                let content = match std::fs::read_to_string(&skill_file) {
                    Ok(c) => c,
                    Err(e) => {
                        debug!("Failed to read {:?}: {}", skill_file, e);
                        continue;
                    }
                };

                skills.push(RawSkill {
                    name,
                    source_path: skill_file,
                    raw_content: content,
                });
            }
        }

        // Sort by name to maintain stable order regardless of enable/disable state
        skills.sort_by(|a, b| a.name.cmp(&b.name));

        Ok(skills)
    }

    /// Check if a directory name represents a disabled skill.
    fn is_disabled_name(&self, name: &str) -> bool {
        name.starts_with('.') || name.ends_with(".disabled")
    }

    /// Get the original skill name from a directory name (strip disable prefix/suffix).
    fn get_original_name(&self, dir_name: &str) -> String {
        if dir_name.starts_with('.') {
            dir_name[1..].to_string()
        } else if let Some(pos) = dir_name.rfind(".disabled") {
            dir_name[..pos].to_string()
        } else {
            dir_name.to_string()
        }
    }

    /// Install a skill by writing content to the primary directory.
    pub async fn install(&self, skill: &Skill, content: &str) -> Result<(), ConnectorError> {
        let target_dir = self.primary_dir().join(&skill.name);
        let target_file = target_dir.join("SKILL.md");

        if target_file.exists() {
            return Err(ConnectorError::AlreadyExists(skill.name.clone()));
        }

        std::fs::create_dir_all(&target_dir)?;
        std::fs::write(&target_file, content)?;
        debug!("Installed skill '{}' to {:?}", skill.name, self.primary_dir());
        Ok(())
    }

    /// Uninstall a skill by removing its directory from the primary directory.
    pub async fn uninstall(&self, name: &str) -> Result<(), ConnectorError> {
        let target_dir = self.primary_dir().join(name);
        if !target_dir.exists() {
            return Err(ConnectorError::NotFound(name.to_string()));
        }
        std::fs::remove_dir_all(&target_dir)?;
        Ok(())
    }

    /// Enable or disable a skill by renaming its directory.
    /// Searches all configured directories (including unified_dir).
    /// Tries both disable strategies to handle skills from different tools.
    pub async fn set_enabled(&self, name: &str, enabled: bool) -> Result<(), ConnectorError> {
        let mut found = false;
        
        for dir in self.all_dirs() {
            // Try both disable strategies
            let strategies = [
                (DisableStrategy::DotPrefix, dir.join(format!(".{}", name)), dir.join(name)),
                (DisableStrategy::DisabledSuffix, dir.join(format!("{}.disabled", name)), dir.join(name)),
            ];
            
            if enabled {
                // Enable: look for disabled version and rename to normal
                for (_, disabled_path, normal_path) in &strategies {
                    if !normal_path.exists() && disabled_path.exists() {
                        std::fs::rename(disabled_path, normal_path)?;
                        found = true;
                        break;
                    }
                }
            } else {
                // Disable: look for normal version and rename to disabled
                for (strategy, disabled_path, normal_path) in &strategies {
                    // Only use the strategy that matches this connector's setting
                    if *strategy == self.disable_strategy && normal_path.exists() {
                        std::fs::rename(normal_path, disabled_path)?;
                        found = true;
                        break;
                    }
                }
            }
            
            if found {
                break;
            }
        }
        
        if !found {
            return Err(ConnectorError::NotFound(name.to_string()));
        }
        Ok(())
    }

    /// Check if a skill is installed (enabled or disabled) in any directory.
    pub fn is_installed(&self, name: &str) -> bool {
        for dir in self.all_dirs() {
            let target_dir = dir.join(name);
            let disabled = self.disabled_path_in_dir(name, &dir);
            if target_dir.exists() || disabled.exists() {
                return true;
            }
        }
        false
    }

    /// Get all directories to search (skill_dirs + unified_dir if present).
    fn all_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = self.skill_dirs.clone();
        if let (Some(ref unified), Some(ref key)) = (&self.unified_dir, &self.tool_key) {
            dirs.push(unified.join(key));
        }
        dirs
    }

    /// Get the disabled path for a skill in a specific directory.
    fn disabled_path_in_dir(&self, name: &str, dir: &PathBuf) -> PathBuf {
        match self.disable_strategy {
            DisableStrategy::DotPrefix => dir.join(format!(".{}", name)),
            DisableStrategy::DisabledSuffix => {
                dir.join(format!("{}.disabled", name))
            }
        }
    }

    /// Add an additional directory for discovery.
    pub fn add_dir(&mut self, dir: PathBuf) {
        self.skill_dirs.push(dir);
    }
}

/// Get the user's home directory.
pub fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// Parse YAML frontmatter into unified Frontmatter.
/// Supports both kebab-case and snake_case for field names.
pub fn parse_frontmatter(raw_yaml: &str) -> Result<Frontmatter, ConnectorError> {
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
            "category" => fm.category = value.as_str().map(|s| s.to_string()),
            "risk" => fm.risk = value.as_str().map(|s| s.to_string()),
            "source" => fm.source = value.as_str().map(|s| s.to_string()),
            "date_added" => fm.date_added = value.as_str().map(|s| s.to_string()),
            "when_to_use" => fm.when_to_use = value.as_str().map(|s| s.to_string()),
            "author" => fm.author = value.as_str().map(|s| s.to_string()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn create_test_skill(path: &PathBuf, content: &str) {
        fs::create_dir_all(path).unwrap();
        fs::write(path.join("SKILL.md"), content).unwrap();
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skill-manager-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()));
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_discover_skills() {
        let dir = temp_dir().join("discover");
        fs::create_dir_all(&dir).unwrap();
        
        create_test_skill(&dir.join("test-skill"), "---\nname: test-skill\ndescription: A test skill\n---\n# Test\n");
        create_test_skill(&dir.join("another-skill"), "---\nname: another-skill\ndescription: Another test skill\n---\n# Another\n");

        let connector = FsConnector::new(vec![dir], DisableStrategy::DisabledSuffix);
        let result = tokio::runtime::Runtime::new().unwrap().block_on(async {
            connector.discover().await
        }).unwrap();
        
        assert_eq!(result.len(), 2);
        let names: Vec<_> = result.iter().map(|s| &s.name).collect();
        assert!(names.iter().any(|n| n.as_str() == "test-skill"));
        assert!(names.iter().any(|n| n.as_str() == "another-skill"));
    }

    #[test]
    fn test_install_and_uninstall() {
        let dir = temp_dir().join("install");
        fs::create_dir_all(&dir).unwrap();

        let connector = FsConnector::new(vec![dir.clone()], DisableStrategy::DisabledSuffix);
        let skill = Skill {
            name: "my-skill".to_string(),
            description: "My test skill".to_string(),
            source_tool: crate::core::skill::ToolKind::ZCode,
            source_path: PathBuf::from("/tmp/test"),
            frontmatter: crate::core::skill::Frontmatter::default(),
            body: "# Hello".to_string(),
            tags: vec![],
            enabled: true,
            sync_status: crate::core::skill::SyncStatus::Untracked,
        };

        let content = "---\nname: my-skill\n---\n# Hello\n";
        
        // Install
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            connector.install(&skill, content).await.unwrap();
        });
        
        assert!(dir.join("my-skill").join("SKILL.md").exists());
        
        // Uninstall
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            connector.uninstall("my-skill").await.unwrap();
        });
        
        assert!(!dir.join("my-skill").exists());
    }

    #[test]
    fn test_enable_disable() {
        let dir = temp_dir().join("toggle");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(dir.join("my-skill")).unwrap();
        fs::write(dir.join("my-skill").join("SKILL.md"), "test").unwrap();

        let connector = FsConnector::new(vec![dir.clone()], DisableStrategy::DisabledSuffix);
        
        // Disable
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            connector.set_enabled("my-skill", false).await.unwrap();
        });
        
        assert!(dir.join("my-skill.disabled").exists());
        assert!(!dir.join("my-skill").exists());
        
        // Enable
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            connector.set_enabled("my-skill", true).await.unwrap();
        });
        
        assert!(dir.join("my-skill").exists());
        assert!(!dir.join("my-skill.disabled").exists());
    }

    #[test]
    fn test_parse_frontmatter_preserve_raw() {
        let yaml = r#"name: test-skill
description: A test skill
category: test
when_to_use: Use when testing
user-invocable: true
disable-model-invocation: false
unknown_field:
  nested: value
  number: 42
"#;
        
        let fm = parse_frontmatter(yaml).unwrap();
        
        assert_eq!(fm.name, Some("test-skill".to_string()));
        assert_eq!(fm.description, Some("A test skill".to_string()));
        assert_eq!(fm.category, Some("test".to_string()));
        assert_eq!(fm.when_to_use, Some("Use when testing".to_string()));
        assert_eq!(fm.user_invocable, Some(true));
        assert_eq!(fm.disable_model_invocation, Some(false));
        
        // Check raw fields are preserved
        assert!(fm.raw.contains_key("unknown_field"));
        let raw_json = fm.raw.get("unknown_field").unwrap();
        assert_eq!(raw_json["nested"], "value");
        assert_eq!(raw_json["number"], 42);
    }

    #[test]
    fn test_parse_frontmatter_kebab_case() {
        let yaml = r#"name: test-skill
disable-model-invocation: true
user-invocable: false
"#;
        
        let fm = parse_frontmatter(yaml).unwrap();
        
        assert_eq!(fm.disable_model_invocation, Some(true));
        assert_eq!(fm.user_invocable, Some(false));
    }

    #[test]
    fn test_unified_dir_per_tool_isolation() {
        let base = temp_dir();
        let unified = base.join("unified");
        let c1 = FsConnector::with_unified_dir(vec![], DisableStrategy::DotPrefix, unified.clone(), "zcode".into());
        let c2 = FsConnector::with_unified_dir(vec![], DisableStrategy::DisabledSuffix, unified.clone(), "claude-code".into());

        let content = "---\nname: my-skill\n---\n# Body\n";
        let skill = Skill {
            name: "my-skill".to_string(),
            description: "test".to_string(),
            source_tool: crate::core::skill::ToolKind::ZCode,
            source_path: PathBuf::from("/tmp/my-skill/SKILL.md"),
            frontmatter: crate::core::skill::Frontmatter::default(),
            body: "# Body".to_string(),
            tags: vec![],
            enabled: true,
            sync_status: crate::core::skill::SyncStatus::Untracked,
        };

        // 装到两个工具互不冲突
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            c1.install(&skill, content).await.unwrap();
            c2.install(&skill, content).await.unwrap();
        });

        let zcode_file = unified.join("zcode").join("my-skill").join("SKILL.md");
        let claude_file = unified.join("claude-code").join("my-skill").join("SKILL.md");
        assert!(zcode_file.exists(), "zcode copy must exist at {}", zcode_file.display());
        assert!(claude_file.exists(), "claude-code copy must exist at {}", claude_file.display());

        // 各自 discover 只见自己的命名空间（列表不重复）
        let d1 = tokio::runtime::Runtime::new().unwrap().block_on(async { c1.discover().await.unwrap() });
        let d2 = tokio::runtime::Runtime::new().unwrap().block_on(async { c2.discover().await.unwrap() });
        assert_eq!(d1.len(), 1, "zcode sees only its own namespace");
        assert_eq!(d2.len(), 1, "claude-code sees only its own namespace");

        // 卸载一个工具，另一个副本仍在
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            c2.uninstall("my-skill").await.unwrap();
        });
        assert!(!claude_file.exists());
        assert!(zcode_file.exists(), "zcode copy survives claude-code uninstall");
    }
}
