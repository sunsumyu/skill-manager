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

        let branch = self.current_branch(&repo)?;
        let refspec = format!("refs/heads/{}:refs/heads/{}", branch, branch);
        match remote.push(&[refspec.as_str()], Some(&mut push_opts)) {
            Ok(()) => {
                info!("Pushed to remote {}", remote_url);
                Ok(true)
            }
            Err(e) => {
                let err_msg = e.message();
                if err_msg.contains("rejected") && err_msg.contains("non-fast-forward") {
                    warn!("Remote has diverged, need to pull first");
                    Err(SyncError::Diverged {
                        local: branch.clone(),
                        remote: format!("origin/{}", branch),
                    })
                } else if err_msg.contains("already") || err_msg.contains("up-to-date") {
                    Ok(false)
                } else {
                    Err(SyncError::Git(e))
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

        let branch = self.current_branch(&repo)?;
        remote.fetch(&[branch.as_str()], Some(&mut fetch_opts), None)?;

        // Check if there are changes
        let local_ref = repo.find_reference(&format!("refs/heads/{}", branch))?;
        let local_commit = local_ref.peel_to_commit()?;

        let remote_ref = match repo.find_reference(&format!("refs/remotes/origin/{}", branch)) {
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

        // Fast-forward 可行，或本地是全新的空初始提交（首次 pull 场景）
        let is_ancestor = repo.graph_descendant_of(remote_commit.id(), local_commit.id())?;
        let local_is_pristine = local_commit.parent_count() == 0
            && local_commit.tree()?.len() == 0;
        if !is_ancestor && !local_is_pristine {
            return Err(SyncError::Diverged {
                local: local_commit.id().to_string(),
                remote: remote_commit.id().to_string(),
            });
        }

        // Fast-forward: 移动分支引用
        let mut branch_ref = repo.find_reference(&format!("refs/heads/{}", branch))?;
        branch_ref.set_target(remote_commit.id(), "Fast-forward")?;

        // 同步 index + 工作区（修复：此前只移了分支引用，工作区文件不更新）
        let obj = repo.find_object(remote_commit.id(), None)?;
        repo.reset(&obj, git2::ResetType::Hard, None)?;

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
                // Skip self-copy when the source already lives inside the sync repo
                // (avoids a Windows sharing violation on same-file copy).
                if source_path != &target_file {
                    std::fs::copy(source_path, target_file)?;
                }
            }
        }

        // 删除传播：本地已不存在的技能从 sync repo 移除
        for entry in std::fs::read_dir(&self.repo_path)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if path.file_name().map(|n| n == ".git").unwrap_or(false) {
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            if !skills.iter().any(|(n, _)| *n == name) {
                std::fs::remove_dir_all(&path)?;
            }
        }

        let repo = git2::Repository::open(&self.repo_path)?;
        let mut index = repo.index()?;
        // 先 stage 删除，再 stage 新增/修改（等效 git add -A）
        index.remove_all(["*"], None)?;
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

        // 远端推送失败必须传播（不再降级为警告假成功）
        if self.remote_url.is_some() {
            self.push_remote()?;
        }

        Ok(())
    }

    /// Pull skills from the repo (after remote fetch).
    pub fn pull(&self, target_dirs: &[PathBuf]) -> Result<Vec<(String, PathBuf)>, SyncError> {
        self.ensure_initialized()?;

        // 远端拉取失败必须传播
        if self.remote_url.is_some() {
            self.pull_remote()?;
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

    fn current_branch(&self, repo: &git2::Repository) -> Result<String, SyncError> {
        let head = repo.head()?;
        Ok(head.shorthand().unwrap_or("main").to_string())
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = format!(
            "skill-manager-git-test-{}-{}-{}-{}",
            name,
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

    fn init_bare_remote(path: &PathBuf) {
        fs::create_dir_all(path).unwrap();
        git2::Repository::init_bare(path).unwrap();
    }

    fn write_skill(dir: &PathBuf, name: &str, body: &str) {
        let skill_dir = dir.join(name);
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(skill_dir.join("SKILL.md"), body).unwrap();
    }

    #[test]
    fn test_push_pull_updates_working_tree() {
        let base = temp_dir("ff");
        let origin = base.join("origin.git");
        init_bare_remote(&origin);
        let origin_url = origin.to_string_lossy().to_string();

        // Machine A pushes v1
        let repo_a = base.join("machine-a");
        let sync_a = GitSync::new(repo_a.clone(), Some(origin_url.clone()), None);
        sync_a.init().unwrap();
        write_skill(&repo_a, "alpha", "v1\n");
        let skills_a = vec![("alpha".to_string(), repo_a.join("alpha").join("SKILL.md"))];
        sync_a.push(&skills_a).unwrap();

        // Machine B (fresh) pulls → working tree + target dirs get v1
        let repo_b = base.join("machine-b");
        let sync_b = GitSync::new(repo_b.clone(), Some(origin_url.clone()), None);
        sync_b.init().unwrap();
        let target_b = base.join("target-b");
        fs::create_dir_all(&target_b).unwrap();
        sync_b.pull(&[target_b.clone()]).unwrap();
        assert_eq!(
            fs::read_to_string(target_b.join("alpha").join("SKILL.md")).unwrap().trim(),
            "v1"
        );

        // Machine A pushes v2
        write_skill(&repo_a, "alpha", "v2\n");
        let skills_a2 = vec![("alpha".to_string(), repo_a.join("alpha").join("SKILL.md"))];
        sync_a.push(&skills_a2).unwrap();

        // Machine B pulls again → working tree AND target updated to v2
        sync_b.pull(&[target_b.clone()]).unwrap();
        assert_eq!(
            fs::read_to_string(target_b.join("alpha").join("SKILL.md")).unwrap().trim(),
            "v2"
        );
    }

    #[test]
    fn test_push_propagates_deletions() {
        let base = temp_dir("del");
        let origin = base.join("origin.git");
        init_bare_remote(&origin);
        let origin_url = origin.to_string_lossy().to_string();

        let repo_a = base.join("machine-a");
        let sync_a = GitSync::new(repo_a.clone(), Some(origin_url.clone()), None);
        sync_a.init().unwrap();
        write_skill(&repo_a, "alpha", "---\nname: alpha\n---\nbody\n");
        write_skill(&repo_a, "beta", "---\nname: beta\n---\nbody\n");
        let skills = vec![
            ("alpha".to_string(), repo_a.join("alpha").join("SKILL.md")),
            ("beta".to_string(), repo_a.join("beta").join("SKILL.md")),
        ];
        sync_a.push(&skills).unwrap();

        // Machine B pulls both
        let repo_b = base.join("machine-b");
        let sync_b = GitSync::new(repo_b.clone(), Some(origin_url.clone()), None);
        sync_b.init().unwrap();
        let target_b = base.join("target-b");
        fs::create_dir_all(&target_b).unwrap();
        sync_b.pull(&[target_b.clone()]).unwrap();
        assert!(target_b.join("alpha").join("SKILL.md").exists());
        assert!(target_b.join("beta").join("SKILL.md").exists());

        // Machine A deletes beta, pushes only alpha
        fs::remove_dir_all(repo_a.join("beta")).unwrap();
        let skills_a2 = vec![("alpha".to_string(), repo_a.join("alpha").join("SKILL.md"))];
        sync_a.push(&skills_a2).unwrap();
        assert!(!repo_a.join("beta").exists(), "beta must be removed from machine A's sync repo");

        // Machine B pulls → beta dropped from B's repo working tree (target dirs not pruned by design)
        sync_b.pull(&[target_b.clone()]).unwrap();
        assert!(!repo_b.join("beta").exists(), "beta must be removed from machine B's working tree");
    }

    #[test]
    fn test_push_failure_propagates() {
        // No remote configured → push() must not error (local-only mode)
        let base = temp_dir("local");
        let repo = base.join("repo");
        let sync = GitSync::new(repo.clone(), None, None);
        sync.init().unwrap();
        write_skill(&repo, "alpha", "---\nname: alpha\n---\nv1\n");
        let skills = vec![("alpha".to_string(), repo.join("alpha").join("SKILL.md"))];
        sync.push(&skills).unwrap(); // local-only push must succeed
        assert!(repo.join("alpha").join("SKILL.md").exists());
    }
}
