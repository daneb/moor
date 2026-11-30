---
id: PLAN-0027
slug: host-authored-approvals
schema: keel.plan/1
blast:
  depth: 2
  declared:
  - cli/src/approvals.rs
  - cli/src/main.rs
  - cli/src/paths.rs
  - cli/src/audit.rs
  - cli/src/compose.rs
  - cli/src/commands/audit_cmd.rs
  - cli/src/commands/flow_cmd.rs
  - cli/src/commands/up.rs
  - cli/src/commands/selftest.rs
  - cli/templates/project.compose.yml.tmpl
  - images/base/Dockerfile
  - tests/e2e.sh
  - docs/THREAT-MODEL.md
  computed:
  - cli/src/paths.rs
  - cli/src/main.rs
  - cli/src/audit.rs
  - cli/src/commands/selftest.rs
  - cli/src/compose.rs
  - cli/src/commands/audit_cmd.rs
  - cli/src/commands/up.rs
  - cli/src/commands/mod.rs
  - cli/src/commands/use_cmd.rs
  - cli/src/commands/logs.rs
  computed_lines: 1824
rollback: git revert
verified_at: 2026-11-30
---

# Design — host-authored-approvals

## Approach

The seam is a new module, `cli/src/approvals.rs`, that every decision moor
records goes through. `flow_cmd.rs` stops sending `keel approve …` and
`keel spec abandon …` through `pipeline_cmd` (which runs as the agent user)
and calls `approvals::record(project, slug, keel_args)` instead. That does
four things in order:

1. **Make sure the chain sink is the agent's.** `/run/moor-sink/keel.jsonl`
   lives on a tmpfs wiped at every restart, and keel opens it with
   `create(true)`. If root's approval were the first write after `moor up`,
   root would own the file at 0644 and every later chain write by the agent
   would fail. So the first step is `docker exec <sandbox> touch
   /run/moor-sink/keel.jsonl` as the default user.
2. **Restore the spec's host log** into `/run/moor/approvals/<slug>.jsonl`
   with `docker exec -i -u root … sh -c 'mkdir -p … && chmod 0755 … && cat
   > … && chmod 0644 …'`, streaming the host file on stdin
   (`proc::run_with_stdin_file`, as `import` does). The host copy always
   wins: a line in the sandbox that never reached the host was reported as
   not held when it was made, so overwriting it is the rule, not a loss.
   Without this step a restart followed by an approval would copy a
   one-line log back over the host's full history.
3. **Record as root**: `docker exec -u root -e KEEL_APPROVER=<name>
   <sandbox> keel <args>`, logged with `audit::log_exec` like `moor run`.
   `<name>` is the host's `git config --get user.name`; if it is unset the
   command stops and says so rather than recording "unknown". The argv is
   built by a pure function so the test checks exactly what is sent.
4. **Hold it on the host**: `docker exec <sandbox> cat
   /run/moor/approvals/<slug>.jsonl`, then a temp-file-and-rename write to
   `<project dir>/approvals/<slug>.jsonl` (`paths::approvals_dir`). Any
   failure exits non-zero saying the decision is not yet held on the host
   (AC-3).

What root writes in `/workspace`, from reading keel 0.14.1's approve and
abandon paths: `spec.md`'s `status` line (`fs::write` on an existing file,
so its owner is kept) and one event appended to the latest run's existing
`trajectory.jsonl` (same). keel creates nothing else there: under
`KEEL_RUNTIME_APPROVALS` it no longer creates the spec's `approvals.jsonl`
(keel SPEC-0024, AC-3), and the chain entry goes to the sink. keel calls
`git` on this path only to read `user.name`, which `KEEL_APPROVER`
replaces, so root never runs git in a repository it doesn't own. The build
re-checks this list against keel 0.15.0 before pinning it.

`moor up` (`up.rs`) calls `approvals::restore_all` after `compose_up`:
`mkdir`, `chmod 0755` and one stream per host log (AC-4). Then
`approvals::legacy` lists the workspace's `.keel/specs/*/approvals.jsonl`
files that have at least one line, and prints each slug with no host log
and `needs re-approval: moor approve` (AC-8). It reads them and never
imports them: a workspace log is exactly what the agent could forge.

The compose template sets `KEEL_RUNTIME_APPROVALS: "/run/moor/approvals"`
beside `KEEL_RUNTIME_ATTESTATION`, with its test in `compose.rs` (AC-1).
`/run/moor` is already a root-owned 0755 tmpfs, so the directory inside it
is root's too.

`selftest.rs` adds a probe to `run_breakout_battery`: as the default user,
`touch /run/moor/approvals/moor-probe` must fail. The verdict is a pure
function of the exec result, tested both ways (AC-5).

`audit.rs` gains a check when folding the sink. An `approval` entry whose
`(spec, stage, artefact_hash)` matches no line in the host logs is also
appended as `approval_unattributed`. `audit_cmd.rs` prints those lines with
a `[WARNING]` prefix, as it does `[TRIPWIRE]` (AC-7).

`tests/e2e.sh` changes its approval step from `moor run -- keel approve`
to `moor approve --yes`, checks the host copy names the host's identity,
then plays the attack: `keel approve` as the agent user must fail, and
`keel next --json` must still show the stage as absent (AC-6).
`images/base/Dockerfile` pins `KEEL_VERSION` to 0.15.0 (AC-9), and
`docs/THREAT-MODEL.md` describes the closed gap and names the
`approval_directory` probe and the e2e step (AC-10).

Order: T-1 (compose and the image pin), T-2 (the module) and T-5 (the
probe) touch different files and form the first wave. T-3 wires the module
into the commands, T-4 adds the legacy report to `up.rs`, T-6 adds the
audit check, which reads the host logs through `approvals.rs`, and T-7 ends
with the e2e test and the threat model.

Risks:

- **keel 0.15.0 must be released first.** T-1 pins it, and nothing else
  works against 0.14.1, which ignores `KEEL_RUNTIME_APPROVALS`. keel's
  `tests/support.rs::sanitize_env` should strip the new variables before
  moor sets them, or keel's own tests fail when run inside a moor sandbox.
- **Existing projects lose their approvals once.** Every spec in flight
  shows its stages as needing approval again after the upgrade. AC-8 says
  so on `moor up`, and the CHANGELOG entry for 0.12.0 must too.
- **A restart Docker makes on its own** (Docker Desktop restarting,
  `restart: unless-stopped`) wipes `/run/moor/approvals` until the next
  `moor up` or decision restores it. This fails closed: stages show as
  unapproved, never as approved.

## Blast radius

<!-- generated by `keel plan`; edits here are overwritten -->

Computed from the import graph at depth 2: **10 files, 1824 lines**.

| depth | file | lines |
| --- | --- | --- |
| scope | `cli/src/paths.rs` | 90 |
| scope | `cli/src/main.rs` | 212 |
| scope | `cli/src/audit.rs` | 458 |
| scope | `cli/src/commands/selftest.rs` | 386 |
| scope | `cli/src/compose.rs` | 131 |
| scope | `cli/src/commands/audit_cmd.rs` | 105 |
| scope | `cli/src/commands/up.rs` | 11 |
| +1 | `cli/src/commands/mod.rs` | 279 |
| +1 | `cli/src/commands/use_cmd.rs` | 57 |
| +1 | `cli/src/commands/logs.rs` | 95 |

_Scope globs matching no indexed file (new files, or a typo): cli/src/approvals.rs, cli/src/commands/flow_cmd.rs, cli/templates/project.compose.yml.tmpl, images/base/Dockerfile, tests/e2e.sh, docs/THREAT-MODEL.md_

## Rollback

`git revert` of the merge and a release with `KEEL_VERSION` back at 0.14.x.
The host logs in `<project dir>/approvals/` stay, and are ignored by the
older moor; decisions made in between must be approved again in the
workspace, because the older keel reads only the workspace log.
