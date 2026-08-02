use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Configuration for the skill manager.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Path to the sync git repository.
    pub sync_repo_path: PathBuf,
    /// Local SQLite DB path for metadata.
    pub db_path: PathBuf,
    /// Git remote URL for cross-machine sync.
    pub git_remote_url: Option<String>,
    /// SSH key path for Git authentication.
    #[serde(default)]
    pub ssh_key_path: Option<PathBuf>,
    /// Auto-scan interval in seconds (0 = no auto-scan).
    pub auto_scan_interval_secs: u64,
    /// Custom tool connectors.
    #[serde(default)]
    pub custom_tools: Vec<CustomToolConfig>,
    /// Directory for unified skill storage (shared pool).
    #[serde(default = "default_unified_skills_dir")]
    pub unified_skills_dir: PathBuf,
    /// Whether to use unified skill directory as the primary write target.
    #[serde(default)]
    pub use_unified_dir: bool,
}

/// Configuration for a custom tool connector.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomToolConfig {
    /// Display name of the tool.
    pub name: String,
    /// Directories to scan for skills.
    pub skill_dirs: Vec<String>,
    /// Frontmatter schema: "standard", "claude", "codex", "minimal"
    pub frontmatter_schema: Option<String>,
    /// File pattern for skill files (default "SKILL.md").
    #[serde(default = "default_file_pattern")]
    pub file_pattern: String,
}

fn default_file_pattern() -> String {
    "SKILL.md".to_string()
}

fn default_unified_skills_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(&home).join(".skill-manager").join("skills")
}

impl Default for Config {
    fn default() -> Self {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".to_string());

        Self {
            sync_repo_path: PathBuf::from(&home)
                .join(".skill-manager")
                .join("repo"),
            db_path: PathBuf::from(&home)
                .join(".skill-manager")
                .join("skills.db"),
            git_remote_url: None,
            ssh_key_path: None,
            auto_scan_interval_secs: 30,
            custom_tools: Vec::new(),
            unified_skills_dir: default_unified_skills_dir(),
            use_unified_dir: true,
        }
    }
}

impl Config {
    /// Load config from YAML file, or create default.
    pub fn load(path: &PathBuf) -> Self {
        if path.exists() {
            match std::fs::read_to_string(path) {
                Ok(content) => match serde_yaml::from_str::<Config>(&content) {
                    Ok(mut config) => {
                        config.expand_tilde_paths();
                        return config;
                    }
                    Err(e) => {
                        tracing::warn!("Failed to parse config: {}, using defaults", e);
                    }
                },
                Err(e) => {
                    tracing::warn!("Failed to read config: {}, using defaults", e);
                }
            }
        }
        Self::default()
    }

    /// Expand `~` in all path fields (config files commonly use `~`).
    fn expand_tilde_paths(&mut self) {
        use crate::core::utils::expand_tilde;
        self.sync_repo_path = expand_tilde(&self.sync_repo_path.to_string_lossy());
        self.db_path = expand_tilde(&self.db_path.to_string_lossy());
        self.unified_skills_dir = expand_tilde(&self.unified_skills_dir.to_string_lossy());
        if let Some(k) = &mut self.ssh_key_path {
            *k = expand_tilde(&k.to_string_lossy());
        }
    }

    /// Save config to YAML file.
    pub fn save(&self, path: &PathBuf) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = serde_yaml::to_string(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    /// Get default config path.
    pub fn default_path() -> PathBuf {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home).join(".skill-manager").join("config.yaml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_config_file() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("skill-manager-config-test-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap_or(());
        }
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.yaml");
        (path, dir)
    }

    #[test]
    fn test_default_config() {
        let config = Config::default();
        
        assert!(config.sync_repo_path.to_string_lossy().contains(".skill-manager"));
        assert!(config.db_path.to_string_lossy().contains("skills.db"));
        assert_eq!(config.git_remote_url, None);
        assert_eq!(config.ssh_key_path, None);
        assert_eq!(config.auto_scan_interval_secs, 30);
        assert!(config.custom_tools.is_empty());
        assert!(config.use_unified_dir);
        assert!(config.unified_skills_dir.to_string_lossy().contains(".skill-manager"));
    }

    #[test]
    fn test_load_nonexistent_config() {
        let path = PathBuf::from("/tmp/nonexistent-config-12345.yaml");
        let config = Config::load(&path);
        
        // Should return default config
        assert!(config.sync_repo_path.to_string_lossy().contains(".skill-manager"));
    }

    #[test]
    fn test_save_and_load_config() {
        let (path, _dir) = temp_config_file();
        
        let config = Config {
            sync_repo_path: PathBuf::from("/tmp/sync"),
            db_path: PathBuf::from("/tmp/skills.db"),
            git_remote_url: Some("git@github.com:user/repo".to_string()),
            ssh_key_path: Some(PathBuf::from("/tmp/key")),
            auto_scan_interval_secs: 60,
            custom_tools: vec![CustomToolConfig {
                name: "custom".to_string(),
                skill_dirs: vec!["~/.custom/skills".to_string()],
                frontmatter_schema: Some("standard".to_string()),
                file_pattern: "SKILL.md".to_string(),
            }],
            unified_skills_dir: PathBuf::from("/tmp/unified"),
            use_unified_dir: true,
        };
        
        // Save
        config.save(&path).unwrap();
        assert!(path.exists());
        
        // Load
        let loaded = Config::load(&path);
        
        assert_eq!(loaded.sync_repo_path, config.sync_repo_path);
        assert_eq!(loaded.db_path, config.db_path);
        assert_eq!(loaded.git_remote_url, config.git_remote_url);
        assert_eq!(loaded.ssh_key_path, config.ssh_key_path);
        assert_eq!(loaded.auto_scan_interval_secs, config.auto_scan_interval_secs);
        assert_eq!(loaded.custom_tools.len(), 1);
        assert_eq!(loaded.custom_tools[0].name, "custom");
        assert_eq!(loaded.use_unified_dir, true);
        assert_eq!(loaded.unified_skills_dir, PathBuf::from("/tmp/unified"));
    }

    #[test]
    fn test_load_expands_tilde_paths() {
        let (path, _dir) = temp_config_file();
        std::fs::write(
            &path,
            "sync_repo_path: ~/.skill-manager/repo\ndb_path: ~/.skill-manager/skills.db\nunified_skills_dir: ~/.skill-manager/skills\nauto_scan_interval_secs: 30\n",
        )
        .unwrap();
        let config = Config::load(&path);
        let home = crate::core::utils::home_dir();
        assert!(config.sync_repo_path.starts_with(&home), "sync_repo_path must be absolute: {:?}", config.sync_repo_path);
        assert!(config.db_path.starts_with(&home));
        assert!(config.unified_skills_dir.starts_with(&home));
    }
}
