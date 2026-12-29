# Test Generation Architecture for Vega

> **Status: proposed future architecture; not implemented.** The design uses
> existing compiler facts and test infrastructure but does not add a second
> parser, type checker, ownership model, executable IR, or runtime. Production
> implementation remains blocked by [the testing roadmap](ROADMAP_AUTOMATIC_TESTING.md).

## 1. Architectural boundary

The engine is a host-side orchestrator over the existing compiler pipeline
and executable backends:

```text
source / reviewed test spec / corpus case
  -> normal frontend and semantic checks
  -> typed facts and verified representations
  -> strategy-specific candidate generation
  -> normal compiler/backend capability gate
  -> bounded test execution
  -> independent oracle / differential comparison
  -> result classification
  -> optional reduction candidate
  -> human-reviewed corpus promotion
```

The engine must not:

- Parse or type-check Vega with an independent implementation.
- Reconstruct types, ownership, lifetimes, or backend support from names.
- Bypass the mandatory `verified_ir::verify` or Resource/backend validation.
- Invent executable behavior for an unsupported operation.
- Make AI, an SMT solver, a coverage runtime, or a specific fuzzer mandatory
  before TEST-0 selects and justifies that dependency.
- Replace source fixtures or the existing `tests/seguridad/run-security.sh`
  gate.

The CLI/integration layer is an adapter; discovery, generation, oracle
evaluation, execution, corpus operations, and reporting have distinct
responsibilities. The current repository is one Rust binary crate, not an
independently versioned testing-engine crate; modularity does not imply a
separate Cargo crate without dependency evidence. Every future first-party
code file remains under the inclusive 300-logical-line source limit.

## 2. Component model

| Component | Responsibility | Required boundary |
|---|---|---|
| Campaign planner | Validate options, select targets/strategies/budgets, compute support intersection, and freeze a reproducible campaign plan. | Unsupported combinations fail explicitly before executing cases. |
| Test discovery | Discover explicit manual test declarations, categories, parameter cases, tags, and fixtures using one deterministic project convention. | Never infer tests from names/annotations; report stable IDs and reject ambiguous or empty selections. |
| Test harness | Compile and run selected test cases, evaluate assertion and expected-outcome contracts, and produce per-case results. | Must preserve normal compiler gates, ownership/Drop behavior, and distinctions among assertion failure, returned error, panic, timeout, and harness error. |
| Fixture lifecycle | Resolve declared fixture dependencies and run setup/cleanup around each test case. | Fresh-per-case is the proposed baseline; cleanup order/failure reporting must not hide the original failure or bypass Drop. |
| Target discovery | Find source functions, modules, test targets, contracts, and corpus targets through existing compiler/project APIs. | Must not treat names or syntax alone as proof that an item is callable or supported. |
| Compilation snapshot adapter | Expose immutable, compile-scoped source IDs/spans, `TypeFacts`, `OwnershipFacts`, ownership CFG, verified IR/Resource SSA metadata, Drop plans, and backend capability results when present. | No stale AST expression identities; no semantic decisions inferred from backend output. |
| Generator coordinator | Request cases from unit, property, grammar, structure, fuzz, symbolic, contract, or mutation strategies. | Each strategy declares domain, validity class, seed behavior, resource bounds, and required oracle. |
| Oracle registry | Resolve the expected result from user assertions, explicit properties/contracts, independent models, reviewed snapshots, metamorphic relations, differential contracts, or formal certificates. | A missing/ambiguous oracle returns `no_oracle`/`inconclusive`, never pass. |
| Compiler adapter | Run each generated Vega source/test through the same frontend, verifier, and requested backend as ordinary code. | Normal diagnostics and fail-closed backend support remain authoritative. |
| Execution adapter | Build and execute through the real configured toolchain in a subprocess; collect observations and limits. | A subprocess is not called a sandbox; isolation is an explicit platform profile. |
| Coverage collector | Collect supported source/CFG/IR/backend counters and attach them to a code/version identity. | Reports the instrumented scope; counters never stand in for correctness. |
| Differential comparator | Compare identical cases over the verified support intersection. | Agreement is not an independent oracle; mismatch is evidence requiring triage. |
| Shrinker | Reduce an immutable failure copy while preserving a stable failure predicate. | Re-run the oracle/compiler/executor for each accepted reduction. |
| Corpus store | Read versioned cases and write candidate artifacts/reports; propose promotion of regressions. | Approved corpus is immutable absent explicit review; never auto-delete duplicates. |
| Reporter | Emit human output and versioned, English machine-readable results. | Preserve distinctions among generated, executed, failed, inconclusive, and formally verified. |

These are logical responsibilities, not mandated Rust filenames or public APIs.
Modules should be created only when the relevant milestone implements a
responsibility; do not create empty placeholders.

## 3. Data contracts

Names below describe future concepts, not existing Rust types or a finalized
wire schema.

### 3.0 Manual test descriptor

A future test descriptor should contain a stable test ID, project-relative
source identity/span, qualified name, test category, body or compiler target,
tags, fixture dependencies, optional named parameter cases, and an explicit
expected-outcome declaration. The ID includes a parameter-case identity when
present, so selecting or replaying one case does not implicitly select its
siblings.

The proposed discovery roots are separate `tests/unit`,
`tests/integration`, and `tests/e2e` trees. Explicit declarations are required;
filename or function-name heuristics and implicit annotations are not test
registration. The exact source grammar and whether all roots are enabled by
default remain TEST-0 decisions. Discovery must produce a sorted, stable
inventory and report malformed declarations and unmatched filters as errors.

The proposed initial harness API comprises boolean `assert`, equality
`assert_eq`, and inequality `assert_ne`. Equality must use an existing checked
equality contract, must not consume asserted values, and must not rely on
debug formatting for verdicts. Additional matchers are deferred until their
type and ownership contracts are specified. Assertion failures are structured
test results, not Vega panics, returned errors, or compiler diagnostics.

Parameterized cases are finite and typed. Each named case is executed as a
separate test instance with its own fixture lifecycle and report record.
Fixture setup runs before the case; cleanup runs when control returns to the
harness and setup completed, dependencies clean up in reverse initialization
order, and cleanup errors are retained alongside the primary failure.
Ordinary Vega Drop remains responsible for resource destruction on supported
paths. An abrupt process-level panic/trap may prevent cleanup; do not claim
unwind behavior unless the selected runtime implements and tests it. Shared
fixtures and parallel sharing are excluded from the initial baseline.

The runner distinguishes three test layers:

| Category | Test boundary | Required observation |
|---|---|---|
| Unit | Function/module behavior compiled through the standard pipeline. | Assertions and declared result/error behavior; tests do not widen production visibility implicitly. |
| Integration | Package/module behavior through supported interfaces and declared dependency wiring. | Public behavior across the selected module boundary. |
| End-to-end | Built application executed as a process with an explicit environment/profile. | Declared external observations, exit status, and captured output. |

Expected outcomes are typed: a `Result` error expectation identifies the
expected variant/predicate; compile-rejection cases identify a stage and
diagnostic identity; panic/trap expectations are explicit process-level cases
and are supported only when the runner can distinguish the declared
classification. A generic nonzero exit never satisfies an expected failure.
Timeout, signal, setup failure, cleanup failure, and harness failure stay
distinct.
The existing `vega --test <program>` remains single-program build/run; suite
discovery belongs to the proposed `vega test` command.

### 3.1 Campaign plan

A frozen plan should contain:

- Stable plan/schema version and campaign identifier.
- Source/project revision and target identities.
- Requested strategy set and explicit unsupported/skipped reasons.
- Backend, target, ABI, toolchain, and capability-intersection snapshot.
- Root seed, deterministic seed derivation policy, per-strategy case/time
  budget, and maximum input/AST/collection depth.
- Oracle identities and versions required by the selected campaign.
- Execution/isolation profile, environment allowlist, and resource limits.
- Corpus read/write paths and artifact retention policy.

Validate the plan before generation. A campaign may not silently change its
target, oracle, compiler, or budgets part-way through and still call the result
reproducible.

### 3.2 Test case and observation

A case record should identify:

| Field | Meaning |
|---|---|
| `case_id` | Stable content identity for the exact source/input and strategy version. |
| `origin` | Manual, generated unit, property, grammar fuzz, mutation, symbolic, or regression replay. |
| `validity_class` | Valid program/input, expected-rejection case, or unknown. |
| `seed` / `case_index` | Reproduction independent of worker ordering. |
| `target_id` | Function/module/compiler phase/API and source snapshot identity. |
| `input_ref` | Exact bytes or content-addressed artifact; no implicit regeneration. |
| `oracle_ref` | Oracle ID/version, assumptions, and expected predicate, or explicit absence. |
| `compiler_profile` | Compiler commit/fingerprint, backend/target/ABI, toolchain and config. |

An observation records stage reached, compiler diagnostic/result, executable
exit status, stdout/stderr artifact references, selected effects, coverage
scope, resource accounting/sanitizer output where applicable, duration, and
failure signature. Store large outputs as artifacts referenced by hash rather
than embedding arbitrary bytes in unbounded JSON.

### 3.3 Verdicts and provenance

Each verdict must reference its producer:

- An execution adapter reports **what happened**.
- An oracle reports whether that observation meets its expected predicate.
- A comparator reports equality/difference for a named set of observables.
- A solver reports `sat`, `unsat`, `unknown`, timeout, or unsupported under a
  named translation.
- A formal verifier reports proof status only from the linked kernel/certificate.

Do not let the reporter convert `unknown`, `no_oracle`, `unsupported`,
`not_reached`, or `timed_out` into `passed`.

## 4. Compilation and fact flow

1. **Freeze source identity.** Hash the source inputs, relevant configuration,
   contracts, and the compiler/toolchain profile. Snapshot ephemeral source
   facts only for this compile.
2. **Discover and typecheck.** Use the regular lexer/parser, name/type
   checking, contracts, ownership and borrow analysis. Generated valid
   candidates must satisfy this path; invalid candidates state which rejection
   stage is expected.
3. **Capture verified facts.** Consume only products actually emitted by the
   current pipeline. Facts include source spans and type/ownership results;
   CFG and IR identities remain scoped to their immutable source/IR instance.
4. **Lower normally.** For executable cases, use the normal verified IR and
   Resource SSA/low-level/backend bundle. `ResourceSsaModule` and
   `ResourceLowLevelModule` remain self-contained; they do not carry a
   `FrontendModule` snapshot. The engine may correlate source-level metadata
   supplied by the existing build result, but cannot ask Resource verifiers to
   re-read the frontend.
5. **Check backend eligibility.** Use the real target/backend capability
   inventory and fixtures. The backend rejects unsupported cases before
   emission; test generation cannot broaden that inventory.
6. **Execute and evaluate.** Run the built artifact under the requested
   profile, then evaluate one or more independent oracles. Keep compile-time
   rejection tests distinct from executable runtime tests.
7. **Persist outcome.** Write a versioned report and immutable artifacts;
   shrinking/promotion happen as separate reviewable actions.

The exact APIs for obtaining compile snapshots and backend inventories are a
TEST-0 decision; this architecture does not prescribe reaching into
unvalidated compiler internals.

## 5. Strategy interfaces

Conceptual boundaries (not final signatures):

```text
Generator.propose(target_facts, profile, seed, budget) -> candidates
Oracle.evaluate(case, observation) -> verdict + provenance
Executor.run(case, backend_profile, limits) -> observation
Shrinker.reduce(case, stable_failure_predicate, budget) -> candidate
Corpus.read(query) -> reviewed_cases
Corpus.propose_promotion(case, report) -> reviewable_artifact
```

Every strategy declares:

- Its input facts and supported language/IR constructs.
- Whether it emits valid programs, invalid programs, runtime inputs, or
  mutants.
- The independent classifier/oracle needed to interpret acceptance or
  behavior.
- Seed derivation, deterministic ordering, size/depth limits, and completeness
  limitations.
- Failure classes it can detect and the signatures it preserves during
  shrinking.

### 5.1 Type-directed generation

Build generators from actual type facts, not textual type names. Scalar
domains provide representative and boundary values. Recursive composite
generators require an explicit depth/size budget. Nominal types require a
known construction path and concrete layout/Drop support. Generic values
require a selected, type-checked instantiation. Owner/borrow generators model
real moves, mutability, aliases, lifetimes, initialization, and Drop.

Generation may expose invalid programs for negative tests, but their invalidity
must come from the generator's explicit semantic model, not from asking Vega
whether it rejects them. Where a reference model cannot classify a case, mark
it unknown and do not count it as a pass or as a proven unsafe input.

### 5.2 Fuzzing and reduction

Use separate targets for source text, structured AST candidates, valid
programs, APIs, runtime inputs, collections, and controlled external fixtures.
Input mutations are bounded and seed-stable. Corpus scheduling must not alter
the identity of an input.

A failure signature includes at least target stage, failure class, normalized
diagnostic/crash identity, backend profile, and oracle-relevant outcome. The
shrinker tests each candidate against the same signature; if a platform or
toolchain changes the predicate, reduction stops and records the mismatch.
Original input, initial observation, and minimized candidate remain linked.

### 5.3 Symbolic/concolic interface

Translate only operations whose semantics are represented and verified in the
selected IR. Preserve checked/wrapping integer policy, floating-point rules,
branch edges, error/propagation paths, and ownership states. Do not solve from
source syntax with an independent type/ownership interpretation.

Solver adapters are replaceable and report their identity/version, options,
translation coverage, and result. `unsat` applies only to the translated,
bounded model; it does not prove program-wide unreachability when loops,
unsupported operations, FFI, or concurrency were abstracted away.

### 5.4 Coverage and mutation interfaces

Coverage events need a stable mapping to source/IR/backend identities for the
specific build. Collection distinguishes line/function/branch/condition/block
and any supported operation/path metric. Coverage instrumentation must preserve
program semantics and be validated against non-instrumented execution.

Mutations are applied to a disposable input snapshot and carry an operator ID,
source span, and mutation hash. Execution never edits the checked-out
production source or reviewed corpus. A surviving mutant means only that the
selected tests/oracle did not distinguish it; it does not prove the mutant is
semantically valid.

## 6. Oracle registry

The registry is metadata and resolution, not an implementation of all oracle
logic. Each oracle declares owner, version, assumptions, domain, determinism,
independence from the system under test, and failure predicate.

| Oracle kind | Strength and limitation |
|---|---|
| Programmer expectation/assertion | Direct authority for the stated case; only covers asserted behavior. |
| Contract/property | Checks stated pre/postconditions within their valid domain; does not prove universal validity from samples. |
| Independent reference implementation/model | Can classify executions if separately maintained and tested; shared logic can create correlated bugs. |
| Golden/snapshot | Detects reviewed output changes; requires human review to update and does not inherently establish correctness. |
| Metamorphic relation | Checks a specified relation across related inputs; depends on the relation's preconditions and oracle review. |
| Differential backend | Detects observable disagreement on the support intersection; cannot identify which backend is correct. |
| Formal certificate | Establishes only the theorem/assumptions checked by the declared kernel; not derived from test success. |

No oracle may be generated and self-certified by the same AI response. Oracle
selection and test generation should be independently attributable in reports.

## 7. Execution control and persistence

### 7.1 Process boundary

All compiled test programs run as child processes by default; the compiler's
own compile-time tests and controlled in-process harnesses are classified
separately. A child process with a timeout limits waiting time only. It does
not isolate filesystem, network, CPU, memory, process creation, or kernel
interfaces.

An isolated profile is platform-specific and must declare what it enforces.
Possible layers include OS resource limits and namespaces, sandbox profiles,
containers, or a future disposable VM. Each has setup and escape risks; naming
a technology is not evidence that the policy is correctly configured. If a
requested limit is unavailable, the run is rejected as unsupported or marked
trusted-local according to explicit user selection. Never silently downgrade
isolation. Remote execution is a separately designed trust boundary.

### 7.2 Artifact lifecycle

Artifacts are immutable inputs or outputs keyed by content hash. A suggested
case bundle consists of source/input bytes, a versioned metadata manifest,
expected oracle predicate, exact profile, and observed result references.
Whether the permanent representation is sidecar JSON, a normalized directory
tree, or a database remains open.

Lifecycle:

```text
generated candidate -> executed candidate -> failure reproduced
  -> minimized candidate -> reviewed proposal -> approved regression corpus
```

Only the final explicit review step writes to the approved, version-controlled
corpus. The engine must retain failed-campaign artifacts for inspection and
must not “clean up” older cases by similarity heuristics.

## 8. Proposed CLI/report contracts

The CLI adapter should expose discovery, run, replay, and candidate-review
operations without changing existing compiler options. The exact syntax is
deferred to TEST-0, including coexistence with `--test`.

The versioned JSON report should include:

- `schema_version`, `campaign_id`, compiler/source fingerprints, target and
  backend profile.
- `requested_modes`, `completed_modes`, and per-mode unsupported/incomplete
  reasons.
- Budget and seed provenance.
- Per-case validity class, stage reached, oracle provenance/verdict,
  observations, artifacts, failure signature, and reduction lineage.
- Coverage/symbolic scope, explicitly including unresolved/unsupported
  regions.
- Separate test/property/fuzz/path/mutation/formal status fields.

JSON keys and machine contracts remain English. Human-readable report strings
may use the approved localization service without translating identifiers.
The output is advisory evidence; CI decides pass/fail according to the
versioned policy for a selected campaign.

## 9. Technical decision register

All items are **OPEN**. TEST-0 must compare choices against the current
toolchain, cross-backend requirements, platforms actually supported, license
and maintenance cost, reproducibility, security, and ability to validate the
same semantic subset. Do not add a dependency merely to simplify a prototype.
For each selected option, record its advantages and disadvantages, impact on
the compiler/IR/backends, external dependencies and supported platforms,
versioning/pinning, maintenance owner, and update/removal strategy. The
questions in the table are the minimum evidence, not an implicit selection.

| Decision | Candidate alternatives and trade-offs | Compiler impact and maintenance question |
|---|---|---|
| Manual test declaration and discovery | Explicit declarations in separate test roots; test-only source files with a registration manifest; explicit function attributes. Separate declarations avoid accidental production registration, while attributes require settled metadata semantics. | What syntax fits Vega v0 without changing ordinary program semantics? How are stable IDs, private-item access, malformed declarations, and empty filter results defined? |
| Assertion API and verdicts | Minimal `Bool`/equality assertions; typed `Option`/`Result` matchers; user-defined assertion helpers. A minimal base limits dependencies, while matchers need precise generic, ownership, and formatting contracts. | Does equality have a verified type contract for every accepted type? How are operands borrowed, evaluated once, and rendered without making formatting a semantic requirement? |
| Fixture lifecycle | Fresh fixture per case; suite-scoped shared fixtures; explicit setup/cleanup declarations. Fresh instances simplify isolation; sharing can reduce cost but adds state, concurrency, and cleanup complexity. | What happens after partial setup, assertion failure, panic, cleanup failure, or cancellation? How is Drop preserved exactly once? |
| Parameterized tests | Named finite case tables; generator-backed cases; external data files. Named tables are deterministic and reviewable; generators belong to later property-testing milestones. | How are types checked, case IDs stabilized, fixtures isolated, and case ordering/replay defined? |
| Test selection and categories | Exact stable IDs plus tags/categories; name patterns; source-path selection. Exact IDs are reproducible; patterns need escaping and unmatched-selection behavior. | How do `vega test` and existing `vega --test <program>` coexist, and how are unit/integration/e2e roots selected without silently running zero tests? |
| Expected failures | Typed `Result` predicates; expected compiler diagnostic/stage; explicit process panic/trap outcome. These represent distinct semantic layers and must not collapse to generic nonzero exit. | Which outcomes may be matched, how are diagnostics versioned, and how are setup/cleanup/harness failures kept distinct from the expected program result? |
| Coverage instrumentation | Compiler-emitted counters; GCC/Clang coverage facilities for C; external coverage tools; custom ASM counters. Existing C tooling may be mature, while custom counters can map Vega IR exactly but require support in every emitter. | How will source/IR identities and optimized/native artifacts stay correlated? Can ASM coverage be honest without instrumentation in its real path? |
| Fuzz engine | Deterministic in-tree Rust/Python harness; libFuzzer; AFL++; Honggfuzz; a strategy adapter over several. In-tree code minimizes mandatory deps; external engines offer scheduling/instrumentation but constrain platforms/builds. | Can a single case format and failure predicate be preserved across engines and CI? Who pins and updates engine versions? |
| Corpus format | Reviewed source + sidecar manifest; content-addressed files; SQLite/index plus artifacts. Text files are diffable; DBs query well but complicate review and migration. | Can Git review see case and oracle changes? How are large generated artifacts retained and garbage-collected without deleting regressions? |
| SMT solver | Z3, cvc5, a replaceable adapter, or no solver in early stages. Mature solvers differ in theory support, license, binary distribution, and `unknown` behavior. | Which subset of Vega arithmetic/floats/ownership can be translated soundly? Who maintains solver pins and platform packages? |
| Constraint representation | Verified IR expressions to an internal typed constraint model; direct SMT-LIB; source-level expressions. Direct translation avoids reparsing but needs a semantics-preserving lowering; SMT-LIB is portable but less typed at the API boundary. | How are checked/wrapping overflow, floats, errors, and unsupported operations represented without semantic drift? |
| Shrinking | Grammar/AST structural reducer; type-aware value shrinking; delta debugging; layered reducer. Structural reduction preserves syntax; semantic shrinking better preserves valid states but is more complex. | Which failure predicate remains stable across compiler/runtime versions and how is every accepted reduction replayed? |
| Result persistence | Sidecar manifests and artifacts; embedded JSON; SQLite. Text is reviewable; DB queries scale but need schema migration and locking. | Can metadata remain deterministic and bounded while preserving exact stdout/stderr and binary artifacts? |
| Golden snapshots | Reviewed text/JSON snapshots; normalized output comparison; binary snapshots. Text is inspectable; normalization risks hiding behavior; binaries are opaque. | What normalization is semantically safe, and how are snapshot changes explicitly approved? |
| Parallel execution | Sequential deterministic baseline; isolated subprocess workers; async scheduler. Parallelism improves throughput but introduces resource contention and nondeterministic failure ordering. | Is each case seed independent of worker order? Are CPU/memory budgets enforced across the whole campaign? |
| Process isolation | Trusted local run; OS sandbox/limits; container; disposable VM; future remote runner. Stronger isolation adds platform and setup burden; none should be claimed without enforcement tests. | Which profiles are supported per OS/CI, and what is the fail-closed behavior if a control is unavailable? |
| Sanitizers | ASan/UBSan for generated C; TSan where applicable; compiler instrumentation; backend-specific checks. Useful dynamic evidence has scope and runtime/toolchain constraints; handwritten ASM is not automatically instrumented. | How are sanitizer results attributed to the same test and how are unsupported target combinations reported? |
| Corpus versioning | Git commit history; manifest schema plus migration tools; immutable content hashes. Git supports review; schema migrations need explicit tooling; hashes protect identity but not semantic validity. | How do source, compiler, generator, oracle, and ABI versions affect replay compatibility? |
| Target compatibility | Per-backend/target capability intersection; declared profiles; restricted canonical CI matrix. Wider matrices cost more; narrow matrices must not imply universal support. | How are target/compiler versions pinned and how is each comparison backed by executed fixtures? |
| Oracles/metamorphic tests | User expectations, reference models, contracts, snapshots, algebraic relations, differential checks. Each has different independence and scope; differential alone may share bugs. | Who reviews oracle provenance and what happens when no independent expected result exists? |

## 10. Dependency and rollout rules

The engine stays inside the existing compiler architecture and uses its normal
IR/backend contracts. It does not create dependencies from OOP, LSP/MCP, or a
future backend merely to claim completeness. Adapter boundaries allow an
optional strategy/solver/tool to be added only after TEST-0 approval.

Future first-party code must use focused modules with explicit interfaces,
tests, and the 300-logical-line limit. Do not migrate, rewrite, or reclassify
existing tests to make the new architecture appear complete. The test
architecture inventory and dependency graph are part of the future
refactoring/test-architecture evidence, not a basis for blocking unrelated
approved phases.

## 11. Acceptance

The architecture is ready to implement only when TEST-0 resolves the open
decisions, records the initial supported subset, validates oracle independence,
selects report and corpus contracts, and defines platform-specific execution
profiles. Each later milestone must demonstrate its own positive and negative
behavior, replay determinism, output contract, and failure handling. A parser
entry, a generator, or a green test by itself does not satisfy this acceptance.
