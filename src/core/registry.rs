use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info};

use crate::connector::antigravity::AntigravityConnector;
use crate::connector::claude::ClaudeConnector;
use crate::connector::codex::CodexConnector;
use crate::connector::format::split_frontmatter;
use crate::connector::traits::{Connector, ConnectorError, RawSkill};
use crate::connector::zcode::ZCodeConnector;
use crate::core::skill::{Skill, ToolKind};
use crate::config::Config;

/// Registry scans and manages all discovered skills from all connectors.
pub struct Registry {
    /// All connectors registered.
    connectors: Vec<Arc<dyn Connector>>,
    /// Discovered skills cache: tool -> list of skills.
    skills: RwLock<HashMap<ToolKind, Vec<Skill>>>,
}

impl Registry {
    /// Create a new registry with default built-in connectors.
    pub fn new(config: &Config) -> Self {
        let mut connectors: Vec<Arc<dyn Connector>> = Vec::new();

        // Unified skill directory (shared pool)
        let unified_dir = if config.use_unified_dir {
            Some(config.unified_skills_dir.clone())
        } else {
            None
        };

        // Built-in connectors
        connectors.push(Arc::new(ZCodeConnector::new(unified_dir.clone())));
        connectors.push(Arc::new(AntigravityConnector::new(unified_dir.clone())));
        connectors.push(Arc::new(ClaudeConnector::new(unified_dir.clone())));
        connectors.push(Arc::new(CodexConnector::new(unified_dir.clone())));

        // Custom connectors from config (no unified dir for custom)
        for custom in &config.custom_tools {
            let dirs: Vec<PathBuf> = custom
                .skill_dirs
                .iter()
                .map(|d| shellexpand(d))
                .collect();
            match custom.frontmatter_schema.as_deref() {
                Some("claude") => {
                    connectors.push(Arc::new(ClaudeConnector::with_dirs(dirs)));
                }
                Some("codex") | Some("minimal") => {
                    connectors.push(Arc::new(CodexConnector::with_dirs(dirs)));
                }
                _ => {
                    connectors.push(Arc::new(ZCodeConnector::with_dirs(dirs)));
                }
            }
        }

        Self {
            connectors,
            skills: RwLock::new(HashMap::new()),
        }
    }

    /// Discover all skills from all connectors.
    pub async fn discover_all(&self) -> Result<Vec<Skill>, ConnectorError> {
        let mut all_skills = Vec::new();
        let mut cache = self.skills.write().await;
        cache.clear();

        for connector in &self.connectors {
            let tool = connector.tool_kind();
            let raw_skills = match connector.discover().await {
                Ok(s) => s,
                Err(e) => {
                    debug!("Connector {} discovery error: {}", tool, e);
                    continue;
                }
            };

            let mut tool_skills = Vec::new();
            for raw in raw_skills {
                match parse_and_build(connector.as_ref(), &raw) {
                    Ok(skill) => tool_skills.push(skill),
                    Err(e) => {
                        debug!("Failed to parse skill '{}': {}", raw.name, e);
                        continue;
                    }
                }
            }

            info!("Discovered {} skills from {}", tool_skills.len(), tool);
            let tool_key = tool.clone();
            cache.insert(tool_key, tool_skills.clone());
            all_skills.extend(tool_skills);
        }

        Ok(all_skills)
    }

    /// Get cached skills for a specific tool.
    pub async fn get_skills(&self, tool: &ToolKind) -> Vec<Skill> {
        self.skills
            .read()
            .await
            .get(tool)
            .cloned()
            .unwrap_or_default()
    }

    /// Get all cached skills.
    pub async fn get_all_skills(&self) -> Vec<Skill> {
        let cache = self.skills.read().await;
        cache.values().flat_map(|v| v.clone()).collect()
    }

    /// Get a connector by tool kind.
    pub fn get_connector(&self, tool: &ToolKind) -> Option<Arc<dyn Connector>> {
        self.connectors
            .iter()
            .find(|c| &c.tool_kind() == tool)
            .cloned()
    }

    /// Get all available tools (connectors).
    pub fn get_tools(&self) -> Vec<ToolKind> {
        self.connectors.iter().map(|c| c.tool_kind()).collect()
    }
}

/// Parse raw SKILL.md content and build a Skill.
fn parse_and_build(connector: &dyn Connector, raw: &RawSkill) -> Result<Skill, ConnectorError> {
    // Extract frontmatter between --- markers
    let (fm_str, _body) = split_frontmatter(&raw.raw_content);

    let frontmatter = match fm_str {
        Some(fm) if !fm.is_empty() => connector.parse_frontmatter(fm)?,
        _ => crate::core::skill::Frontmatter::default(),
    };

    let mut skill = connector.parse_skill(raw, frontmatter)?;

    // Populate tags
    if let Some(tags) = &skill.frontmatter.tags {
        skill.tags = tags.clone();
    }

    // Check if skill is enabled by checking if source dir is disabled
    let parent = skill.source_path.parent().unwrap_or(&skill.source_path);
    let dir_name = parent.file_name().unwrap_or_default().to_string_lossy();
    // Disabled if: starts with '.' (DotPrefix) or ends with '.disabled' (DisabledSuffix)
    skill.enabled = !dir_name.starts_with('.') && !dir_name.ends_with(".disabled");

    Ok(skill)
}

/// Expand `~` to home directory.
fn shellexpand(path: &str) -> PathBuf {
    if path.starts_with("~/") || path == "~" {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".to_string());
        let rest = path.trim_start_matches("~/");
        if rest.is_empty() {
            PathBuf::from(home)
        } else {
            PathBuf::from(home).join(rest)
        }
    } else {
        PathBuf::from(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn create_skill_file(path: &PathBuf, content: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn temp_dir() -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = format!(
            "skill-manager-registry-test-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().join(unique);
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap_or(());
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn skill_content(name: &str) -> String {
        format!(
            "---\nname: {}\ndescription: Test skill {}\n---\n# Test\n",
            name, name
        )
    }

    #[tokio::test]
    async fn test_registry_discover_all() {
        let base = temp_dir();
        let zcode_dir = base.join("zcode").join("skills");
        let ag_dir = base.join("autohand").join("skills");
        let unified_dir = base.join("unified").join("skills");

        // Create test skills
        create_skill_file(&zcode_dir.join("zcode-skill").join("SKILL.md"), &skill_content("zcode-skill"));
        create_skill_file(&ag_dir.join("ag-skill").join("SKILL.md"), &skill_content("ag-skill"));
        create_skill_file(&unified_dir.join("zcode").join("unified-skill").join("SKILL.md"), &skill_content("unified-skill"));

        let config = Config {
            sync_repo_path: base.join("repo"),
            db_path: base.join("skills.db"),
            git_remote_url: None,
            ssh_key_path: None,
            auto_scan_interval_secs: 30,
            custom_tools: vec![],
            unified_skills_dir: unified_dir.clone(),
            use_unified_dir: true,
        };

        let registry = Registry::new(&config);
        let skills = registry.discover_all().await.unwrap();

        // Should find all skills from all connectors
        assert!(!skills.is_empty(), "Should discover at least some skills");
        
        // ZCode should discover from unified_dir too
        let zcode_skills: Vec<_> = skills.iter().filter(|s| s.source_tool == ToolKind::ZCode).collect();
        let ag_skills: Vec<_> = skills.iter().filter(|s| s.source_tool == ToolKind::Antigravity).collect();
        let claude_skills: Vec<_> = skills.iter().filter(|s| s.source_tool == ToolKind::ClaudeCode).collect();
        let codex_skills: Vec<_> = skills.iter().filter(|s| s.source_tool == ToolKind::CodexCli).collect();
        
        // Only ZCode should see its own unified namespace (per-tool subdirectory)
        let claude_has_unified = claude_skills.iter().any(|s| s.name == "unified-skill");
        let codex_has_unified = codex_skills.iter().any(|s| s.name == "unified-skill");
        
        // ZCode should discover from both zcode_dir and its own unified namespace
        let zcode_has_direct = zcode_skills.iter().any(|s| s.name == "zcode-skill");
        let zcode_has_unified = zcode_skills.iter().any(|s| s.name == "unified-skill");
        
        assert!(!claude_has_unified, "Claude must NOT see zcode's unified namespace");
        assert!(!codex_has_unified, "Codex must NOT see zcode's unified namespace");
        assert!(zcode_has_unified, "ZCode sees its own unified namespace");
        
        // Clean up
        fs::remove_dir_all(&base).unwrap_or(());
    }

    #[tokio::test]
    async fn test_registry_without_unified_dir() {
        let base = temp_dir();
        let zcode_dir = base.join("zcode").join("skills");
        let ag_dir = base.join("autohand").join("skills");

        // Create test skills only in tool-specific dirs
        create_skill_file(&zcode_dir.join("zcode-skill").join("SKILL.md"), &skill_content("zcode-skill"));
        create_skill_file(&ag_dir.join("ag-skill").join("SKILL.md"), &skill_content("ag-skill"));

        let config = Config {
            sync_repo_path: base.join("repo"),
            db_path: base.join("skills.db"),
            git_remote_url: None,
            ssh_key_path: None,
            auto_scan_interval_secs: 30,
            custom_tools: vec![],
            unified_skills_dir: base.join("nonexistent"),
            use_unified_dir: false,
        };

        let registry = Registry::new(&config);
        let skills = registry.discover_all().await.unwrap();

        // Should still find skills from tool-specific dirs
        assert!(!skills.is_empty(), "Should discover skills from tool-specific dirs");
        
        // Clean up
        fs::remove_dir_all(&base).unwrap_or(());
    }

    #[tokio::test]
    async fn test_skill_body_excludes_frontmatter() {
        let base = temp_dir();
        let zcode_dir = base.join("zcode").join("skills");
        let content = "---\nname: body-skill\ndescription: Body test\n---\n# Real Body\n";
        create_skill_file(&zcode_dir.join("body-skill").join("SKILL.md"), content);
        let config = Config {
            sync_repo_path: base.join("repo"),
            db_path: base.join("skills.db"),
            git_remote_url: None,
            ssh_key_path: None,
            auto_scan_interval_secs: 30,
            custom_tools: vec![crate::config::CustomToolConfig {
                name: "zcode-test".to_string(),
                skill_dirs: vec![zcode_dir.to_string_lossy().to_string()],
                frontmatter_schema: None,
                file_pattern: "SKILL.md".to_string(),
            }],
            unified_skills_dir: base.join("unified"),
            use_unified_dir: false,
        };
        let registry = Registry::new(&config);
        let skills = registry.discover_all().await.unwrap();
        let skill = skills.iter().find(|s| s.name == "body-skill").expect("discovered");
        assert!(!skill.body.contains("---"), "body must not contain frontmatter, got: {}", skill.body);
        assert!(skill.body.contains("# Real Body"), "body must contain the markdown body");
    }
}
