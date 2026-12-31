# `PLAN.md` Template and Workflow Guide

This file documents the phased implementation-handoff workflow used in `PLAN.md` and provides a
project-agnostic template you can drop into any software repository.

## Why this format works

Most project plans rot after the first few commits: decisions get relitigated, old phases bloat
the file until nobody reads it, and agents or engineers keep rediscovering the same quirks.
This format avoids those failure modes with seven habits:

1. **Cold-start handoff.** `PLAN.md` is written so a new agent or engineer can read it top to
   bottom once and immediately work the first phase not marked `[x]`.
2. **Code is the source of truth.** Whenever code and `PLAN.md` disagree, trust the code and
   update `PLAN.md` in the same phase.
3. **Decision provenance.** Every settled choice is recorded in **Decisions** with its source
   (`request`, `asked`, or `default`) and an explicit **Out of scope** list. Implementers do not
   reopen settled rows; if one proves unworkable, they stop and ask the project owner.
4. **Reuse before adding.** Every phase declares the existing seams it must reuse or refactor
   before introducing new code.
5. **Bounded size.** Completed phases and their progress logs move into immutable per-phase
   files under `history/`, leaving a one-row index in `PLAN.md`. Source files are kept under a
   hard line limit (default 1000 lines, split to under 500) checked by a script.
6. **Honest verification logs.** Progress entries record exact commands run, measured `wc -l`
   counts for large files, hand-check observations, and anything deliberately **not** checked.
7. **Knowledge kept apart from the plan.** Verified facts, third-party quirks, pitfalls, and
   how-tos live in `knowledge.md`, beside `PLAN.md`. The plan says what to build; the knowledge
   file says what is known about the ground it is built on. A phase adds what it learned in
   its own commit, so the lesson outlives the phase's move to `history/`, and a wrong entry is
   corrected instead of being buried under newer ones.

---

## Workflow lifecycle

### 1. Bootstrapping a new project

1. Copy everything between `<!-- BEGIN PLAN.md TEMPLATE -->` and `<!-- END PLAN.md TEMPLATE -->`
   below into `PLAN.md` at the root of the new repository.
2. Fill in **Rules for this work**, **Decisions**, **Architecture**, **Implementation notes**,
   **Gaps**, **How to verify each phase**, and your initial phases (starting at Phase 0 for
   repository scaffolding, line-check script, and initial contract docs).
3. Create `knowledge.md` at the repository root (template at the bottom of this file). Put in
   it what planning already confirmed about the code base, its dependencies, and its tools.
   Give each entry its date and say how it is known; mark a fact that was read but not built
   or run as such.
4. Create `history/plan-log.md` (template at the bottom of this file) and add your initial
   planning entry, including what you read and what you have **not** checked yet.
5. Add a line-check script (such as `scripts/check-lines.sh`) in Phase 0 so the line limit is
   enforced automatically from the start.

### 2. Working a phase

1. Read `PLAN.md` top to bottom once, and **Pitfalls** and **Measuring and testing** in
   `knowledge.md`. Find the first phase under **Phases** that is not `[x]`.
2. Mark the phase heading `[~]` (in progress) and work its numbered steps in order, updating
   each step's checkbox as you complete it.
3. Follow **Reuse** strictly: reuse an existing helper/module, else refactor one, else add new
   code. Split any file that would hit the hard line limit.
4. Run every applicable automated check in **How to verify each phase** and perform every
   "check by hand" item listed in the phase.
5. Add a dated entry to **Progress log** summarizing:
   - what was built or changed,
   - automated checks run and pass/fail counts,
   - measured `wc -l` counts for files near or above the warning threshold,
   - manual hand-check steps and exact observed output,
   - anything not checked or deferred.
6. Update **Status**, **Line budget**, and any **Architecture** / **Configuration** / **Gaps**
   rows affected by the phase.
7. Update `knowledge.md`. Add every fact the phase confirmed, every quirk or trap it hit, and
   every command or hand-check sequence a later phase would otherwise have to work out again.
   Correct or remove any entry the phase made untrue. The progress log says what happened on
   the day; `knowledge.md` says what stays true afterwards.
8. Archive the finished phase in the same commit:
   - Create `history/phase-NN-<slug>.md` (format at the bottom of this file) with the completed
     phase section (all boxes `[x]`) and its **Progress log** entries.
   - Replace the phase section in `PLAN.md` with one row in the completed-phases table under
     **Phases** (and optionally a short summary line).
   - Clear the moved entries from **Progress log** in `PLAN.md`.
9. Make one commit with the phase's prescribed one-line commit message. The `knowledge.md`
   changes are part of it.

### 3. Planning new waves of work later

1. Ask the project owner any genuinely open questions; record reasonable defaults for the rest.
2. Append dated summaries to **Decisions** (`request YYYY-MM-DD`, `asked YYYY-MM-DD`, or
   `default YYYY-MM-DD`) and update **Out of scope** if boundaries changed.
3. Add a design subsection under **Architecture** (and/or **Implementation notes**) for the new
   batch of phases, plus any new rows in **Gaps** (including an `unverified` row if applicable).
4. Put the facts you read while planning in `knowledge.md`, with the date, the version or
   commit they were read from, and a plain statement of whether anything was built or run.
5. Place the new phases under **Phases**, above **Example phase (template — do not implement)**,
   using the example phase's structure.
6. Record the planning update in `history/plan-log.md` (not in a phase file) without changing
   code.

### 4. Splitting knowledge out of an existing `PLAN.md`

A plan written from an older copy of this template keeps its facts and pitfalls under
**Implementation notes**. To move it to the current shape:

1. Create `knowledge.md` from the template at the bottom of this file.
2. Move the fact, quirk, pitfall, and how-to subsections into it word for word, and keep their
   names. Rules, invariants, recipes, and **Configuration** stay in `PLAN.md`, because phases
   are written against them.
3. Leave a short paragraph under **Implementation notes** that names the moved sections and
   says they are in `knowledge.md` now. Files in `history/` refer to those names in bold and
   are never edited, so the names must still resolve.
4. Point every remaining reference in `PLAN.md` at the new file: the preamble, **Rules for this
   work**, the repository layout, the close-out convention, the example phase, and each phase
   that reads or records a fact.
5. Check the move mechanically: every line removed from `PLAN.md` is present in
   `knowledge.md`.
6. Record the split in `history/plan-log.md`.

---

## Section-by-section reference

| Section | Purpose | When to update |
| --- | --- | --- |
| Preamble & legend | Cold-start orientation, active work pointer, source-of-truth rule, checkbox legend | When adding or finishing phase batches |
| **Rules for this work** | Non-negotiable engineering invariants, quality gates, and archiving rules | Rarely; only when adding a subsystem or changing project-wide policy |
| **Decisions** | Settled design choices with provenance (`request`, `asked`, `default`) and explicit out-of-scope boundaries | Only by the project owner or during explicit re-planning |
| **Architecture** | System diagram, repo layout, module ownership, interface contracts, data model, and planned feature designs | Whenever modules, endpoints, schemas, or new feature waves are added/changed |
| **Status** | Compact machine/human-scannable snapshot of repo, toolchain, dependencies, test suites, and phase progress | At the end of every phase |
| **Implementation notes** | Non-obvious invariants, rules, and recipes that phases are written against, the **Configuration** tunables, and a pointer to `knowledge.md` | Whenever an invariant, recipe, or config variable is added or changed |
| **Line budget** | Measured `wc -l` counts for the largest files so splits happen proactively before hitting the hard limit | At the end of any phase that grows or splits a tracked file |
| **Gaps** | Accepted trade-offs, known limits, and unverified assumptions | When planning new waves or when an unverified item is confirmed/resolved |
| **Phases** | Index table of archived phases, active phase checklists, and the permanent **Example phase** template | Every phase (start, complete/archive) and when planning new phases |
| **How to verify each phase** | Exact commands and Definition of Done per subsystem | Whenever a new toolchain, test suite, or subsystem is introduced |
| **Progress log** | Scratchpad for dated entries of the currently active phase (archived on completion) | During each phase; emptied into `history/` when the phase commits |

`PLAN.md` has two companions that are not sections of it:

| File | Purpose | When to update |
| --- | --- | --- |
| `knowledge.md` | Verified facts about the code base and third-party tools (with version + date), measuring and testing how-tos, pitfalls, hand-check sequences, and quirks of the implementer's own tools | In every phase that learns something; entries are corrected or removed when they stop being true |
| `history/` | One immutable file per finished phase, plus `plan-log.md` for entries that belong to no phase | When a phase commits; never edited afterwards |

Where a thing goes:

| What it is | Where it goes |
| --- | --- |
| A choice the owner made or a default the planner chose | **Decisions** in `PLAN.md` |
| How a feature is meant to work | **Architecture** in `PLAN.md` |
| A rule, invariant, recipe, or tunable the code must follow | **Rules for this work** or **Implementation notes** in `PLAN.md` |
| What was done and seen on the day | **Progress log**, then the phase's file in `history/` |
| What is true about the code, a dependency, or a tool, and will still be true next phase | `knowledge.md` |
| Something not yet verified | **Gaps** in `PLAN.md`, until a phase confirms it and writes the result to `knowledge.md` |

---

<!-- BEGIN PLAN.md TEMPLATE -->

# <Project Name>: implementation handoff

This file is the work plan for <Project Name>. It is written so another agent or engineer can
pick it up cold. Read it top to bottom once, then work the first phase that is not `[x]`.

The workspace starts with <describe initial state, e.g. an empty repository / an existing
codebase / a read-only reference in `vendor/<ref>`>. The goal is to build <concise summary of
the product, primary components, storage, interfaces, and deployment model>.

<!-- Once phases are completed, summarize them briefly and point to `history/`. -->
Phases 0 to <M> built <short summary of completed work> and are done. Their plan sections and
progress log entries are in `history/`, one file per phase. The open work is Phase <N> under
**Phases**. Read **<Relevant Design Subsection>** under **Architecture** before starting it.

<!-- Optional: track when later waves of phases were added. -->
<!-- Phases X to Y were added on YYYY-MM-DD. -->

`<docs/api.md or primary contract doc>` (written in Phase 0) becomes the source of truth for
the <API / CLI / protocol> contract. Until it exists, the **<Interface contract>** section here
is. When code and this file disagree, trust the code and fix this file.

`knowledge.md` holds what you would otherwise rediscover: confirmed facts about <the code
base, its dependencies, and its tools>, how to measure and test, and the pitfalls and quirks
met so far. Read its **Pitfalls** and **Measuring and testing** before your first phase, and
its other sections when a phase points at them. Add what a phase teaches you to it in that
phase's commit.

Status legend used below: `[ ]` not started, `[~]` in progress, `[x]` done. Update the boxes as
you go and add a dated line to the **Progress log** at the bottom. When a phase is done, move
its section and its log entries to `history/` as the last rule below says.

## Rules for this work

- Every file written for this project stays under <1000> lines. If a file reaches <1000> lines,
  split it in the same phase until every resulting file is under <500> lines. The planned sizes
  in **Line budget** keep each file well below that. `scripts/check-lines.sh` fails at <1000>
  and warns at <500>. `PLAN.md`, `knowledge.md`, lockfiles, `vendor/`, and build output
  directories are not counted.
- Order of operations for every change: **reuse** an existing function or module, else
  **refactor** one so it can be reused, else add new code. Each phase names the seams it must
  reuse. A second copy of a helper is a defect: fold it into the first before the phase commits.
- <!-- Optional: keep if porting from a reference repo; remove otherwise. -->
  `vendor/` is a read-only reference. Do not edit it and do not copy code verbatim without
  adapting it to the new architecture.
- <!-- Stack & dependency constraints. Tailor to your project. -->
  <Example: No new runtime dependency or framework is added without recording it in **Status**
  and matching **Decisions**.>
- <!-- Security / output-safety invariant. Tailor to your project. -->
  <Example: Untrusted or user-supplied text is never interpolated into HTML, SQL, or shell
  commands; use parameterized queries, `textContent`, and validated inputs.>
- Every public endpoint (or CLI command) has a row in `<docs/api.md>` and an integration test.
  Every error code has a row there. Every storage method runs in the contract suite against all
  store implementations. Every tunable lives in `<config module>` and has a row in
  `<docs/deploy.md>`.
- Each phase is one commit with a one-line message (given at the end of the phase). A phase is
  done only when everything in **How to verify each phase** that applies to it passes.
- Rows in **Decisions** are settled. An implementing agent does not reopen them; if one turns
  out to be unworkable, stop and ask <Project Owner>.
- No secret, credential, private key, local state file, or downloaded third-party dataset is
  committed.
- <!-- Optional: subsystem rule mapping if the repo contains multiple services/binaries. -->
  <Additional services (`<service-dir>/`, `<shared-dir>/`) follow every rule above. Their
  counterparts are: tunables in `<service-dir>/<config>` with a row in `docs/deploy.md`;
  endpoints and error codes in `docs/<service>.md` with an integration test each.>
- Facts, quirks, and pitfalls go in `knowledge.md`, not in this file. A phase that confirms
  how something works, hits a trap, or finds a sequence a later phase would have to work out
  again adds it there in its own commit, with the date and how it is known (read, built, run,
  or seen). An entry that stops being true is corrected or removed. Decisions, designs, rules,
  recipes, and tunables stay here.
- When a phase is done, its section and its **Progress log** entries move to one file in
  `history/` in that phase's commit, and the phase keeps one row in the table under **Phases**.
  An entry that belongs to no phase goes to `history/plan-log.md`. A file in `history/` is a
  record of what was planned and observed; later phases do not edit it.

## Decisions (already made, do not reopen)

Original request, condensed: <1-paragraph summary of the user's original specification and
constraints>. <!-- Append dated changes as scope evolves: "Added on YYYY-MM-DD: ... Changed on
YYYY-MM-DD: ..." -->

Source column: `request` is stated in <Owner>'s request, `asked` is <Owner>'s answer to a
planning question on YYYY-MM-DD, `default` was chosen by the planner without asking. <Owner>
may change a `default` row; an implementing agent may not. A date after a source is the day of
a later request or answer.

| Topic | Decision | Source |
| --- | --- | --- |
| language / runtime | <e.g. Rust / TypeScript / Go / Python, runtime version, packaging> | request |
| interface style | <e.g. REST JSON under `/api/v1`, CLI subcommands, gRPC> | request |
| persistence | <database / file format / replication / consistency model> | asked |
| storage seam | <e.g. one `Store` interface with an in-memory fake for tests and a real backend> | default |
| authentication | <auth mechanism, credential rules, session lifetime, recovery policy> | request, default |
| deployment | <containers, ports, TLS/proxy boundaries, environments> | default |
| repository | <git setup, `.gitignore` rules, reference commits if any> | default |

Out of scope: <explicit list of features, platforms, protocols, and legacy behaviors that will
NOT be built>.

<!-- Add separate "Out of scope for <subsystem>:" paragraphs if the repo has distinct services. -->

## Architecture

```mermaid
flowchart LR
  client["<client / user / caller>"] -->|"<protocol / interface>"| app["<primary service>"]
  app --> core["<domain modules>"]
  core --> store["<Store interface>"]
  store --> mem["<in-memory test store>"]
  store --> db["<production database / storage>"]
  core --> ext["<external service or dependency>"]
```

Repository layout:

| path | role | start here |
| --- | --- | --- |
| `<src/>` | <primary application / library> | `<entry file>` |
| `<src/store/>` | <storage interface, implementations, schema, contract suite> | `<store mod>` |
| `<tests/>` | <integration tests> | `<test harness>` |
| `<web/ or cli/>` | <user interface, if applicable> | `<ui entry>` |
| `<deploy/>` | <containers, compose, infrastructure config> | `<compose file>` |
| `<scripts/>` | `check-lines.sh`, `<dev.sh>`, `<e2e.sh>` | |
| `docs/` | `api.md`, `deploy.md`, `<other contracts>` | `api.md` |
| `history/` | finished phases, one file each with plan and progress log; `plan-log.md` for non-phase entries | `plan-log.md` |
| `knowledge.md` | confirmed facts, measuring and testing how-tos, pitfalls, and hand-check notes | **Pitfalls** |

Primary component modules (`<src/>`):

| module | file(s) | what it owns |
| --- | --- | --- |
| entry | `<main, config, clock>` | environment to `Config`; CLI subcommands; injectable clock |
| errors | `<error>` | single error type mapped to status/exit code, machine code, and message |
| model | `<model>` | core domain types and enums |
| store | `<store/*>` | every read and write; nothing else talks to persistence |
| domain | `<domain modules>` | pure business rules, validation, algorithms |
| interface | `<api/* or cli/*>` | external handlers / commands |

### Interface contract

<!-- Adapt for REST, RPC, CLI, or library API. Keep exact error envelope and validation limits. -->

All paths are under `<prefix, e.g. /api/v1>`. Bodies are `<format, e.g. JSON>`. Errors are
`{"error": {"code": "...", "message": "..."}}` with the status codes below. Times are RFC 3339
UTC strings.

<!-- Optional: if replacing a legacy system, include a legacy-to-new mapping table here. -->

Public endpoints (or commands):

| method and path | auth | request | success |
| --- | --- | --- | --- |
| `GET /<resource>` | <none / optional / required> | <query or body params> | `200 <shape>` |
| `POST /<resource>` | <required> | `<request shape>` | `201 <shape>` |
| `GET /healthz` | none | | `200 <health shape>` |

Shapes and limits:

- `<Entity>`: `{id, ..., created_at}`. <Document field constraints, character limits, and
  normalization rules.>

Error codes:

| status | codes |
| --- | --- |
| 400 | `input.invalid` (<describe validation cases>) |
| 401 | `auth.required`, `auth.invalid` |
| 403 | `<forbidden codes>` |
| 404 | `<not_found codes>`, `route.not_found` |
| 409 | `<conflict codes>` |
| 429 | `rate.limited` |
| 503 | `<upstream / store unavailable codes>` |

<!-- Optional: Admin / internal interface table if applicable. -->

### Data model

Keys first; this mirrors `<schema file>`.

| table / collection | key | columns / fields | notes |
| --- | --- | --- | --- |
| `<table_a>` | `<primary / partition key>` | `<columns>` | <TTL, uniqueness, indexing, caching notes> |

### <Planned feature batch or subsystem> (planned, Phases X to Y)

<!-- Add one dated subsection per new wave of work before writing its phases. Describe design
     decisions, reused seams, whether new tables/dependencies are needed, and planned endpoints. -->

## Status

```
date|YYYY-MM-DD
repo|<vcs branch>|<remote or local-only>
toolchain|<compiler/runtime versions, container engine, test runners>
images|<pinned container images, if any>
deps|<pinned key dependencies and versions>
code|<short summary of implemented components>
suite|<exact test commands currently active>
phases|<0 to M done, in history/>|<N (<short title>) not started>
```

<!-- Short narrative note on recent milestones, dependency additions, and notable file sizes. -->
Phases 0 to <M> are built. <Note which phases added dependencies and any files approaching the
line limit.>

## Implementation notes

<!-- Rules, invariants, and recipes that phases are written against, organized by topic. Do
     not put facts, third-party quirks, pitfalls, or how-tos here: those go in `knowledge.md`. -->

Verified facts, third-party quirks, how to measure and test, and pitfalls are in
`knowledge.md`. When this file or a file in `history/` names **Pitfalls**, **Measuring and
testing**, or another section listed at the top of `knowledge.md` in bold, read it there. What
stays here is what the phases are written against.

### <Identity, normalization, and validation>

- <Canonical normalization rules, ID derivation, character/byte limits, shared client/server
  validation rules.>

### <Security, auth, and boundaries>

- <Hashing parameters, cookie/token flags, CSRF/origin checks, SSRF guards, loopback guards.>

### <Core algorithms and failure handling>

- <Ordering/ranking rules, retry/backoff rules, debouncing, caching, graceful degradation.>

### Configuration

<!-- List every environment variable / tunable. If some are runtime-editable (e.g. via an admin
     UI or config reload) and others are host-only, include a `set by` column. -->

| variable | default | set by | meaning |
| --- | --- | --- | --- |
| `<APP_LISTEN_ADDR>` | `<default>` | host | <listener address> |
| `<APP_STORE>` | `mem` | host | <storage backend selector> |
| `<APP_SECRET>` | none; required | host | <signing / HMAC key> |

## Line budget

Measured with `wc -l` on YYYY-MM-DD. Files at <400> lines or above are listed. The hard limit
is <1000>; a file that reaches it is split to under <500>. `scripts/check-lines.sh` warns at
<500>.

| File | Lines |
| --- | --- |
| `<path/to/largest_file>` | `<count>` |

<!-- Note per-subsystem planned budgets and recent splits. -->

## Gaps (YYYY-MM-DD)

Known limits of this design. None is scheduled unless a phase below says so.

| area | gap | why it is accepted for now |
| --- | --- | --- |
| `<area>` | `<known limitation or trade-off>` | `<rationale or mitigation>` |
| `unverified` | `<third-party APIs, licences, flags, or versions not yet tested>` | Confirmed in the phase that first depends on each item. |

<!-- When planning later waves of work, append dated tables:
     "Added on YYYY-MM-DD for Phases X to Y:" -->

## Phases

Phases 0 to <M> are done. Each has one file in `history/` holding its plan section as it was
worked and its progress log. <One-sentence map of what ranges of phases covered.>

| phase | what it covered | record |
| --- | --- | --- |
| 0 | repository, tooling, contract | `history/phase-00-repository.md` |

<!-- Active (unfinished) phases go below, above the permanent Example phase. -->

Phase 1 adds <short summary>. It builds on Phase 0. The design is in **<Subsection>** under
**Architecture**. It touches `<directories>`, so the matching checks in **How to verify each
phase** apply.

### Phase 1: <short descriptive title> `[ ]`

Files: new `<new/file>`; `<modified/file>`, `<docs/api.md>`.

Reuse: `<existing helpers, modules, or seams to reuse/refactor>` (note explicitly if no new
table, dependency, or route is needed).

1. `[ ]` <Concrete implementation step.>
2. `[ ]` <Automated test step covering happy paths, invalid input, and edge cases.>
3. `[ ]` <Documentation step: update contract docs and relevant sections of `PLAN.md`.>
4. `[ ]` Check by hand: <exact manual verification scenario and expected observation>.
5. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; add what the phase learned to `knowledge.md`; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-01-<slug>.md` and add one row to the table under **Phases**.
6. `[ ]` Commit: `<scope>: <one-line message>`.

### Example phase (template — do not implement)

This section stays in `PLAN.md` permanently so the shape of a phase stays documented here even
after all active phases move to `history/`. Do not implement it, check its boxes, or move it to
`history/`. When adding a new phase, place it above this section with the next phase number,
copy this structure, and omit steps that do not apply.

```markdown
Phase N adds <short summary of the change>. It builds on <earlier phase or module>. The design
is in **<subsection>** under **Architecture** (or **Implementation notes**). It touches
<components, e.g. `backend/` and `web/`>, so the matching checks in **How to verify each
phase** apply.

### Phase N: <short descriptive title> `[ ]`

Files: new `<new/file>`, `<new/other>`; `<modified/file>`, `<docs/api.md>`.

Reuse: `<existing helpers, store methods, routes, or UI components to reuse or refactor before adding new code>` (note explicitly if no new store method, table, route, or dependency is needed).

1. `[ ]` Store (omit if untouched): update `<schema>`, the `Store` interface, all store implementations (in-memory and real), and the store contract test suite.
2. `[ ]` Core logic and handlers (omit if untouched): add domain logic and validation with unit tests; wire routes/commands, error codes, limits, and audit entries as needed. Split any file that would reach <1000> lines until every resulting file is under <500> lines.
3. `[ ]` Frontend / UI (omit if untouched): update UI modules obeying the escaping/security rules and responsive layout requirements.
4. `[ ]` Automated tests: add integration tests covering happy paths, invalid input, auth/guard refusals, and edge cases; run all applicable unit and integration suites.
5. `[ ]` Documentation: add rows and examples for any new endpoints, error codes, or tunables to `docs/` and update **Interface contract**, **Data model**, **Configuration**, and **Gaps** in `PLAN.md` as applicable. Add every fact, quirk, or pitfall the phase found to `knowledge.md`, and correct any entry there the phase made untrue.
6. `[ ]` Check by hand: run the local stack and verify the change end to end (including escaping of untrusted input, persistence across reloads, and edge-case layouts); record what was checked and observed in **Progress log**.
7. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget** with measured `wc -l` counts; move the finished phase section (with `[x]`) and its **Progress log** entries into `history/phase-NN-<slug>.md` and add one row to the table under **Phases**.
8. `[ ]` Commit: `<scope>: <one-line message>`.
```

When a phase is archived to `history/phase-NN-<slug>.md`, that file starts with
`# Phase N: <title>`, a ``Worked on YYYY-MM-DD. Section names in bold refer to `PLAN.md` or
`knowledge.md`.`` line, a `## Plan` section holding the finished phase (`[x]`), and a
`## Progress log` section
holding its dated entries (summary of changes, checks run, measured `wc -l` counts, and
hand-check results).

## How to verify each phase

```sh
scripts/check-lines.sh                       # E and exit 1 at 1000 lines, W at 500
<format check command>                       # formatting
<lint command>                               # lints (warnings as errors)
<unit and integration test command>          # fast suite; no external database needed
<external/db contract test command>          # when storage/schema changed
<ui / script test command>                   # when UI or helper scripts changed
<local dev runner command>                   # for manual hand-checks
<e2e script command>                         # end-to-end verification
```

A phase is done when: the line check passes; formatting, linting, and unit/integration tests
are clean; the database contract suite passes if the phase touched storage; UI/script tests
pass if the phase touched those directories; every "check by hand" item in the phase was done
and its result noted in the **Progress log**; and what the phase learned that a later phase
would have to rediscover is in `knowledge.md`.

## Progress log

Entries for the phase in progress go here, one dated line each. When the phase is done they
move with it to its file in `history/`. Entries that belong to no single phase go in
`history/plan-log.md`.

<!-- END PLAN.md TEMPLATE -->

---

## Companion file templates

### `history/phase-NN-<slug>.md`

Create one file per completed phase in the same commit that finishes the phase. Once written,
do not edit it in later phases.

````markdown
# Phase N: <short descriptive title>

Worked on YYYY-MM-DD. Section names in bold refer to `PLAN.md` or `knowledge.md`.

## Plan

### Phase N: <short descriptive title> `[x]`

Files: <exact files created and modified>.

Reuse: <seams reused or refactored>.

1. `[x]` <Step 1>
2. `[x]` <Step 2>
...
K. `[x]` Commit: `<scope>: <one-line message>`.

## Progress log

- YYYY-MM-DD: Phase N. <Concise summary of what was implemented, key decisions/details observed
  in code, and whether any new dependency, table, or route was added.>

  <Exact automated checks run and their results, e.g. formatter, linter, test counts. Measured
  `wc -l` counts for any files near or above the warning threshold.>

  Hand check, <environment details>: <exact actions taken and concrete results observed,
  including negative/escaping/reload checks. Note explicitly anything not checked.>
````

### `history/plan-log.md`

Create this file during initial planning to record plan-only changes (initial plan creation,
adding new waves of phases, splitting `PLAN.md`) that do not belong to a single implementation
phase.

````markdown
# Plan log

Progress log entries that belong to no single phase. New entries of this kind are added at the
bottom.

- YYYY-MM-DD: Plan written. Nothing built or run. <Summary of inputs read, questions answered
  by the owner, defaults chosen without asking, and items explicitly NOT checked yet.>
````

### `knowledge.md`

Create this file at the repository root during initial planning, beside `PLAN.md`. It holds
what stays true from one phase to the next, so it is the one companion file that is edited
after it is written: every phase adds to it, and a wrong or outdated entry is corrected or
removed. Keep its section names stable, because `PLAN.md` and the files in `history/` refer to
them in bold. It is not scanned by the line check; when a section grows past what one sitting
can read, move that section to its own file under `docs/` and leave its name and a pointer.

````markdown
# <Project Name>: knowledge

This file holds what you would otherwise rediscover while working `PLAN.md`: facts confirmed
about <the code base, its dependencies, and its tools>; how to measure and test; and the
pitfalls and quirks met along the way. `PLAN.md` says what to build and in what order. This
file says what is known about the ground it is built on.

A section name in bold refers to this file when it is in the table below, and to `PLAN.md`
otherwise.

| section | what it holds |
| --- | --- |
| **How to keep this file** | the rules for adding to it and correcting it |
| **<External facts confirmed>** | <the code base and third-party tools as read or run, with version and date> |
| **Measuring and testing** | <how to measure, run one test, read the suite's output, and check by hand> |
| **Pitfalls** | <what goes wrong, by subject> |
| **<Hand-check notes>** | <key sequences, waits, and routes that worked> |
| **<Tooling on this machine>** | <quirks of the implementer's own tools; not properties of the project> |

Read **Pitfalls** and **Measuring and testing** before your first phase. Read the other
sections when a phase or `PLAN.md` points at them.

## How to keep this file

- Add an entry in the phase that learns it, in that phase's commit. The phase's progress log
  in `history/` says what happened on the day. This file says what stays true afterwards.
- Say how an entry is known: read in the source, built, run, or seen in a screenshot. Give the
  date. For third-party code give the version or commit as well.
- When an entry stops being true, correct it or delete it and name the phase that changed it.
  This file is not a record like `history/`; a wrong entry here costs the next reader time.
- Decisions, designs, rules, recipes, phase steps, and tunables stay in `PLAN.md`.
- Keep the section names. `PLAN.md` and the files in `history/` refer to them in bold.

## <External facts confirmed>

Confirmed on YYYY-MM-DD against `<tool/image/API version or commit>` by <reading the source /
building / running>. <Say plainly if nothing was built or run.>

- <Observed behavior, edge cases, and workarounds.>

## Measuring and testing

- <How to measure a size or a timing; how to run one test by name; how to read the suite's
  output; how long the full suite takes; how to rebuild a fixture.>

## Pitfalls

- <What goes wrong, how it shows, and what to do instead.>

Pitfalls of <feature or subsystem> (Phase N):

- <Traps met while building it, including anything left as it is on purpose and why.>

## <Hand-check notes>

Seen on YYYY-MM-DD in Phase N. <Exact commands, key sequences, and waits that worked, and what
each screen showed. Say which numbers are from one run and not measured minimums.>

## <Tooling on this machine>

Seen on YYYY-MM-DD. <Quirks of the sandbox, editor, model, or API tools the implementer ran
with. They may not hold on another machine.>
````

### `scripts/check-lines.sh` (minimal reference)

Enforce the line budget automatically in CI and at the end of every phase. Adapt the scanned
directories, file extensions, and thresholds to match **Rules for this work**.

```sh
#!/usr/bin/env bash
# Fail at 1000 lines (E) and warn at 500 (W). PLAN.md, knowledge.md, lockfiles, vendor/ and build dirs are skipped.
set -euo pipefail

fail=0
shopt -s nullglob globstar

scan() {
  local root="$1" file lines base
  [[ -d "$root" ]] || return 0
  for file in "$root"/**/*; do
    [[ -f "$file" ]] || continue
    case "$file" in
      *.rs|*.ts|*.tsx|*.js|*.jsx|*.py|*.go|*.css|*.html|*.sql|*.cql|*.sh|*.yml|*.yaml|*.toml|*.md) ;;
      *) continue ;;
    esac
    case "$file" in
      target/*|*/target/*|node_modules/*|*/node_modules/*|vendor/*|*/vendor/*|dist/*|*/dist/*) continue ;;
    esac
    base="${file##*/}"
    [[ "$base" == "PLAN.md" || "$base" == "knowledge.md" || "$base" == "Cargo.lock" || "$base" == "package-lock.json" ]] && continue
    lines=$(wc -l < "$file")
    lines="${lines//[[:space:]]/}"
    if (( lines >= 1000 )); then
      printf 'E|%s|%s\n' "$file" "$lines"
      fail=1
    elif (( lines >= 500 )); then
      printf 'W|%s|%s\n' "$file" "$lines"
    fi
  done
}

# List project directories to enforce:
scan src
scan tests
scan deploy
scan scripts
scan docs
scan history

exit "$fail"
```
