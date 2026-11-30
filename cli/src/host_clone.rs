//! Marking the clone a project was imported from, so that a commit or push
//! made there by mistake is refused with a pointer to the sandbox the work
//! now lives in (SPEC-0028).
//!
//! A git hook guards against confusion, not attack: `--no-verify` skips it.
//! It reaches every tool, human or LLM, because they all commit through git.
//! The hooks call nothing and need no `moor` on PATH: a hook that ran host
//! code would run it from a directory the agent's work may be fetched into.

use crate::manifest::Manifest;
use crate::proc;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// Second line of every hook moor writes. A hook without it is someone
/// else's, and moor never overwrites or removes it.
pub const MARKER: &str = "# moor:host-clone-guard";

const HOOKS: [(&str, &str); 2] = [("pre-commit", "commit"), ("pre-push", "push")];

/// Where git runs this clone's hooks from, so `core.hooksPath` (husky,
/// lefthook) is honoured without moor reading git config itself.
fn hooks_dir(clone: &Path) -> Result<PathBuf> {
    let clone_str = clone.to_string_lossy();
    let (status, out) = proc::run_capture(
        "git",
        &["-C", &clone_str, "rev-parse", "--git-path", "hooks"],
    )?;
    if !status.success() {
        anyhow::bail!("'{}' is not a git repository", clone.display());
    }
    let dir = PathBuf::from(out.trim());
    Ok(if dir.is_absolute() {
        dir
    } else {
        clone.join(dir)
    })
}

/// The hook for one git action. The project name is safe to put in a shell
/// script: `manifest::validate_name` limits it to `[a-z0-9-]`.
fn hook_script(project: &str, action: &str) -> String {
    format!(
        r#"#!/bin/sh
{MARKER} {project}
# Written by moor; `moor guard --off --project {project}` removes it.
if [ "$MOOR_ALLOW_HOST" = 1 ]; then
  echo "moor: MOOR_ALLOW_HOST=1, letting this {action} through. The sandbox does not have this work." >&2
  exit 0
fi
cat >&2 <<'EOF'
moor: refusing this {action}.
this project is built in moor sandbox '{project}'
  work there:   moor shell {project}
  see where it stands:   moor next --project {project}
  (MOOR_ALLOW_HOST=1 lets one {action} through)
EOF
exit 1
"#
    )
}

fn is_ours(hook: &Path) -> bool {
    std::fs::read_to_string(hook)
        .ok()
        .is_some_and(|text| text.lines().nth(1).is_some_and(|l| l.starts_with(MARKER)))
}

/// Write moor's hooks into `clone`, replacing earlier ones of moor's.
/// Returns the hooks it left alone because they are someone else's.
pub fn install(clone: &Path, project: &str) -> Result<Vec<PathBuf>> {
    use std::os::unix::fs::PermissionsExt;
    let dir = hooks_dir(clone)?;
    // A `core.hooksPath` outside the clone is shared with other repos:
    // guarding it would refuse commits in every one of them.
    if !dir.starts_with(clone) {
        anyhow::bail!(
            "'{}' runs its hooks from {}, outside the clone — moor won't guard a hooks directory other repositories share",
            clone.display(),
            dir.display()
        );
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut skipped = Vec::new();
    for (hook, action) in HOOKS {
        let path = dir.join(hook);
        // `symlink_metadata`, not `exists`: a dangling symlink is still a
        // hook someone put there, and writing through it would follow it.
        if path.symlink_metadata().is_ok() && !is_ours(&path) {
            skipped.push(path);
            continue;
        }
        std::fs::write(&path, hook_script(project, action))
            .with_context(|| format!("writing {}", path.display()))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(skipped)
}

/// Delete moor's hooks from `clone`, and only those. A clone that is gone
/// has nothing left to unguard.
pub fn remove(clone: &Path) -> Result<()> {
    if !clone.exists() {
        return Ok(());
    }
    let dir = hooks_dir(clone)?;
    for (hook, _) in HOOKS {
        let path = dir.join(hook);
        if is_ours(&path) {
            std::fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
        }
    }
    Ok(())
}

/// Mark `clone` as `m`'s and record it. Refuses, changing nothing, when the
/// clone's `origin` is a different GitHub repository than the project's —
/// the way to guard the wrong repository by mistake.
pub fn guard(m: &mut Manifest, clone: &Path) -> Result<Vec<PathBuf>> {
    let clone_str = clone.to_string_lossy();
    let (status, out) =
        proc::run_capture("git", &["-C", &clone_str, "remote", "get-url", "origin"])?;
    let theirs = status
        .success()
        .then(|| crate::commands::import_cmd::parse_github_repo_slug(&out))
        .flatten();
    if let (Some(theirs), Some(ours)) = (&theirs, &m.github_repo) {
        if theirs != ours {
            anyhow::bail!(
                "'{}' is a clone of {theirs}, but project '{}' is {ours} — nothing was changed",
                clone.display(),
                m.name
            );
        }
    }
    if let Some(old) = m.host_clone.clone().filter(|old| old != clone) {
        remove(&old)?;
    }
    let skipped = install(clone, &m.name)?;
    m.host_clone = Some(clone.to_path_buf());
    Ok(skipped)
}

/// Take moor's hooks out of the recorded clone and forget it.
pub fn unguard(m: &mut Manifest) -> Result<Option<PathBuf>> {
    let Some(clone) = m.host_clone.take() else {
        return Ok(None);
    };
    remove(&clone)?;
    Ok(Some(clone))
}

/// One line per hook moor left alone, for `import` and `guard` to print.
pub fn describe_skipped(skipped: &[PathBuf]) -> Vec<String> {
    skipped
        .iter()
        .map(|p| {
            let action = if p.ends_with("pre-push") { "pushes" } else { "commits" };
            format!(
                "{} is not moor's, so it was left alone: this clone is not guarded against {action}",
                p.display()
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Output};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("moor-host-clone-{label}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// Real git, with the caller's environment kept out: an inherited
    /// `MOOR_ALLOW_HOST` would wave every refused commit through.
    fn git(dir: &Path, args: &[&str], allow: bool) -> Output {
        let mut cmd = Command::new("git");
        cmd.args(["-c", "user.name=t", "-c", "user.email=t@moor.invalid"])
            .args(args)
            .current_dir(dir)
            .env_remove("MOOR_ALLOW_HOST");
        if allow {
            cmd.env("MOOR_ALLOW_HOST", "1");
        }
        cmd.output().unwrap()
    }

    /// A clone with one commit, so "HEAD did not move" is checkable.
    fn clone_with_a_commit(label: &str) -> PathBuf {
        let dir = temp_dir(label);
        git(&dir, &["init", "-q"], false);
        assert!(git(
            &dir,
            &["commit", "-q", "--allow-empty", "-m", "base"],
            false
        )
        .status
        .success());
        dir
    }

    fn head(dir: &Path) -> String {
        String::from_utf8_lossy(&git(dir, &["rev-parse", "HEAD"], false).stdout).to_string()
    }

    fn stderr(out: &Output) -> String {
        String::from_utf8_lossy(&out.stderr).to_string()
    }

    #[test]
    fn hooks_are_installed_where_git_runs_them() {
        use std::os::unix::fs::PermissionsExt;
        let dir = clone_with_a_commit("hooks-path");
        git(&dir, &["config", "core.hooksPath", ".husky"], false);
        assert!(install(&dir, "demo").unwrap().is_empty());
        for hook in ["pre-commit", "pre-push"] {
            let path = dir.join(".husky").join(hook);
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(text.lines().nth(1), Some("# moor:host-clone-guard demo"));
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
            assert!(!dir.join(".git/hooks").join(hook).exists());
        }

        // A hooks directory other repositories share is refused, not guarded.
        let shared = temp_dir("hooks-shared");
        git(
            &dir,
            &["config", "core.hooksPath", &shared.to_string_lossy()],
            false,
        );
        assert!(install(&dir, "demo").is_err());
        assert!(!shared.join("pre-commit").exists());
    }

    #[test]
    fn a_commit_in_a_guarded_clone_is_refused() {
        let dir = clone_with_a_commit("refuse");
        install(&dir, "demo").unwrap();
        let before = head(&dir);

        let out = git(
            &dir,
            &["commit", "--allow-empty", "-m", "on the host"],
            false,
        );
        assert!(!out.status.success());
        let msg = stderr(&out);
        assert!(
            msg.contains("this project is built in moor sandbox 'demo'"),
            "{msg}"
        );
        assert!(msg.contains("moor shell demo"), "{msg}");
        assert!(msg.contains("moor next --project demo"), "{msg}");
        assert_eq!(head(&dir), before);

        let remote = temp_dir("refuse-remote");
        git(&remote, &["init", "-q", "--bare"], false);
        let out = git(
            &dir,
            &["push", &remote.to_string_lossy(), "HEAD:refs/heads/main"],
            false,
        );
        assert!(!out.status.success());
        assert!(stderr(&out).contains("this project is built in moor sandbox 'demo'"));
        assert!(
            git(&remote, &["rev-parse", "--verify", "-q", "main"], false)
                .stdout
                .is_empty()
        );
    }

    #[test]
    fn moor_allow_host_lets_one_commit_through() {
        let dir = clone_with_a_commit("allow");
        install(&dir, "demo").unwrap();
        let before = head(&dir);
        let out = git(&dir, &["commit", "--allow-empty", "-m", "on purpose"], true);
        assert!(out.status.success(), "{}", stderr(&out));
        assert!(stderr(&out).contains("The sandbox does not have this work"));
        assert_ne!(head(&dir), before);
        // Only that one: the next commit without it is refused again.
        assert!(
            !git(&dir, &["commit", "--allow-empty", "-m", "again"], false)
                .status
                .success()
        );
    }

    #[test]
    fn an_existing_hook_is_not_overwritten() {
        let dir = clone_with_a_commit("theirs");
        let theirs = dir.join(".git/hooks/pre-commit");
        let bytes = b"#!/bin/sh\n# lint-staged\nexit 0\n";
        std::fs::write(&theirs, bytes).unwrap();

        let skipped = install(&dir, "demo").unwrap();
        assert_eq!(skipped, vec![theirs.clone()]);
        assert_eq!(std::fs::read(&theirs).unwrap(), bytes);
        assert!(is_ours(&dir.join(".git/hooks/pre-push")));
        let lines = describe_skipped(&skipped);
        assert!(
            lines[0].contains(&theirs.display().to_string()),
            "{lines:?}"
        );
        assert!(
            lines[0].contains("not guarded against commits"),
            "{lines:?}"
        );

        // Recording the clone still happens when a hook is skipped.
        let mut m = Manifest::new("demo", "moor/base:latest");
        guard(&mut m, &dir).unwrap();
        assert_eq!(m.host_clone.as_deref(), Some(dir.as_path()));
    }

    #[test]
    fn guard_refuses_a_clone_of_another_repository() {
        let dir = clone_with_a_commit("other-repo");
        git(
            &dir,
            &["remote", "add", "origin", "git@github.com:someone/else.git"],
            false,
        );
        let mut m = Manifest::new("demo", "moor/base:latest");
        m.github_repo = Some("daneb/demo".into());

        let err = guard(&mut m, &dir).unwrap_err().to_string();
        assert!(
            err.contains("someone/else") && err.contains("daneb/demo"),
            "{err}"
        );
        assert!(m.host_clone.is_none());
        assert!(!dir.join(".git/hooks/pre-commit").exists());

        // The project's own clone is guarded, and guarding it again leaves
        // the same two hooks.
        git(
            &dir,
            &[
                "remote",
                "set-url",
                "origin",
                "https://github.com/daneb/demo.git",
            ],
            false,
        );
        guard(&mut m, &dir).unwrap();
        let first = std::fs::read(dir.join(".git/hooks/pre-commit")).unwrap();
        assert!(guard(&mut m, &dir).unwrap().is_empty());
        assert_eq!(
            std::fs::read(dir.join(".git/hooks/pre-commit")).unwrap(),
            first
        );
        assert_eq!(m.host_clone.as_deref(), Some(dir.as_path()));
    }

    #[test]
    fn guard_off_removes_only_moors_hooks() {
        let dir = clone_with_a_commit("off");
        let theirs = dir.join(".git/hooks/pre-push");
        std::fs::write(&theirs, "#!/bin/sh\nexit 0\n").unwrap();
        let mut m = Manifest::new("demo", "moor/base:latest");
        guard(&mut m, &dir).unwrap();

        assert_eq!(unguard(&mut m).unwrap().as_deref(), Some(dir.as_path()));
        assert!(!dir.join(".git/hooks/pre-commit").exists());
        assert!(theirs.exists());
        assert!(m.host_clone.is_none());
        assert!(git(&dir, &["commit", "--allow-empty", "-m", "free"], false)
            .status
            .success());

        // A clone that has since been deleted unguards cleanly.
        guard(&mut m, &dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(unguard(&mut m).unwrap().is_some());
        assert!(m.host_clone.is_none());
    }
}
