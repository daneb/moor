---
id: TASKS-0028
slug: host-clone-guard
schema: keel.tasks/1
---

# Tasks

### T-1 moor's hooks are installed where git runs them, and refuse
- criteria: AC-2, AC-3
- files: cli/src/host_clone.rs, cli/src/main.rs
- budget: 120
- exit: `cargo test --manifest-path cli/Cargo.toml host_clone::tests::hooks_are_installed_where_git_runs_them host_clone::tests::a_commit_in_a_guarded_clone_is_refused` exits 0

### T-2 one command can be let through, and someone else's hook is left alone
- criteria: AC-4, AC-5
- files: cli/src/host_clone.rs
- depends_on: T-1
- budget: 70
- exit: `cargo test --manifest-path cli/Cargo.toml host_clone::tests::moor_allow_host_lets_one_commit_through host_clone::tests::an_existing_hook_is_not_overwritten` exits 0

### T-3 import records the clone and guards it
- criteria: AC-1
- files: cli/src/manifest.rs, cli/src/commands/import_cmd.rs
- depends_on: T-2
- budget: 50
- exit: `cargo test --manifest-path cli/Cargo.toml manifest::tests::host_clone_is_recorded_and_optional` exits 0

### T-4 `moor guard` marks and unmarks an existing project's clone
- criteria: AC-6, AC-7
- files: cli/src/host_clone.rs, cli/src/commands/guard_cmd.rs, cli/src/commands/mod.rs, cli/src/commands/import_cmd.rs, cli/src/main.rs
- depends_on: T-3
- budget: 150
- exit: `cargo test --manifest-path cli/Cargo.toml host_clone::tests::guard_refuses_a_clone_of_another_repository host_clone::tests::guard_off_removes_only_moors_hooks` exits 0
