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
    /// Auto-scan interval in seconds (0 = no auto-scan).
    pub auto_scan_interval_secs: u64,
    /// Custom tool connectors.
    #[serde(default)]
    pub custom_tools: Vec<CustomToolConfig>,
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
            auto_scan_interval_secs: 30,
            custom_tools: Vec::new(),
        }
    }
}

impl Config {
    /// Load config from YAML file, or create default.
    pub fn load(path: &PathBuf) -> Self {
        if path.exists() {
            match std::fs::read_to_string(path) {
                Ok(content) => match serde_yaml::from_str(&content) {
                    Ok(config) => return config,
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
