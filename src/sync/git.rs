use std::path::PathBuf;
use thiserror::Error;
use tracing::{debug, info};

/// Git-based sync engine for cross-machine skill synchronization.
pub struct GitSync {
    /// Path to the local git repository.
    repo_path: PathBuf,
    /// Remote URL (optional).
    remote_url: Option<String>,
}

#[derive(Error, Debug)]
pub enum SyncError {
    #[error("Git error: {0}")]
    Git(#[from] git2::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("No remote configured")]
    NoRemote,
    #[error("Repository not initialized at {0}")]
    NotInitialized(String),
}

impl GitSync {
    /// Create a new Git sync engine.
    pub fn new(repo_path: PathBuf, remote_url: Option<String>) -> Self {
        Self {
            repo_path,
            remote_url,
        }
    }

    /// Initialize the git repository if it doesn't exist.
    pub fn init(&self) -> Result<(), SyncError> {
        if self.repo_path.join(".git").exists() {
            debug!("Git repo already exists at {:?}", self.repo_path);
            return Ok(());
        }

        std::fs::create_dir_all(&self.repo_path)?;
        let repo = git2::Repository::init(&self.repo_path)?;

        // Create initial commit
        let sig = git2::Signature::now("skill-manager", "skill-manager@local")?;
        let tree_id = {
            let mut index = repo.index()?;
            index.write_tree()?
        };
        let tree = repo.find_tree(tree_id)?;
        repo.commit(Some("HEAD"), &sig, &sig, "Initial commit", &tree, &[])?;

        // Set remote if configured
        if let Some(url) = &self.remote_url {
            repo.remote("origin", url)?;
        }

        info!("Initialized skill sync repo at {:?}", self.repo_path);
        Ok(())
    }

    /// Copy skills into the repo and commit.
    pub fn push(&self, skills_dir: &PathBuf) -> Result<(), SyncError> {
        self.ensure_initialized()?;

        // Copy all SKILL.md files from skills_dir into repo
        self.copy_skills_to_repo(skills_dir)?;

        let repo = git2::Repository::open(&self.repo_path)?;
        let mut index = repo.index()?;
        index.add_all(["*"], git2::IndexAddOption::DEFAULT, None)?;
        index.write()?;

        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;
        let parent = repo.head()?.peel_to_commit()?;
        let sig = git2::Signature::now("skill-manager", "skill-manager@local")?;

        let date = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            &format!("sync skills {}", date),
            &tree,
            &[&parent],
        )?;

        // Push to remote if available
        if let Some(url) = &self.remote_url {
            if let Ok(remote) = repo.find_remote("origin") {
                // Check if remote URL matches
                if remote.url().map(|u| u == url.as_str()).unwrap_or(false) {
                    // We'd push, but token/auth is a concern — skip for now
                    info!("Remote configured at {}", url);
                }
            }
        }

        info!("Pushed skills to sync repo");
        Ok(())
    }

    /// Pull skills from the repo (checkout, used after git pull).
    pub fn pull(&self, skills_dir: &PathBuf) -> Result<(), SyncError> {
        self.ensure_initialized()?;

        let repo = git2::Repository::open(&self.repo_path)?;

        // Pull from remote if available
        if let Some(url) = &self.remote_url {
            if let Ok(remote) = repo.find_remote("origin") {
                if remote.url().map(|u| u == url.as_str()).unwrap_or(false) {
                    // Fetch — this is a read-only op; merge strategy is complex
                    // For v0.1, we just log availability
                    info!("Would fetch from remote: {}", url);
                }
            }
        }

        // Copy files from repo back to skills_dir
        self.copy_repo_to_skills(skills_dir)?;

        info!("Pulled skills from sync repo");
        Ok(())
    }

    fn ensure_initialized(&self) -> Result<(), SyncError> {
        if !self.repo_path.join(".git").exists() {
            return Err(SyncError::NotInitialized(
                self.repo_path.to_string_lossy().to_string(),
            ));
        }
        Ok(())
    }

    fn copy_skills_to_repo(&self, skills_dir: &PathBuf) -> Result<(), SyncError> {
        if !skills_dir.exists() {
            return Ok(());
        }

        for entry in std::fs::read_dir(skills_dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }

            let skill_name = path.file_name().unwrap_or_default().to_string_lossy();
            let skill_file = path.join("SKILL.md");
            if !skill_file.exists() {
                continue;
            }

            let target_dir = self.repo_path.join(skill_name.as_ref());
            let target_file = target_dir.join("SKILL.md");
            std::fs::create_dir_all(&target_dir)?;
            std::fs::copy(&skill_file, &target_file)?;
        }

        Ok(())
    }

    fn copy_repo_to_skills(&self, skills_dir: &PathBuf) -> Result<(), SyncError> {
        if !self.repo_path.exists() {
            return Ok(());
        }

        for entry in std::fs::read_dir(&self.repo_path)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }

            // Skip .git
            if path.file_name().map(|n| n == ".git").unwrap_or(false) {
                continue;
            }

            let skill_name = path.file_name().unwrap_or_default().to_string_lossy();
            let skill_file = path.join("SKILL.md");
            if !skill_file.exists() {
                continue;
            }

            let target_dir = skills_dir.join(skill_name.as_ref());
            let target_file = target_dir.join("SKILL.md");
            std::fs::create_dir_all(&target_dir)?;
            std::fs::copy(&skill_file, &target_file)?;
        }

        Ok(())
    }
}
