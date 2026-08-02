use std::path::PathBuf;
use thiserror::Error;
use tracing::{debug, info, warn};

/// Git-based sync engine for cross-machine skill synchronization.
pub struct GitSync {
    /// Path to the local git repository.
    repo_path: PathBuf,
    /// Remote URL (optional).
    remote_url: Option<String>,
    /// SSH key path for authentication (optional).
    ssh_key_path: Option<PathBuf>,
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
    #[error("Authentication failed: {0}")]
    AuthFailed(String),
    #[error("Merge conflict: {0}")]
    MergeConflict(String),
    #[error("Diverged from remote: local={local}, remote={remote}")]
    Diverged { local: String, remote: String },
    #[error("{0}")]
    Other(String),
}

impl GitSync {
    /// Create a new Git sync engine.
    pub fn new(repo_path: PathBuf, remote_url: Option<String>, ssh_key_path: Option<PathBuf>) -> Self {
        Self {
            repo_path,
            remote_url,
            ssh_key_path,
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

    /// Push skills to remote repository.
    /// Returns true if pushed, false if nothing to push.
    pub fn push_remote(&self) -> Result<bool, SyncError> {
        self.ensure_initialized()?;

        let repo = git2::Repository::open(&self.repo_path)?;

        // Check if remote is configured
        let remote_url = match &self.remote_url {
            Some(url) => url.clone(),
            None => return Err(SyncError::NoRemote),
        };

        // Ensure remote exists
        let mut remote = match repo.find_remote("origin") {
            Ok(r) => r,
            Err(_) => {
                repo.remote("origin", &remote_url)?;
                repo.find_remote("origin")?
            }
        };

        // Push to remote
        let mut callbacks = git2::RemoteCallbacks::new();
        callbacks.credentials(|_url, username_from_url, _allowed_types| {
            self.credentials_callback(_url, username_from_url)
        });
        callbacks.push_update_reference(|refname, status| {
            if let Some(msg) = status {
                warn!("Push rejected for {}: {}", refname, msg);
            } else {
                info!("Successfully pushed {}", refname);
            }
            Ok(())
        });

        let mut push_opts = git2::PushOptions::new();
        push_opts.remote_callbacks(callbacks);

        match remote.push(&["refs/heads/main:refs/heads/main"], Some(&mut push_opts)) {
            Ok(()) => {
                info!("Pushed to remote {}", remote_url);
                Ok(true)
            }
            Err(e) => {
                // Check if it's a "no changes" error
                let err_msg = e.message();
                if err_msg.contains("rejected") && err_msg.contains("non-fast-forward") {
                    warn!("Remote has diverged, need to pull first");
                    Err(SyncError::Diverged {
                        local: "main".to_string(),
                        remote: "origin/main".to_string(),
                    })
                } else {
                    warn!("Push failed: {}", err_msg);
                    // Don't treat "everything up to date" as an error
                    if err_msg.contains("already") || err_msg.contains("up-to-date") {
                        Ok(false)
                    } else {
                        Err(SyncError::Git(e))
                    }
                }
            }
        }
    }

    /// Fetch from remote and fast-forward merge.
    /// Returns true if updated, false if already up-to-date.
    pub fn pull_remote(&self) -> Result<bool, SyncError> {
        self.ensure_initialized()?;

        let repo = git2::Repository::open(&self.repo_path)?;

        // Check if remote is configured
        let remote_url = match &self.remote_url {
            Some(url) => url.clone(),
            None => return Err(SyncError::NoRemote),
        };

        // Ensure remote exists
        let mut remote = match repo.find_remote("origin") {
            Ok(r) => r,
            Err(_) => {
                repo.remote("origin", &remote_url)?;
                repo.find_remote("origin")?
            }
        };

        // Fetch from remote
        let mut callbacks = git2::RemoteCallbacks::new();
        callbacks.credentials(|_url, username_from_url, _allowed_types| {
            self.credentials_callback(_url, username_from_url)
        });

        let mut fetch_opts = git2::FetchOptions::new();
        fetch_opts.remote_callbacks(callbacks);

        remote.fetch(&["main"], Some(&mut fetch_opts), None)?;

        // Check if there are changes
        let local_ref = repo.find_reference("refs/heads/main")?;
        let local_commit = local_ref.peel_to_commit()?;

        let remote_ref = match repo.find_reference("refs/remotes/origin/main") {
            Ok(r) => r,
            Err(_) => {
                info!("No remote branch to pull from");
                return Ok(false);
            }
        };
        let remote_commit = remote_ref.peel_to_commit()?;

        // If same, nothing to pull
        if local_commit.id() == remote_commit.id() {
            info!("Already up to date with remote");
            return Ok(false);
        }

        // Check if fast-forward is possible
        let is_ancestor = repo.graph_descendant_of(remote_commit.id(), local_commit.id())?;
        if !is_ancestor {
            return Err(SyncError::Diverged {
                local: local_commit.id().to_string(),
                remote: remote_commit.id().to_string(),
            });
        }

        // Fast-forward merge
        let tree = remote_commit.tree()?;
        let sig = git2::Signature::now("skill-manager", "skill-manager@local")?;

        let mut branch_ref = repo.find_reference("refs/heads/main")?;
        branch_ref.set_target(remote_commit.id(), "Fast-forward")?;

        let mut index = repo.index()?;
        index.read_tree(&tree)?;
        index.write()?;

        info!("Pulled changes from remote (fast-forward)");
        Ok(true)
    }

    /// Copy skills into the repo and commit.
    pub fn push(&self, skills: &[(String, PathBuf)]) -> Result<(), SyncError> {
        self.ensure_initialized()?;

        // Copy all skills into the repo
        for (name, source_path) in skills {
            let target_dir = self.repo_path.join(name);
            let target_file = target_dir.join("SKILL.md");
            if source_path.exists() {
                std::fs::create_dir_all(&target_dir)?;
                std::fs::copy(source_path, target_file)?;
            }
        }

        let repo = git2::Repository::open(&self.repo_path)?;
        let mut index = repo.index()?;
        index.add_all(["*"], git2::IndexAddOption::DEFAULT, None)?;
        index.write()?;

        // Check if there's anything to commit
        let diff = repo.diff_tree_to_index(None, Some(&index), None)?;
        if diff.deltas().count() == 0 {
            debug!("No changes to commit");
            return Ok(());
        }

        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;
        let parent = repo.head()?.peel_to_commit()?;
        let sig = git2::Signature::now("skill-manager", "skill-manager@local")?;

        let date = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let skill_names: Vec<String> = skills.iter().map(|(n, _)| n.clone()).collect();
        let message = format!("sync skills: {} ({})", skill_names.join(", "), date);

        repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            &message,
            &tree,
            &[&parent],
        )?;

        info!("Pushed {} skills to sync repo", skills.len());

        // Try to push to remote if configured
        if self.remote_url.is_some() {
            match self.push_remote() {
                Ok(pushed) => {
                    if pushed {
                        info!("Pushed to remote repository");
                    }
                }
                Err(e) => {
                    warn!("Remote push failed (local commit succeeded): {}", e);
                }
            }
        }

        Ok(())
    }

    /// Pull skills from the repo (after remote fetch).
    pub fn pull(&self, target_dirs: &[PathBuf]) -> Result<Vec<(String, PathBuf)>, SyncError> {
        self.ensure_initialized()?;

        // Try to pull from remote first
        if self.remote_url.is_some() {
            match self.pull_remote() {
                Ok(updated) => {
                    if updated {
                        info!("Pulled changes from remote repository");
                    }
                }
                Err(e) => {
                    warn!("Remote pull failed (using local): {}", e);
                }
            }
        }

        let mut pulled = Vec::new();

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

            // Copy to all target directories
            for target_dir in target_dirs {
                let target_skill_dir = target_dir.join(skill_name.as_ref());
                let target_file = target_skill_dir.join("SKILL.md");
                std::fs::create_dir_all(&target_skill_dir)?;
                std::fs::copy(&skill_file, &target_file)?;
            }

            pulled.push((skill_name.to_string(), skill_file));
        }

        info!("Pulled {} skills from sync repo", pulled.len());
        Ok(pulled)
    }

    /// Get the current sync status (number of commits ahead/behind remote).
    pub fn status(&self) -> Result<SyncStatus, SyncError> {
        self.ensure_initialized()?;

        let repo = git2::Repository::open(&self.repo_path)?;

        let ahead = if let Ok(head) = repo.head() {
            if let Some(local_oid) = head.target() {
                // Check if remote branch exists
                if let Ok(remote_ref) = repo.find_reference("refs/remotes/origin/main") {
                    if let Some(remote_oid) = remote_ref.target() {
                        local_oid != remote_oid
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        let behind = if let Ok(remote_ref) = repo.find_reference("refs/remotes/origin/main") {
            if let Some(remote_oid) = remote_ref.target() {
                if let Ok(head) = repo.head() {
                    if let Some(local_oid) = head.target() {
                        local_oid != remote_oid
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        let diverged = ahead && behind;

        Ok(SyncStatus {
            ahead,
            behind,
            diverged,
            last_sync_time: None, // Could be fetched from store
        })
    }

    fn ensure_initialized(&self) -> Result<(), SyncError> {
        if !self.repo_path.join(".git").exists() {
            return Err(SyncError::NotInitialized(
                self.repo_path.to_string_lossy().to_string(),
            ));
        }
        Ok(())
    }

    fn credentials_callback(
        &self,
        _url: &str,
        username_from_url: Option<&str>,
    ) -> Result<git2::Cred, git2::Error> {
        // Try SSH key first
        if let Some(key_path) = &self.ssh_key_path {
            if key_path.exists() {
                return git2::Cred::ssh_key(
                    username_from_url.unwrap_or("git"),
                    None,
                    key_path,
                    None,
                );
            }
        }

        // Try default SSH key
        let default_key = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(|h| std::path::PathBuf::from(h).join(".ssh").join("id_rsa"))
            .unwrap_or_else(|_| std::path::PathBuf::from("."));
        if default_key.exists() {
            return git2::Cred::ssh_key(
                username_from_url.unwrap_or("git"),
                None,
                &default_key,
                None,
            );
        }

        // Fallback to SSH agent
        git2::Cred::ssh_key_from_agent(username_from_url.unwrap_or("git"))
    }
}

/// Sync status information.
#[derive(Debug, Clone)]
pub struct SyncStatus {
    pub ahead: bool,
    pub behind: bool,
    pub diverged: bool,
    pub last_sync_time: Option<String>,
}

impl std::fmt::Display for SyncStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.diverged {
            write!(f, "diverged")
        } else if self.ahead {
            write!(f, "ahead")
        } else if self.behind {
            write!(f, "behind")
        } else {
            write!(f, "synced")
        }
    }
}
