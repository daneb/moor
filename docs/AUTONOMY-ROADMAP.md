# Autonomy roadmap

How moor and keel get from "a human approves every stage" to supervised autonomy. It carries out [ADR-0018](decisions/0018-supervised-autonomy.md). The open-source choices come from `reports/Moor open-source mapping and safe orchestration.md`.

**The rule every phase keeps:** a human-signed policy and keel's gates can say yes, an LLM can only say no, and spec approval and the GitHub merge stay human.

## How to read this

- **One row is one keel spec.** It is built through the normal pipeline (`moor spec push`, `moor go`, `moor approve`). A spec's slug is its folder under `.keel/specs/` in the repo named.
- **"When" is order plus an entry condition, not a date.** A phase starts when the phase before it has met its exit test. Rows inside a phase marked *parallel* can be built in either order.
- **Size** is reviewable change: **S** under 300 lines, **M** 300–700, **L** over 700 (more than one spec if it grows).
- **Track B** (platform swaps) can start any time after Phase 0, because none of it changes who may approve.
- **Track C** (source sync) can start now. `drift-check` must land before autopilot (Phase 2), and `ship-loop-closure` before draft PRs (Phase 5).

## What lands, and when

| Phase | Spec (repo) | What lands | Size | Needs | Release |
|---|---|---|---|---|---|
| **0 · Close self-approval** | `runtime-held-approvals` (keel) | keel reads and writes approvals at `KEEL_RUNTIME_APPROVALS` instead of the workspace, takes `by` from `KEEL_APPROVER`, fails closed when it can't write, and bundles the runtime log | S | none | keel 0.15.0 |
| | `host-authored-approvals` (moor) | `moor approve/reject/drop` record as root into `/run/moor/approvals`, kept on the host and restored on `moor up`. A selftest probe and an e2e attack prove the agent can't approve. Chain approvals not authored by moor are flagged. | M | keel 0.15.0 | moor 0.12.0 |
| **1 · Spend control** | `driver-run-limits` (keel) | Driver scripts pass `--model`, `--max-turns`, `--max-budget-usd` from env. A limit hit is recorded as `blocked` with its spend. | S | Phase 0 | keel 0.15.x |
| *parallel* | `spend-telemetry` (moor) | OTel collector on the host, the sandbox allowed to export to it, and `moor spend`: tokens and cost per project, spec, role and model. Metering only, never evidence. | M | Phase 0 | moor 0.13.0 |
| **2 · Autopilot (L1)** | `workspace-lock` (moor) | One pipeline writer per workspace: autopilot, `moor go` and the consoles take a host `flock`, extending ADR-0016's chain lock | S | Phase 1 | moor 0.14.0 |
| | `moor-autopilot` (moor) | Host loop: `keel next --json` → `moor go` for mechanical steps, stopping at every approval. Reads a strategy file (roles, models, budgets, one build retry) and hashes it into the chain at run start. `moor stop` ends it. Doesn't start a spec while `drift-check` reports a stale trunk. | L | `workspace-lock`, `driver-run-limits`, `drift-check` | moor 0.14.0 |
| **3 · Keys out of the sandbox** | `model-gateway` (moor) | Bifrost container on `egress-net`, pinned by digest. The API key lives only there, each run gets a virtual key with a token budget, and `moor stop` revokes it. `api.anthropic.com` leaves the sandbox allowlist on the API-key path. | L | Phase 2 | moor 0.15.0 |
| **4 · Shadow supervisor (L1.5)** | `delegation-policy` (moor) | Cedar policy plus schema, signed and hashed into the chain. A test proves no policy lets anything but `operator` approve a spec or the merge. | M | Phase 3 | moor 0.16.0 |
| | `shadow-supervisor` (moor) | Monitor in a tool-less container, fired on risky events only. Veto or escalate only. Autopilot logs "would approve" decisions; a human still approves. | L | `delegation-policy` | moor 0.16.0 |
| *parallel* | `monitor-evals` (moor) | keel runs exported as Inspect samples. ControlArena attack policies run against the monitor, and the result is written into the evidence. | M | `shadow-supervisor` | moor 0.16.x |
| **5 · Delegation (L2 → L3)** | `delegated-plan-approval` (moor) | Policy-granted plan approval: Cedar says yes, the gates pass, the monitor didn't veto, and the approval is recorded as `by: policy@<hash>` | M | Phase 4 exit test | moor 0.17.0 |
| | `draft-pr-ship` (moor) | At L3, `moor ship` opens a **draft** PR after a delegated keel merge stage that has machine oracles only. The GitHub merge stays human. | S | `delegated-plan-approval`, `ship-loop-closure` | moor 0.17.x |
| **B · Platform (any time after 0)** | `apple-container-runtime` (moor) | A `Runtime` trait behind `compose.rs` with an Apple `container` backend (one VM per container). Selftest and e2e pass on both. The posture records which runtime ran. | L | Phase 0 | when ready |
| | `inner-fence` (moor) | Anthropic `sandbox-runtime` turned on inside the image as a second fence, failing closed if it can't start | S | Phase 0 | when ready |
| | `signed-bundles` (keel) | Bundle manifest as an in-toto statement, signed with `cosign sign-blob` using a local key | M | Phase 0 | when ready |
| | `retrieval-trial` (moor) | Serena in the image as an MCP server, measured against keel retrieve on the same specs. Keep the winner. | S | Phase 1 (to measure tokens) | when ready |

| **C · Source sync** (see below) | `host-clone-guard` (moor) | `moor import` records the source clone's path in the manifest and installs local-only `pre-commit`/`pre-push` hooks there that refuse with "this project is built in moor sandbox `<name>`". `MOOR_ALLOW_HOST=1` overrides once. | S | none | moor 0.12.x |
| *parallel* | `drift-check` (moor) | `moor next` and `moor doctor` compare three heads: the sandbox, origin (a host fetch, as `doctor` does now) and the recorded host clone. Each finding names the one fixing command. | S | `host-clone-guard` | moor 0.12.x |
| | `host-mirror` (moor) | `moor mirror` fetches the sandbox's branches into the host clone as `refs/remotes/moor/*` over a bundle stream: read-only, needs no credential, never touches the clone's own branches or working tree | S | `host-clone-guard` | moor 0.13.x |
| | `adopt-host-work` (moor) | `moor adopt <branch>`: committed host-clone work enters the sandbox as a bundle on a new `host/<branch>` branch and is gated with `moor go --check` before it can join a spec | M | `host-clone-guard` | moor 0.13.x |
| | `ship-loop-closure` (moor) | `ship` checks for conflicts with origin trunk first (`git merge-tree`, no tree changes) and refuses with a re-gate hint on conflict. It records the PR number. `moor next` checks the PR on the host: merged → runs `moor sync` and deletes the sandbox branch; closed unmerged → says so. | M | `drift-check` | moor 0.13.x |

**Not planned yet:** L4 (intake and parallel work across specs). It is planned only after L3 has run for a month without a human rejecting a delegated decision.

## Unsolved problem: where the code lives

### What the code does today

- **Credentials never enter the sandbox** (ADR-0014). Every credentialed git operation runs on the host with `gh auth token`, and code crosses only as a `git bundle` over `docker exec` stdin or stdout.
- **The code lives in the sandbox** (the `workspace` volume). `moor import <path>` copies a local clone in once (`import_cmd.rs`, `git bundle create --all`) and records nothing about where it came from. `moor new --github` clones on the host into a scratch directory, streams it in, and deletes the scratch.
- **The host keeps no standing clone**, by design. `moor ship` commits in the sandbox, bundles just that branch out, fetches it into a scratch repo, pushes and opens the PR, then deletes the scratch and puts the sandbox back on trunk (`ship_cmd.rs`).
- **Trunk comes in on request.** `moor sync` updates the trunk ref and `moor pull` fast-forwards the current branch (ADR-0017).

### The tension

There are up to three copies of the project, and moor knows about only one of them:

| Copy | Writable by | moor knows it exists? |
|---|---|---|
| Sandbox workspace | the agent, through moor | yes |
| GitHub | the host's `gh` credential | yes (`github_repo` in the manifest) |
| The host clone you imported from, or any other clone on the host | you, and any host-side LLM | **no** |

So it drifts in five ways:

1. **Host edits.** You, or an LLM working on the host, open the old clone, change code and commit or push it. The sandbox never sees that work, and nothing tells either side.
2. **Stale trunk.** A host push or a merged PR moves origin's trunk, but the sandbox builds the next spec on its old trunk until someone runs `moor sync`. ADR-0017 made the "behind" count truthful, but nothing refuses to build on a stale trunk.
3. **Open loop after ship.** `ship` returns the sandbox to *its* trunk, which doesn't include the shipped work until the PR merges and someone syncs. moor never learns whether the PR merged, closed or conflicted, so the next spec can start on top of nothing.
4. **Conflicts found too late.** `ship` pushes without checking the branch against origin's current trunk. A conflict surfaces on GitHub after the gates have passed.
5. **No sanctioned way back in.** When a host edit is legitimate, its only route into the sandbox is pushing to GitHub and then `pull`/`sync`. That route is unguarded, and it's easy to skip.

**Do you need the code on the host?** Not a *writable* copy. The host has three real needs, and each has a narrower answer:

| Need | Answer |
|---|---|
| Read and review the code (IDE, diffs, a host LLM asked to explain it) | A read-only view: `moor mirror` puts the sandbox's branches in your clone as `moor/*` remote refs. |
| Run the code on the Mac (a GUI, the iOS simulator) | Run it from GitHub *after* the merge, like any reviewed PR. Running unreviewed agent code on the host steps outside the sandbox, which is the thing moor exists to prevent. |
| Make an emergency fix by hand | Allowed, but it comes in through one guarded door: `moor adopt`, then gates. |

### Resolution: one writable copy, GitHub as the meeting point, the host reads

1. **The sandbox is the only place a moor project's code is written.** GitHub is where finished work meets the world. The host holds only *views*: remote refs, never a second working line of history.
2. **Mark the host clone** (`host-clone-guard`). moor knows where you imported from, and that clone refuses commits and pushes with a message naming the sandbox and the `moor` command to use. Git hooks work for every tool, human or LLM, because all of them commit through git. This guards against confusion, not attack: `--no-verify` bypasses a hook, and the sandbox boundary is what defends against malice.
3. **Detect drift where you already look** (`drift-check`). `moor next` and `moor doctor` compare sandbox, origin and host clone, and name the one command that fixes each finding:
   - trunk behind → `moor sync`
   - host commits the sandbox lacks → `moor adopt`
   - PR merged → `moor sync`
4. **Let the host see without writing** (`host-mirror`). Sandbox branches become `refs/remotes/moor/*` in the host clone. The transfer is fetch-only over the existing bundle stream: no credential, and nothing in the clone's own branches or working tree changes.
5. **One door in for host work** (`adopt-host-work`). Committed host work lands on its own `host/<branch>` in the sandbox, never on the active branch, and is gated (`moor go --check`) before a spec can use it. Uncommitted host changes are refused: commit them first.
6. **Close the ship loop** (`ship-loop-closure`). Check for conflicts with origin trunk *before* pushing. Remember the PR. Notice when it merges, then sync and clean up, so the next spec always starts from what's actually on trunk. Autopilot (Phase 2) and draft PRs (Phase 5) depend on this, because an unattended loop can't rely on a human remembering to sync.

**This does not apply to moor's and keel's own repositories.** They are trusted code developed on the host. The rule is for projects moor sandboxes.

## Exit tests: what must be true to start the next phase

| Phase | Exit test |
|---|---|
| 0 | In a live sandbox, the agent user runs `keel approve` and the stage still reads **absent**. `tests/e2e.sh` proves it. `docs/THREAT-MODEL.md` marks self-approval closed. |
| 1 | A run given `KEEL_MAX_BUDGET_USD=0.01` ends `blocked`, and its spend is in the run's evidence. `moor spend` shows that run. |
| 2 | Autopilot takes an approved spec through plan and build unattended and stops at plan approval. The strategy hash is in the chain. A second `moor go` during an autopilot run is refused by the lock. |
| 3 | `moor selftest` finds no real model key in the sandbox's environment. An exhausted virtual key stops a run mid-call. |
| 4 | At least 30 shadow decisions with **zero** would-approve-of-rejected. The monitor's ControlArena result is recorded. The policy-analysis test passes. |
| C | A commit attempted in the imported host clone is refused, naming the sandbox. A host commit made with the override shows up in `moor next` as "adopt". After a PR merges, `moor next` syncs trunk, and the next spec's branch starts from the merge commit. |
| 5 | Each delegated decision traces to a policy hash, a gate verdict and a monitor verdict in the chain. L3 only on repos whose merge-stage oracles are all `cmd` or `test`. |

## Freezes, effective now

No new feature work in: keel `map/`, `retrieve/`, `lesson/`, `failure/`, `cmd/bench.rs`, and moor `studio/`. Fixes and dependency bumps only. `retrieval-trial` decides the future of `map/` and `retrieve/`. `monitor-evals` replaces `bench`.
