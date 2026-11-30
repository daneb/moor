---
id: SPEC-0027
slug: host-authored-approvals
schema: keel.spec/1
status: approved
scope:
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
budget:
  criteria: 10
  lines: 650
---

# Approvals are written by moor as root, so the agent cannot approve its own work

## Context

`moor approve`, `moor reject` and `moor drop` (`cli/src/commands/flow_cmd.rs`)
run `keel approve …` inside the sandbox as the agent user. keel appends the
decision to `/workspace/.keel/specs/<slug>/approvals.jsonl`, a file the
agent can write too. Its `by` is the host's `user.name`, which moor forwards
into the sandbox's environment, so an approval the agent writes with
`keel approve` carries the operator's name and passes every gate. ADR-0018
makes closing this the first prerequisite for autonomy.

keel 0.15.0 (`runtime-held-approvals`) reads and writes decisions at
`KEEL_RUNTIME_APPROVALS` when it is set, takes `by` from `KEEL_APPROVER`, and
fails closed when it can't write. moor already writes one file the agent
can read but not change: `posture.rs` writes `/run/moor/posture.json` with
`docker exec -u root` into a root-owned tmpfs. Approvals follow the same
pattern. The tmpfs is wiped when the container restarts, so the host keeps
the copy that counts and restores it.

keel running as root must create nothing under `/workspace`. A root-owned
file there would be one the agent can no longer edit. The plan has to list
every path keel's record command writes under a runtime.

## Acceptance criteria

### AC-1 the sandbox reads approvals from a root-owned directory

THE SYSTEM SHALL set `KEEL_RUNTIME_APPROVALS=/run/moor/approvals` in the
sandbox's environment in the compose template.

oracle: test compose::tests::sandbox_reads_approvals_from_the_runtime_directory

### AC-2 decisions are recorded as root with the host's name

WHEN `moor approve`, `moor reject` or `moor drop` records a decision THE
SYSTEM SHALL run keel's record command with `docker exec -u root` and
`KEEL_APPROVER` set to the host's git `user.name`.

oracle: test flow_cmd::tests::decisions_are_recorded_as_root_with_the_host_approver

### AC-3 the host keeps the copy that counts

WHEN a decision has been recorded THE SYSTEM SHALL copy
`/run/moor/approvals/<slug>.jsonl` to the project's host directory at
`approvals/<slug>.jsonl`, and IF the copy fails THEN THE SYSTEM SHALL exit
non-zero saying the decision is not yet held on the host.

oracle: test approvals::tests::a_recorded_decision_is_copied_to_the_host

### AC-4 `moor up` restores approvals before keel can run

WHEN `moor up` starts a sandbox THE SYSTEM SHALL write every host-held
`approvals/<slug>.jsonl` into `/run/moor/approvals/` as root, with the
directory mode 0755 and each file mode 0644, before it returns.

oracle: test approvals::tests::restore_writes_every_host_log_as_root

### AC-5 the agent user cannot write the directory

WHEN `moor selftest` runs its breakout battery THE SYSTEM SHALL check that
the agent user fails to create a file in `/run/moor/approvals/`, and SHALL
fail the selftest if it succeeds.

oracle: test selftest::tests::approval_directory_probe_fails_when_writable

### AC-6 a self-approval attempt in a live sandbox changes nothing

WHEN the agent user runs `keel approve <slug> --stage spec` in a live
sandbox THE SYSTEM SHALL still report the spec stage as absent in
`keel next --json`, checked by `tests/e2e.sh`.

oracle: cmd `bash tests/e2e.sh` exit 0

### AC-7 approvals moor did not author are flagged

WHEN moor folds keel's chain sink and finds an `approval` entry whose spec,
stage and artefact hash match no decision in the host-held log THE SYSTEM
SHALL append it to the host chain as `approval_unattributed`, and `moor
audit` SHALL print it as a warning.

oracle: test audit::tests::a_sink_approval_without_a_host_decision_is_flagged

### AC-8 approvals made before this change are not carried over

WHEN `moor up` finds a workspace `approvals.jsonl` with 1 or more entries
for a spec that has no host-held log THE SYSTEM SHALL print that spec's
slug and the line `needs re-approval: moor approve`, and SHALL NOT import
those entries.

oracle: test approvals::tests::workspace_approvals_are_reported_not_imported

### AC-9 the sandbox image carries a keel that honours the runtime log

THE SYSTEM SHALL pin `KEEL_VERSION` to 0.15.0 or later in
`images/base/Dockerfile`.

oracle: cmd `grep -Eq '^ARG KEEL_VERSION=0\.(1[5-9]|[2-9][0-9])\.' images/base/Dockerfile` exit 0

### AC-10 the threat model says what changed

THE SYSTEM SHALL state in `docs/THREAT-MODEL.md` that self-approval is
closed by root-owned runtime approvals, and name the selftest probe and the
e2e step that prove it.

oracle: cmd `grep -q 'approval_directory' docs/THREAT-MODEL.md` exit 0

## Out of scope

- Delegated approvals (`by: policy@<hash>`). That is Phase 5 of
  `docs/AUTONOMY-ROADMAP.md`.
- Signing the host-held approval log. Its entries are already chained on
  the host.
- Gate verdicts and run files the agent can write in the workspace. Those
  are checked against the chain, and are a separate threat.
- Changing the studio or browser consoles beyond the shared
  approve/reject/drop path they already call.
