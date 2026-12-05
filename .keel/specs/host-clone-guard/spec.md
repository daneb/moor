---
id: SPEC-0028
slug: host-clone-guard
schema: keel.spec/1
status: approved
scope:
- cli/src/host_clone.rs
- cli/src/main.rs
- cli/src/manifest.rs
- cli/src/commands/mod.rs
- cli/src/commands/import_cmd.rs
- cli/src/commands/guard_cmd.rs
budget:
  criteria: 7
  lines: 500
---

# The clone a project was imported from refuses commits and pushes

## Context

`moor import --from <path>` (`cli/src/commands/import_cmd.rs`) bundles the
clone at `<path>` into the sandbox once and then forgets it: the manifest
(`cli/src/manifest.rs`) has no field for where the code came from. The
clone stays on the Mac, looks like the project, and nothing in it says the
work now happens in a sandbox. A human, or an LLM running on the host,
commits or pushes there, and that work never reaches the sandbox. This is
the first of the five drifts in `docs/AUTONOMY-ROADMAP.md`, "Unsolved
problem: where the code lives", and the first Track C spec.

Every tool, human or LLM, commits and pushes through git, so a git hook in
that clone reaches all of them. A hook is a guard against confusion, not
attack: `git commit --no-verify` skips it. The sandbox boundary is what
defends against a hostile agent, and this spec does not change it.

The hooks must work with no `moor` on `PATH` and must not call moor: a
hook that shells out to moor would run host code from a directory the
agent's work may later be fetched into. They print a fixed message and
exit.

## Acceptance criteria

### AC-1 the manifest records the clone a project came from

WHEN `moor import` succeeds THE SYSTEM SHALL write the canonical path of
the `--from` clone to `moor.yaml` as `host_clone`, and a manifest without
the field SHALL still load, with `host_clone` empty.

oracle: test manifest::tests::host_clone_is_recorded_and_optional

### AC-2 the clone gets moor's hooks where git will run them

WHEN moor guards a clone THE SYSTEM SHALL write `pre-commit` and
`pre-push` hooks, mode 0755, into the directory that `git rev-parse
--git-path hooks` reports for that clone, so a `core.hooksPath` setting is
honoured, and each hook's second line SHALL be `# moor:host-clone-guard
<project>`.

oracle: test host_clone::tests::hooks_are_installed_where_git_runs_them

### AC-3 a commit or push in the clone is refused

WHEN `git commit` or `git push` runs in a guarded clone THE SYSTEM SHALL
exit non-zero before the commit or push is made, and print the line `this
project is built in moor sandbox '<project>'` and the commands `moor shell
<project>` and `moor next --project <project>`. The test runs real git in a
temporary repository and checks that `HEAD` did not move.

oracle: test host_clone::tests::a_commit_in_a_guarded_clone_is_refused

### AC-4 one command can be let through on purpose

IF `MOOR_ALLOW_HOST=1` is set in a git command's environment THEN THE
SYSTEM SHALL let that commit or push through, and SHALL print that the
sandbox does not have this work.

oracle: test host_clone::tests::moor_allow_host_lets_one_commit_through

### AC-5 someone else's hook is left alone

IF the hooks directory already holds a `pre-commit` or `pre-push` hook
without the `# moor:host-clone-guard` marker THEN THE SYSTEM SHALL leave
that file byte-for-byte unchanged, print its path and that the clone is
not guarded against that git action, and still record `host_clone`.

oracle: test host_clone::tests::an_existing_hook_is_not_overwritten

### AC-6 an existing project's clone can be guarded later

WHEN `moor guard <path>` runs for a project THE SYSTEM SHALL record
`<path>` as `host_clone` and install the hooks, replacing any hook that
carries moor's marker so a second run leaves the same two files. IF the
clone's `origin` names a GitHub repository other than the manifest's
`github_repo` THEN THE SYSTEM SHALL exit non-zero naming both and change
nothing.

oracle: test host_clone::tests::guard_refuses_a_clone_of_another_repository

### AC-7 guarding can be undone

WHEN `moor guard --off` runs for a project THE SYSTEM SHALL delete only
the hooks in its recorded clone that carry moor's marker and clear
`host_clone`, and SHALL succeed when the clone no longer exists.

oracle: test host_clone::tests::guard_off_removes_only_moors_hooks

## Out of scope

- Detecting drift between the sandbox, origin and the host clone. That is
  `drift-check`, which reads `host_clone` from this spec.
- Bringing host commits into the sandbox (`adopt-host-work`) or showing
  the sandbox's branches in the clone (`host-mirror`).
- Blocking `--no-verify`, edits without a commit, merges and rebases that
  don't fire these hooks, or a second clone moor was never told about.
  `drift-check` reports the commits those leave behind.
- Guarding moor's and keel's own repositories. They are built on the host
  by design and are never imported.
- Projects made with `moor new`: they have no host clone unless one is
  named with `moor guard`.
