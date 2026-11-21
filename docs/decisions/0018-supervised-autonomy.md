# ADR-0018: supervised autonomy — the operator signs a policy, gates say yes, a supervisor can only say no

**Status:** Accepted
**Date:** 2026-11-21

## Context

Every moor command so far assumes the operator is at the keyboard. `moor
recipe` (ADR-0005) drives keel's pipeline from a loosely-described
outcome, but it stops at every approval and is resumed by re-running it.
`moor go`, `moor studio` and `moor ui` all wait for a person. That was
deliberate: keel's approvals are "the decision the whole pipeline is built
around" (THREAT-MODEL.md, "Assets"), and a person typing them is what
made them mean something.

The operator now wants agents to work unattended, with a supervisor
watching them, and accepts that some of moor's design principles will
have to bend to allow it. This ADR says which ones bend, which ones do
not, and the rule that decides between them, before any code is written,
so each change that follows has a stated reason to point at.

### A checkpoint that only holds while someone is watching

Checked before designing anything: **any process in the sandbox can
record a keel approval.** `keel approve` takes `by` from git's
`user.name` (falling back to `$USER`) and has no terminal or identity
check (keel `src/approval.rs`, `current_user`, unchanged at 0.14.1). Run
non-interactively, with stdin from `/dev/null` and `user.name` set to
`agent`, it recorded `approved spec stage of 'demo' as agent`, overriding
a G0 that had failed, and exited 0. That run used keel 0.10.0 in a scratch
repository, not a live sandbox. The source path is the same in 0.14.1, the
version the image pins.

`moor-mcp` defines no `approve` tool, and `moor ask`, `moor studio` and
`moor recipe` deny the shell (ADR-0008's correction). But builds started
by `moor go` run through keel's own driver instead: `claude --print`
with no `--disallowedTools`, or keel's Copilot driver,
`copilot -p --allow-all-tools --allow-all-paths`. Either way the build
agent has a shell, and keel is on its `PATH`. While the operator looks at every stage, a self-recorded approval
would probably be noticed. Unattended, nothing would notice it. Of all
the controls moor has, this is the one autonomy would quietly turn
decorative.

## Decision

### The rule: asymmetric authority

**A policy the operator signed, together with keel's mechanical gates, is
what may say yes. A supervisor that is a model may only say no, or hand
the decision back to the operator.**

This is keel's P1 ("gates, not virtue") extended to a second judge, and
the same shape as keel's ADR-0017, where the adversarial reviewer is
additive and advisory by default. It is also what the evidence on AI
control supports. A trusted model watching an untrusted one caught about
62% of attacks in Greenblatt et al.'s baseline setting (arXiv 2312.06942),
and later work showed the watched model can prompt-inject its monitor,
with resampling suspicious actions turning that into a best-of-n attack
(Terekhov et al., ICLR 2026). A monitor is a filter. If it can grant, a
successful injection grants. If it can only veto, a successful injection
costs a missed veto, and the gates and the policy still stand.

### Roles, checked against the Rule of Two

Until prompt injection is solved, Meta's Agents Rule of Two says an agent
in one session should combine no more than two of: (A) untrusted input,
(B) sensitive access, (C) changing state or reaching outside. DeepMind's
CaMeL makes the same split structurally: the planner that holds authority
never reads untrusted content, and the model that reads it has no tools.
Each role moor will have is placed so it holds at most two:

| Role | Where it runs | (A) | (B) | (C) |
| --- | --- | --- | --- | --- |
| Worker (the agent CLI) | The sandbox, unchanged | Yes | No: model credential only | Workspace only. No push, no approve. |
| Judgment monitor (a model) | A throwaway container: `--rm`, no secrets but its own, egress to the model API only, workspace read-only | Yes | No | No: returns a schema-checked verdict, calls no tools |
| Supervisor (`moor autopilot`) | The host, as deterministic code | Only through strict parsers (`keel.next/1`, slug shape, `keel.reviewresult/1`) | Yes | Yes, within the policy |
| Operator | The host | — | — | Grants and revokes policy, approves intent and release |

The supervisor has no model in its decision path. It is the privileged
role in CaMeL's sense, played by code that untrusted text cannot argue
with.

### What bends

1. **A human approves every stage → a human approves a policy.** A
   policy lives on the host (`~/.moor/projects/<name>/policy.yaml`, never
   mounted), is granted at a terminal behind two distinct confirmations
   like approval itself, and is chained by hash as `kind: "delegation"`.
   It names the stages it covers, the conditions each must meet (every
   gate green, blast radius and diff size, no new egress host, no
   tripwire since the spec was approved, no human oracle pending), a
   budget, and an expiry after which it lapses unless re-granted. An
   approval given under it records the policy's hash, so changing the
   policy supersedes its approvals the same way editing a spec does
   (keel ADR-0003). **Spec approval is never delegated.** It decides what
   "done" means, and it is the stage most exposed to injected text, such
   as an issue body.
2. **No daemon → one loop, not a server.** `moor autopilot` runs while
   the operator leaves it running. It keeps no state of its own: each
   pass re-derives everything from `keel next --json` and the host chain,
   so killing it at any point loses nothing, and restarting it is the
   resume mechanism, as re-running a recipe is now. It opens no inbound
   socket. It reaches the operator only outbound, through a local
   notification that carries project, kind and nothing from the sandbox.
3. **Serial, one spec at a time → parallel, behind a lock.** Several
   projects at once (each already has its own sandbox), and within a spec
   keel's `--waves` (keel ADR-0016, one worktree per task). This needs the
   workspace lock THREAT-MODEL.md deferred ("it needs a lock with a
   defined staleness rule") to exist first.
4. **No unattended build retry → bounded retries under a hard budget.**
   ADR-0005 refused to loop on a failing build because real code with full
   tool access was iterating with nobody watching. That reason stands. The
   answer is a ceiling, not a loop: retries, runs per day and wall-clock
   per run come from the policy, and are enforced on quantities the host
   observes itself. A token count read from the agent's own transcript is
   a claim. It can be shown, but a budget is not enforced on it.
5. **Subscription sign-in for every project → an API key for a project
   that runs unattended.** This revisits ADR-0002 per project, not
   globally. It makes the credential-injecting gateway possible, so an
   unattended worker never holds a credential worth stealing, and it turns
   metered tokens into evidence. A project left on subscription sign-in
   stays at the levels below that need neither.

### What holds

- **The agent cannot advance its own work.** Strengthened, not relaxed:
  see the first prerequisite below.
- **Sandbox output is a claim; what the host observes is evidence.** The
  supervisor's verdicts are host-authored. Everything they were computed
  from stays `source: "sandbox"`.
- **Approvals bind to a hash** (keel ADR-0003), and delegated ones bind to
  the policy's hash as well.
- **Budgets are ceilings** (keel ADR-0004), and they become the stop
  condition for unattended work.
- **ADR-0009's test** applies to every supervisor control: name the
  host-side asset it protects and the path by which the container reaches
  it.
- **Lessons are promoted only with the operator's sign-off** (keel P6).
- **No bind mount, and code leaves only through `moor ship` on the host.**
  The worker never gets push. `ship` opens the pull request, `keel cover`
  checks it, and the operator merges it on GitHub. keel's merge stage is
  not GitHub's merge.
- **keel is a conductor, not an agent loop.** The judgment monitor is one
  model call with a fixed output schema. It is not a second agent, and the
  worker stays whichever agent CLI the project uses.

### Prerequisites, in order

Nothing runs unattended until the first three exist.

1. **Approvals are held by the runtime, not the sandbox.** A keel runtime
   contract in the same family as `KEEL_RUNTIME_ATTESTATION`:
   `KEEL_RUNTIME_APPROVALS=<path>`. When it is set, keel reads standing
   only from that file and refuses `keel approve` inside the sandbox. moor
   keeps the authoritative log on the host, writes it as root into
   `/run/moor` as a `0444` file, the way `posture.json` is written, and
   chains each approval as host-authored. `moor approve` becomes a host
   write instead of a `docker exec`. This is additive to keel's spine.
   `tests/e2e.sh` proves it the way it proves the posture file: as the
   agent user, run `keel approve`, and assert the standing does not move.
2. **Approval provenance is checked.** Every approval folded from keel's
   sink must match a host-authored approve entry in the chain. One that
   does not is a `tripwire`. This needs no keel change, and it covers
   existing projects until the first prerequisite reaches them.
3. **The workspace lock.** `ask`, `recipe`, `go` and `autopilot` all take
   it. moor's ADR-0016 advisory `flock` serialises appends to the chain, which
   is a narrower job: it orders writes to one file, not work in one
   workspace. It is the pattern to extend, with a staleness rule tied to
   the holder's exec.

### The levels, each earned before the next

| Level | The operator decides | The supervisor decides | Moves up when |
| --- | --- | --- | --- |
| 0 (today) | Every step | Nothing | — |
| 1 | Every approval | Mechanical steps, across projects, within budget | A week with no lock conflict, no budget overrun and no false alarm the operator overrode |
| 1.5 (shadow) | Every approval | What it *would* decide, chained as `supervisor-verdict` | At least 30 decisions with **none where it would have approved something the operator rejected** |
| 2 | Spec and merge | Plan approval within the policy | Two weeks with no delegated plan the operator would have rejected |
| 3 | Spec and the GitHub merge | keel's merge stage when only machine oracles remain; `ship` opens a draft pull request | Pull-request numbers the operator trusts |

Each level is its own spec, and moving up is a decision recorded in the
policy, not something the supervisor does to itself.

### More than one agent

Adding agents does not change who approves. The table above holds however
many there are. What changes is how many rows the Rule of Two table has, so
each new agent is placed in it before it runs. There are four shapes, and
moor supports three:

1. **Across projects.** Each project already has its own sandbox, volume,
   network and secrets, so running several at once is the autopilot
   working through more of them, each under its own workspace lock. Nothing
   is shared between them, which THREAT-MODEL.md already requires.
2. **Within a spec, in waves.** keel's `--waves` gives each task in a wave
   its own worktree at the same base commit and applies the patches one at
   a time, in task order (keel ADR-0016). G1's `wave-isolation` refuses a
   plan where two tasks in one wave claim the same file. The agents share
   one sandbox because they share one project's trust domain.
3. **By role.** Each role gets its own tool grant, as `moor recipe` already
   does: a spec drafter that can only `Write`, a builder with the full
   toolchain, a monitor with no tools at all. The judgment monitor should be
   **a different vendor's model from the worker it reviews.** A model
   monitoring a copy of itself was close to 0% safe in Greenblatt et al.,
   and a second vendor is the cheapest way to make collusion harder.
4. **A manager model handing out work (not supported on the host).** A
   worker that splits its own task among subagents, as Claude Code's are,
   is a detail inside the sandbox: it stays in the worker's row, with the
   worker's grants. On the host, breaking work down is keel's job: it lives
   in `plan.md` and `tasks.md`, which are gated and approved. A model on
   the host that decides who does what next would be a supervisor with
   authority, which this ADR rules out.

**Agents never message each other.** A handoff is a keel artefact (a
spec, a plan, a task list, a diff, a gate verdict), written into the
workspace, hashed, and checked by a gate before the next agent reads it.
There is no agent-to-agent channel, MCP or otherwise, so no agent's text
reaches another except through something a gate has checked and the chain
has recorded. This is keel's P5 ("replay or it didn't happen") applied to
the space between agents.

What limits parallelism is the budget, not the design: the policy's
per-day ceilings apply across all of a project's agents together, and the
Mac's memory and the model provider's rate limits apply across all
projects.

### Built from open source at the edges, not the spine

The part of this design that is moor's and keel's own is small: the gates,
approvals bound to a hash, the hash chain, and the host-side record that
separates what moor observed from what the sandbox said. No open-source
agent platform looked at while writing this ADR keeps that separation or
binds approvals to content (keel's `docs/comparison.md` found the same for
the spec-driven tools it compares). That part is kept.

Everything around it should be open source where a good option exists,
chosen through the same ADR-0009 test as anything else:

| Edge | Open-source option | Status |
| --- | --- | --- |
| Isolation runtime | Apple's `containerization` (Apache-2.0), one VM per container | To evaluate before level 3 |
| Workers | OpenHands or OpenCode, behind a keel driver | Optional. keel's driver contract and conformance suite are built for this. |
| Judgment monitor | Meta's LlamaFirewall (AlignmentCheck) | A candidate, behind keel's reviewer contract |
| Testing the monitor | UK AISI's ControlArena | Red-team the monitor before level 1.5 counts its numbers |
| Attestation | in-toto statements, Sigstore signatures | Level 3 and above |
| Egress | tinyproxy (in use); mitmproxy for an API-key gateway | Unchanged, plus the gateway |

Each one plugs into a contract that already exists: a runtime produces
`keel.posture/1`, a worker is a keel driver, and a monitor speaks
`keel.reviewrequest/1`. Swapping one out is therefore a change at an edge.
The spine stays the same.

### Keep the code, or carry the concepts onto newer technology?

The operator asked whether the right move is to keep moor's and keel's
*concepts* and rebuild them on newer, open-source technology, rather than
keep developing this code. This section is that decision. The case for
translating comes first, at full strength, because the people asking the
question are also the people who wrote the code.

**The case for translating.**

- **The code is young, large, and maintained by one person.** moor is about
  15,800 lines of Rust plus a 1,700-line page, with 273 tests, written
  since 2026-09-11. keel is about 25,400 lines with 604 tests. Two coupled
  codebases with one maintainer have a bus factor of one, and both wrap
  agent CLIs that change shape between releases (`claude` is installed
  unpinned).
- **Its guarantees have repeatedly been claimed before they were true.**
  The `approve` verb was "absent from the agent's world" until a shell
  reached it (ADR-0008's correction). The docs described a canary-token
  body scan that never existed. The egress fold can skip lines after a
  restart. And, as this ADR found, any shell in the sandbox can record an
  approval. Every one was caught, and that counts for the code. But it is
  also the pattern most likely to repeat in new code written by the same
  process.
- **Part of keel overlaps where the vendors are already converging.**
  Repository maps and retrieval (keel P4, about 3,400 lines across `map`
  and `retrieve`), projections into agent context files (P2), and the
  lesson system (P6) sit where agent vendors now ship agentic search,
  `AGENTS.md`, skills and memory. keel's own ROADMAP says the evidence
  behind those parts is thin: three lessons in force, and every number
  measured by keel on itself.
- **Standard formats exist for some of what keel invented.** in-toto
  statements and Sigstore signatures for provenance, OpenTelemetry for
  traces. GitHub's required reviews, with stale approvals dismissed on a
  new commit, already bind a human approval to a hash at merge.
- **Newer runtimes isolate better than this one.** A VM per container
  (Apple's `containerization`, Docker Sandboxes) removes the shared kernel
  ADR-0001 accepted.

**The case against.**

- **The part that is unique to this design has no open-source
  equivalent to translate onto.** It is the separation of host evidence
  from sandbox claims, approvals that are bound to a hash *and* held where
  the agent cannot write, gates that can fail, and a bundle anyone can
  verify offline. No agent platform looked at for this ADR does that.
  "Translating the concepts" therefore means writing them again on top of
  a platform whose own state the agent can write, which is option 5 below
  under another name.
- **That part is small.** keel's chain is 252 lines, its runtime contract
  389, `cover` 163. Add the gates, specs, evidence, review, drivers and
  trajectory, and the whole spine is about 8,900 lines. moor's boundary
  (compose, posture, audit, egress fold, secrets, the session and the MCP
  server, ship) is about 4,400. A rewrite's cost lands mostly on
  code that is already plumbing over open source: Docker, tinyproxy, git,
  `gh`.
- **The tests hold knowledge that cannot be carried over as a concept.**
  That `--allowedTools` auto-approves rather than restricts, that it is
  variadic and swallows the prompt, that `subtype: success` comes back on
  a failed turn: each was found live and is pinned by a test. A rewrite
  starts over at the point where those were still unknown.
- **Formats already have readers.** `keel.chain/1` and `keel.posture/1`
  are frozen, and the `keel cover` action checks pull requests against
  them. Changing the format means changing what every bundle written so
  far proves.
- **A rewrite buys parity, not progress.** For months, the visible result
  would be the same guarantees on new code, with the autonomy work
  stopped. That is the classic second-system trap, and it would hit
  hardest on a one-person project.

**The question under the question.** Does a solo developer need
tamper-evident evidence at all? Attended, mostly not: the operator saw
every step, and nobody else reads the bundles. Unattended, yes. The chain
is how the system shows *the operator* what happened while they were away,
and the approval-provenance check this ADR depends on only exists because
the chain does. Autonomy is what turns keel's evidence machinery from
over-built into required.

**Decision: don't translate. Keep the spine, shrink what isn't spine,
replace the edges, and make the concepts portable as formats rather than
as a rewrite.**

1. **Keep** keel's gates, specs, approvals, chain, evidence, review,
   drivers, `cover` and runtime contract, and moor's sandbox boundary and
   host record. These are the product.
2. **Shrink.** Recommend that keel freeze its repository map, retrieval
   service and benchmark: no new work, retired if usage doesn't justify
   them. Keep projections and lessons only as long as they earn their
   lines. That is keel's decision to record, not this ADR's.
3. **Replace at the edges,** as the table above sets out: the isolation
   runtime, the monitor, attestation. Pin the agent CLIs.
4. **Make the concepts portable.** Export keel bundles as in-toto
   statements, signed with Sigstore, so that standard tools can verify
   them without keel. That carries the concepts onto open technology where
   it gives other people leverage, and it costs an exporter rather than a
   rewrite.
5. **Fix the pattern, not the language.** The recurring failure was
   guarantees stated before they were proven. The answer is in the
   process: every guarantee in THREAT-MODEL.md gets a test that attacks
   the boundary (as `tests/e2e.sh` does for the posture file), and a doc
   claim without one is marked unproven.

**Revisit this decision if any of these becomes true:**

- Someone other than the operator needs to use it. Then approvals belong
  in GitHub reviews and builds in keel's CI runtime, not on one Mac, and a
  GitHub-native design should be weighed seriously.
- An open-source agent platform ships host-side evidence that the agent
  cannot write, and approvals bound to a hash.
- For three months, more of moor's commits keep up with agent-CLI churn
  than move it forward.
- Moving to a VM-per-container runtime turns out to need most of `compose`,
  `posture` and the exec path rewritten anyway. Then rewrite those, and
  only those.

## Options considered

### 1. Stay attended (rejected)

Leaves every guarantee as it is, and is the choice this ADR overrides at
the operator's request. Rejected as the end state, not as the default: a
project with no policy behaves exactly as it does today.

### 2. A model supervisor that may approve (rejected)

The common design: an orchestrating model reviews the worker's output and
advances the pipeline when satisfied. It puts an injectable judge in the
one place moor's design says must not be injectable, on evidence that
monitors are both imperfect and attackable. It is ADR-0009's mistake one
layer out: a control that looks like a checkpoint and is not one.

### 3. A workflow engine (Temporal, Cloudflare Workflows) (rejected)

Durable waits on a human signal, replay after a crash. These are the right
properties, at the wrong weight for one operator on one Mac: a server, a
database and workers, all new trusted code on the host. keel's chain is
already a log the supervisor can replay, and `keel next --json` is already
the durable "where are we", so the pattern is kept and the product is not.

### 4. An agent framework for the worker (rejected)

Rebuilding the worker on an agent SDK gives hooks and a permission
callback in-process. It breaks keel's conductor stance, it drops Copilot,
and those hooks would run inside the sandbox, where they are
claims. Claude Code's managed settings and auto mode stay, as an inner
layer that is labelled advisory.

### 5. An open-source agent platform as the core (rejected)

OpenHands, Open SWE and similar platforms already run agents
autonomously in sandboxes, and adopting one would get unattended work
running sooner. In each, the orchestrator's own state is the record, and
the agent can write that state. Building the evidence-vs-claim split and
hash-bound approvals on top of one would mean rebuilding moor and keel
inside someone else's architecture. If the goal were autonomous output
alone, without proof of how it was produced, this would be the right
choice. It is not the goal here.

### 6. Agents coordinating over a message protocol (rejected)

Agent-to-agent protocols, or MCP between agents, would let a planner
direct builders and builders ask reviewers. Each message is untrusted
text from one agent landing in another's context with no gate in between,
which is how an injection travels through a system of agents. Handoffs
through gated keel artefacts carry the same information, and leave a
record.

### 7. Keep the concepts, rebuild on newer open-source technology (rejected, with conditions)

Weighed in full under "Keep the code, or carry the concepts onto newer
technology?" above. Rejected because the part unique to this design has no
open-source base to rebuild onto, is small, and is backed by tests that
record findings made against live systems. The concepts move onto open
technology as exported formats (in-toto, Sigstore) instead. The conditions
under which this should be reopened are listed there.

## Consequences

- moor gains its first long-running process. Its safety rests on having
  no state worth losing, so "kill it at every step and restart" is a test
  it must pass, not a property it asserts.
- keel gains a runtime contract, so the change starts in keel and
  reaches moor through a keel version bump, the same path as the posture
  attestation.
- The chain gains kinds (`delegation`, `autopilot`, `supervisor-verdict`,
  `halt`). They are host-authored, and keel's `keel chain verify` accepts
  them with no moor-specific knowledge, as it does every kind today.
- `moor halt [project]` pauses the sandboxes and chains a `halt`. The
  supervisor will not act after one until the operator resumes it. A
  tripwire, a provenance mismatch, a monitor veto or an exhausted budget
  triggers the same halt, without asking.
- A longer unattended run raises the cost of the kernel escape ADR-0001
  accepted for attended work. A runtime with a kernel per sandbox (Apple's
  `container`, one VM per container on macOS 26) is a candidate to
  evaluate before level 3. It would need its own posture derivation,
  since there is no `docker inspect` to read.

## Test for future autonomy proposals

ADR-0009's test, plus one question: **if the model in this design were
prompt-injected, what could it make happen?** If the answer is anything
other than "nothing, or a missed veto", the design gives a model authority
this ADR reserves for gates and the operator.
