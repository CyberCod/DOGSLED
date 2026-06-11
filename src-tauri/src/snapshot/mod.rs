use crate::config::{app_data_dir, DogsledConfig};
use crate::models::StepKind;
use anyhow::{Context, Result};
use git2::{Repository, Signature};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub struct ShadowGitStore {
    git_dir: PathBuf,
    worktree: PathBuf,
    author_name: String,
    author_email: String,
}

impl ShadowGitStore {
    pub fn open(workspace: &Path, config: &DogsledConfig) -> Result<Self> {
        let hash = workspace_hash(workspace);
        let git_dir = app_data_dir()?.join("snapshots").join(&hash).join(".git");
        std::fs::create_dir_all(git_dir.parent().unwrap())?;
        let store = Self {
            git_dir,
            worktree: workspace.to_path_buf(),
            author_name: config.git.author_name.clone(),
            author_email: config.git.author_email.clone(),
        };
        store.ensure_repo()?;
        Ok(store)
    }

    fn ensure_repo(&self) -> Result<()> {
        if self.git_dir.exists() {
            return Ok(());
        }
        Repository::init_bare(&self.git_dir).context("init bare repo")?;
        let repo = self.repo()?;
        let sig = self.signature()?;
        let tree_id = {
            let mut index = repo.index()?;
            index.write_tree()?
        };
        let tree = repo.find_tree(tree_id)?;
        repo.commit(Some("HEAD"), &sig, &sig, "dogsled:init", &tree, &[])?;
        Ok(())
    }

    fn repo(&self) -> Result<Repository> {
        let repo = Repository::open_bare(&self.git_dir)?;
        repo.set_workdir(&self.worktree, false)?;
        Ok(repo)
    }

    fn signature(&self) -> Result<Signature<'_>> {
        Signature::now(&self.author_name, &self.author_email).context("git signature")
    }

    pub fn commit_step(&self, step_id: &str, ignore: &[String]) -> Result<String> {
        let repo = self.repo()?;
        let mut index = repo.index()?;
        let _ = ignore;
        index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None)?;
        index.write()?;
        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;
        let sig = self.signature()?;
        let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        let oid = repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            &format!("dogsled:{step_id}"),
            &tree,
            &parents,
        )?;
        Ok(oid.to_string())
    }

    pub fn checkout(&self, oid: &str) -> Result<()> {
        let repo = self.repo()?;
        let obj = repo.revparse_single(oid)?;
        repo.checkout_tree(&obj, None)?;
        repo.set_head_detached(obj.id())?;
        Ok(())
    }

    pub fn is_worktree_dirty(&self) -> Result<bool> {
        let repo = self.repo()?;
        let mut opts = git2::StatusOptions::new();
        opts.include_untracked(true);
        let statuses = repo.statuses(Some(&mut opts))?;
        Ok(!statuses.is_empty())
    }

    pub fn snapshot_for_step(
        &self,
        kind: StepKind,
        step_id: &str,
        last_oid: Option<&str>,
        ignore: &[String],
    ) -> Result<String> {
        match kind {
            StepKind::AgentTurnComplete => self.commit_step(step_id, ignore),
            StepKind::Handoff => {
                if self.is_worktree_dirty()? {
                    self.commit_step(step_id, ignore)
                } else {
                    last_oid
                        .map(|s| s.to_string())
                        .context("no prior snapshot for handoff inherit")
                }
            }
            StepKind::UserInput | StepKind::Restore => last_oid
                .map(|s| s.to_string())
                .context("no prior snapshot"),
        }
    }
}

pub fn workspace_hash(workspace: &Path) -> String {
    let canonical = workspace.canonicalize().unwrap_or_else(|_| workspace.to_path_buf());
    let mut s = canonical.to_string_lossy().to_string();
    if cfg!(windows) {
        s = s.to_lowercase();
    }
    let digest = Sha256::digest(s.as_bytes());
    hex::encode(digest)
}

fn path_matches_ignore(path: &str, pattern: &str) -> bool {
    let pattern = pattern.trim_end_matches('/');
    path.contains(pattern) || path.ends_with(pattern.trim_start_matches('*'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn hash_stable_lowercase_windows() {
        let dir = TempDir::new().unwrap();
        let h1 = workspace_hash(dir.path());
        let h2 = workspace_hash(dir.path());
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64);
    }
}
