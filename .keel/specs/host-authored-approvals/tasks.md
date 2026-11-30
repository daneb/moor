---
id: TASKS-0027
slug: host-authored-approvals
schema: keel.tasks/1
---

# Tasks

### T-1 the sandbox reads approvals from the runtime directory, with a keel that honours it
- criteria: AC-1, AC-9
- files: cli/templates/project.compose.yml.tmpl, cli/src/compose.rs, images/base/Dockerfile
- budget: 25
- exit: `cargo test --manifest-path cli/Cargo.toml compose::tests::sandbox_reads_approvals_from_the_runtime_directory` exits 0, and the AC-9 grep exits 0

### T-2 decisions are recorded as root, held on the host, and restored
- criteria: AC-3, AC-4
- files: cli/src/approvals.rs, cli/src/paths.rs, cli/src/main.rs
- budget: 140
- exit: `cargo test --manifest-path cli/Cargo.toml approvals::tests::a_recorded_decision_is_copied_to_the_host approvals::tests::restore_writes_every_host_log_as_root` exits 0

### T-3 approve, reject and drop go through the module, and up restores
- criteria: AC-2
- files: cli/src/commands/flow_cmd.rs, cli/src/commands/up.rs
- depends_on: T-2
- budget: 60
- exit: `cargo test --manifest-path cli/Cargo.toml flow_cmd::tests::decisions_are_recorded_as_root_with_the_host_approver` exits 0

### T-4 workspace approvals from before the change are reported, not imported
- criteria: AC-8
- files: cli/src/approvals.rs, cli/src/commands/up.rs
- depends_on: T-3
- budget: 60
- exit: `cargo test --manifest-path cli/Cargo.toml approvals::tests::workspace_approvals_are_reported_not_imported` exits 0

### T-5 selftest proves the agent cannot write the directory
- criteria: AC-5
- files: cli/src/commands/selftest.rs
- budget: 40
- exit: `cargo test --manifest-path cli/Cargo.toml selftest::tests::approval_directory_probe_fails_when_writable` exits 0

### T-6 approvals moor did not author are flagged in the audit chain
- criteria: AC-7
- files: cli/src/audit.rs, cli/src/commands/audit_cmd.rs, cli/src/approvals.rs
- depends_on: T-4
- budget: 100
- exit: `cargo test --manifest-path cli/Cargo.toml audit::tests::a_sink_approval_without_a_host_decision_is_flagged` exits 0

### T-7 a live sandbox shows self-approval changes nothing, and the threat model says so
- criteria: AC-6, AC-10
- files: tests/e2e.sh, docs/THREAT-MODEL.md
- depends_on: T-1, T-5, T-6
- budget: 90
- exit: `bash tests/e2e.sh` exits 0, and `grep -q 'approval_directory' docs/THREAT-MODEL.md` exits 0
