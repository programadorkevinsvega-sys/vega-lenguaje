# Vega Automatic Testing Engine

> **Status: documented design; planned future implementation.** This document
> does not add a compiler feature, CLI command, test syntax, or guarantee.
> Implementation is blocked until the architecture-refactoring and P0 entry
> gates in [ROADMAP_AUTOMATIC_TESTING.md](ROADMAP_AUTOMATIC_TESTING.md) are
> verified on the relevant commit.

This design complements the existing manual and security suites. It does not
replace programmer-authored tests, weaken CI, change Vega semantics, or claim
that a test is a formal proof.

## 1. Purpose and status vocabulary

The **Vega Automatic Testing Engine** is a proposed ecosystem capability for
discovering test targets, producing reviewable candidates, executing
reproducible campaigns, analyzing observations, reducing failures, and
preserving reviewed regressions. It is not a random-input command that
declares a bug merely because an output looks unusual.

Use these status words precisely:

- **DOCUMENTED** — described in a canonical document.
- **DESIGNED** — its interfaces, data flow, or acceptance contract are
  specified, but no production engine is implied.
- **PLANNED** — assigned to a future milestone and blocked by its gates.
- **IMPLEMENTED** — present in code, with the exact layer and scope stated.
- **TESTED** — executed by an identified test command on an identified
  revision/configuration.
- **VERIFIED** — a formal obligation has a checked certificate in the
  specified kernel and scope. Passing tests never changes a result to this
  state.

### 1.1 Observed baseline

The current CLI's `--test` mode builds and runs one supplied Vega program
using a temporary executable; it is not a test-suite discovery or generation
subcommand. Existing security testing includes deterministic, bounded
generators, differential frontend fuzzing, accepted-program audits, sanitizer
runs, regression replay, and reviewed regression persistence. The current
security documentation explicitly limits the scope of these oracles and
reducers.

Those are existing testing assets, not an integrated Automatic Testing
Engine. The inspected CLI does not expose the proposed `vega test
--generate`, property, symbolic, coverage, or mutation modes. No statement in
this design means those facilities exist or that the current security corpus
is exhaustive. See [the security suite](../tests/seguridad/README.md),
[the certification gate](CERTIFICACION_INTEGRAL_SEGURIDAD.md), and the
current [CI workflow](../.github/workflows/ci.yml) for observed responsibilities.

## 2. Scope and invariants

The future engine may provide:

1. Semantic discovery and unit-test candidate generation.
2. Type-directed property-based generators and shrinking.
3. Grammar-, structure-, mutation-, and coverage-guided fuzzing.
4. Coverage measurement and target feedback.
5. Differential execution across compatible backend subsets.
6. Symbolic and concolic path exploration with bounded solver integration.
7. Contract-based candidate generation and mutation testing.
8. Reproducible execution, failure reduction, and reviewed regression
   promotion.
9. Optional AI-assisted candidate suggestions and reporting.
10. Traceable links to formal obligations without conflating evidence types.

All modes must preserve these invariants:

- Manual tests, fixtures, assertions, and the required security suite remain
  authoritative and are never deleted or weakened by generation.
- Every generated program goes through the normal Vega frontend, type and
  ownership checks, Verified IR gate, and selected backend's actual capability
  checks. The engine is not an alternate compiler or semantic checker.
- Generation, execution, oracle evaluation, and result classification are
  separate stages. A candidate, an executed case, a passing test, and a
  verified proof are different artifacts.
- An unknown expected result is **no verdict**, not a pass. Without an
  independent or programmer-specified oracle, the engine can report an
  observation but cannot claim correctness.
- A backend comparison applies only to the intersection of real, tested
  support for the requested target and ABI. Agreement between two backends
  does not prove either one correct.
- Seeds, configuration, target, compiler identity, and failure predicates are
  recorded so a case can be replayed independently of campaign ordering.
- Unsupported generation or execution is reported explicitly; it is never
  silently skipped or mapped to a broader type/backend.

## 3. Proposed user interface

The proposed top-level interface is a `vega test` subcommand, with modes such
as:

```text
vega test
vega test --generate
vega test --properties
vega test --fuzz
vega test --symbolic
vega test --coverage
vega test --mutation
vega test --all
```

These are proposals, not available commands or approved syntax. In particular,
the existing `vega --test <program>` execution mode must remain compatible;
TEST-0 must settle how a new subcommand coexists with it, rather than silently
changing the old command's meaning.

The eventual CLI contract should define:

- Target selection: source/module or named test target, backend, and explicit
  target/ABI.
- Budget: case count, seed, wall-clock/CPU/memory limits, maximum input/depth,
  solver timeout, and campaign time.
- Strategy: generator/property/fuzz/symbolic/coverage/mutation selection and
  supported strategy parameters.
- Persistence: corpus input/output directories, replay by case identifier,
  and whether candidates are written to a separate generated area.
- Parallelism: worker count and deterministic per-case seed derivation.
- Reporting: human output and a versioned machine-readable report. Machine
  field names and protocol contracts remain English even if human-facing
  messages are localized later.

The command must reject incompatible or unsupported options with a clear
diagnostic. `--all` means “run all selected, implemented, supported modes” only
if the report enumerates every omitted mode and why; it must not imply that
every proposed capability exists.

### 3.1 Proposed programmer-authored test contract

The engine needs a manual test model before it can generate useful unit-test
candidates. This subsection records the proposed baseline; it does not add
test syntax, a standard library API, or a test runner to Vega v0. TEST-0 must
approve the source representation and exact CLI/API contracts against the
current grammar and compiler architecture.

#### Declaration and discovery

A test is a test-only declaration with a stable human name and body, kept
outside production source. The logical record contains its qualified target,
test kind (`unit`, `integration`, or `e2e`), body, tags, fixture references,
parameter cases, and expected outcome when applicable. A provisional source
sketch is:

```text
test "addition preserves zero":
    assert_eq(add(0, 7), 7)
```

This is pseudocode, not valid or approved Vega syntax. The preferred discovery
convention is separate project test roots such as `tests/unit`,
`tests/integration`, and `tests/e2e`, with explicit test declarations in
files found there. Discovery must be deterministic, exclude generated
artifacts and production files unless explicitly selected, and report every
discovered test by a stable ID derived from its project-relative source,
qualified test name, and parameter-case ID. It must not infer tests from
function names or annotations.

Unit tests exercise a function or module-level behavior with the target
compiled through the normal pipeline. They must not make private production
items public merely to reach them; TEST-0 must choose an explicit, checked
test-access mechanism if private-item testing is supported. Integration tests
compile and exercise package/module boundaries through supported interfaces,
including real dependency wiring selected by the test. End-to-end tests build
and execute the configured application as a process and check only declared
observable behavior. These categories have separate discovery roots and
report fields; one category is not silently relabeled as another.

#### Assertion API

The proposed minimum API is `assert(condition)`, `assert_eq(actual,
expected)`, and `assert_ne(actual, expected)`. It is test-harness behavior,
not a change to ordinary Vega failure semantics:

- `assert` accepts only `Bool`; no truthiness conversion is introduced.
- Equality assertions use an available, checked equality contract; they do
  not invent universal equality, compare object identity by default, or
  require a debug formatter to determine pass/fail.
- Assertion operands are evaluated once and are inspected without consuming
  ownership. Their formatting is diagnostic-only and may be omitted when no
  safe formatter is available.
- A failed assertion produces a structured assertion failure with test ID and
  source span. It is distinct from a compile error, returned `Err`, panic,
  timeout, or harness failure.

Additional helpers (including approximate floating-point comparisons and
`Option`/`Result` matchers) require separately specified type, tolerance,
ownership, and diagnostic contracts; they are not implied by the three
baseline names. The harness must never implement assertions by swallowing a
panic or by treating an unsupported comparison as success.

#### Fixtures and lifecycle

A fixture is an explicitly declared test dependency with setup and optional
cleanup behavior. The proposed default is a fresh fixture instance per test
case, including each parameterized case. Setup runs before the body; cleanup
runs after the body when control returns to the harness and setup completed.
Partially initialized resources follow ordinary Vega initialization and Drop
rules.
Multiple fixtures initialize in declared dependency order and clean up in
reverse order; cleanup failures are reported without erasing the original
test failure. Resource destruction remains governed by Vega Drop on supported
paths. A process-level panic/trap or abrupt termination may prevent fixture
cleanup; the design must not claim Drop/unwinding behavior the selected runtime
does not implement and test.

Shared fixtures are not part of the baseline. If later approved, they must
declare their sharing/lifetime model, synchronization requirements, reset
contract, and behavior under parallel execution. A child process or fixture
boundary is not described as an OS sandbox.

#### Parameterization, selection, and expected outcomes

A parameterized test is a declared test plus a finite, typed set of named
cases. Each case runs as an independent test instance with a stable ID,
separate fixture lifecycle, and separate result. Case order is deterministic;
randomized generation, if later added, records a seed and derives each case
independently of worker scheduling.

The proposed suite interface is `vega test`, distinct from the existing
`vega --test <program>` single-program build/run mode. It must support exact
test-ID selection, documented name/tag filters, and category selection. The
default selection and filter syntax are TEST-0 decisions. Listing and running
use the same discovery rules. A filter matching no tests is an explicit
configuration error, never a successful empty suite.

Expected outcomes are typed and specific:

- A runtime-error case declares the expected `Result` variant and, when
  required, a predicate over its typed error value. An unexpected `Ok`, a
  different error, or an error from setup is not a pass.
- A compile-rejection case declares the expected compiler stage and stable
  diagnostic identity; a generic nonzero compiler exit does not satisfy it.
- A panic/trap expectation is a separate process-level case with an explicit
  expected failure classification, supported only when the runner can
  distinguish that classification. It does not add `catch`, convert panic to
  `Result`, or change Vega's `Drop`/unwinding semantics.
- Timeouts, signals, harness errors, and infrastructure failures remain
  distinct from expected program outcomes.

Each case reports its declared expectation and observed result separately.
Only a matching, explicitly declared expectation passes. The exact test-file
grammar, helper signatures, fixture syntax, filter grammar, and report schema
remain TEST-0 decisions. Automatic generation in TEST-1 depends on this
manual-test contract and may only emit candidates in the same model.

### 3.2 Proposed result and exit contract

The report should use explicit states such as:

- `candidate_generated` / `candidate_not_executed`
- `executed_passed` / `executed_failed`
- `oracle_unavailable` / `oracle_inconclusive`
- `campaign_completed` / `campaign_incomplete`
- `path_explored` / `path_not_explored` / `path_unknown`
- `mutation_killed` / `mutation_survived` / `mutation_not_applicable`
- `obligation_evidence_attached`
- `formal_proof_verified` only when a kernel-checked certificate is present

Suggested exit groups, to be finalized at TEST-0:

| Code | Meaning |
|---|---|
| `0` | Selected campaign completed and all applicable checks passed; this does not imply formal verification. |
| `1` | A test/property/oracle comparison found a reproducible failure, or a requested measurable goal was not met. |
| `2` | Invalid configuration, unsupported requested capability, or incompatible target/options. |
| `3` | Infrastructure, compiler, toolchain, report, or persistence error prevented a valid result. |
| `4` | The campaign ended at a configured limit before its completion condition; the report must state what remains unknown. |

These numeric meanings are design candidates; no current command implements
them.

## 4. Test discovery and semantic inputs

Discovery must use the existing program/source model and the normal compiler
pipeline. It may inspect functions, signatures, parameter/return types,
effects, branches, loops, error paths, contracts, ownership facts, resource
operations, and verified backend support where those facts are actually
available.

The engine should consume a read-only compilation snapshot containing only
facts produced for that compile: source identity/spans, `TypeFacts`,
`OwnershipFacts`, ownership CFG, verified IR, Resource SSA/metadata, Drop
plans, and backend capability results as applicable. Ephemeral frontend
expression-identity facts must not be persisted or reused after that AST
compilation. The Resource verifiers and backend boundary consume their
self-contained verified representations; the engine must not pretend
Resource SSA contains a retained frontend snapshot. See
[the IR contract](IR_VEGA_V0.md) and
[the compiler architecture](ARQUITECTURA_COMPILADOR.md).

Discovery metadata is advisory for generation, not a bypass around checking.
Generated source candidates are sent through the ordinary compiler pipeline.
Cases directly targeting lexer/parser/typeck/checker rejection must identify
the expected stage and use an independent classification rule rather than
assuming the compiler's own verdict is the oracle.

## 5. Generation strategies

### 5.1 Unit-test candidates

For each discoverable function, construct bounded candidates from parameter
types, return types, branch predicates, contracts, effects, and error paths.
Candidate families may include representative values, boundaries, zero,
negative values where the type permits them, numeric extrema, floating-point
special values, empty/non-empty strings and collections, enum variants,
`Option`/`Result` cases, and valid/invalid ownership flows.

There is no general expected result derivable from a function body. The engine
must attach an oracle before it calls a candidate a test. Generated source or
test descriptors are kept separate from production source and manual tests.
The user reviews, edits, accepts, or rejects candidates.

### 5.2 Property-based testing

Generators are type-directed and bounded by an explicit generation profile:

- Scalar domains declare value classes, boundary rules, and invalid-input
  treatment.
- Recursive values declare maximum depth, collection size, and cycle policy.
- Structs/enums and generic instantiations require a known concrete type and
  a supported construction/Drop path.
- Proprietary values and views must use real language constructors and valid
  lifetime/ownership rules; no fake references, generic pointers, or
  unverified resources are synthesized.
- Every case is classified as `valid`, `invalid_expected_rejection`, or
  `unknown`; unknown is not fed into a pass/fail counter.
- A seed is split deterministically by target identity and case index, so
  parallel scheduling does not change generated inputs.

Shrinking applies only after a stable failure predicate is recorded. Proposed
reductions include value shrinking, collection deletion, AST/subtree
reduction, and statement/block reduction. A minimized candidate is accepted
only if recompilation/re-execution preserves the same failure class and
oracle-relevant observation.

### 5.3 Fuzzing

The future campaign combines strategies where justified:

- Grammar-aware source generation and syntax-preserving mutation for frontend
  targets.
- Structure-aware generation from typed facts for valid programs.
- Deliberately invalid mutations for expected-rejection campaigns.
- Coverage-guided mutation only after stable coverage instrumentation exists.
- API/function-level input generation only for callable, typed targets with
  an approved harness.
- Runtime, collection, and backend fuzzing only for real operations in the
  declared subset.
- FFI fuzzing only against controlled fixtures and explicit contracts; an
  `extern` declaration does not make arbitrary libraries safe.

Crashes, panics, sanitizer findings, timeouts, unexpected accept/reject
decisions, invariant violations, and backend divergences have distinct failure
signatures. A timeout is not silently discarded as a flaky case. Campaigns
must have input/depth/time budgets and print or persist the reproducer.

### 5.4 Symbolic and concolic exploration

Path exploration consumes constraints derived from verified CFG/IR
representations, not a second interpretation of source syntax. It tracks
branch conditions, input constraints, loop bounds, error edges, ownership
states, and termination obligations only for operations with a defined
constraint translation.

The solver boundary must return `satisfiable`, `unsatisfiable`, `unknown`,
`timeout`, or `unsupported`; `unknown` is not treated as an unreachable path.
Loop/path bounds, nonlinear arithmetic, floating-point semantics, external
calls, FFI, and concurrency need explicit policies. Path explosion and solver
resource limits are reported as incomplete analysis, not successful coverage.

### 5.5 Coverage and mutation

Coverage is feedback for selecting more candidates, not an oracle of
correctness. Candidate metrics include source line/function/branch/condition,
basic block, selected path, diagnostics, and supported IR/Resource operation
coverage. The report states which metrics were instrumented and their scope.
ASM counters, if later implemented, must be inserted in the real ASM path;
instrumenting C alone does not measure ASM execution.

Mutation testing works only in disposable copies of inputs/artifacts.
Operators may alter operators, branch predicates, boundary constants, checks,
returns, and supported collection operations. Each mutant is classified as
killed, survived, invalid, or not applicable. Original source and approved
corpus are immutable inputs to a mutation campaign.

## 6. Oracles and result authority

An oracle answers “what outcome is expected?” and must be separate from input
generation and execution. Candidate oracle sources are:

1. Programmer-authored expected values/assertions.
2. Explicit preconditions, postconditions, invariants, or properties.
3. A separately implemented reference model with documented domain/limits.
4. Reviewed golden outputs/snapshots with explicit update review.
5. Algebraic or metamorphic relations whose preconditions are stated.
6. Differential observations among backends with independently established
   expectations where available.
7. Kernel-checked formal evidence, referenced by certificate identity and
   scope, never inferred from running tests.

A C/ASM mismatch is evidence of a discrepancy for that input, not proof which
backend is correct. If both agree, they may share a defect. A reference model
must not call the same implementation under test for its expected value.
Metamorphic relations require a defined semantic contract and cannot be
invented from observed output. AI suggestions are untrusted candidates until
run against an approved oracle.

Each result records the oracle identifier/version, assumptions, and verdict.
`no_oracle` and `inconclusive` remain visible. Tests may supply evidence
related to a formal obligation, but can never mark it formally discharged.

## 7. Backend and runtime comparison

For each target, the engine computes an explicit support intersection from the
real backend inventories and integration fixtures. On that intersection,
compare at least:

- stdout, stderr where specified, exit status, and declared observable
  effects;
- Vega-level success/error outcomes and diagnostics where the test targets
  compile-time behavior;
- allocation/free accounting and Drop behavior when instrumentation exists;
- sanitizer findings for the toolchain/runtime that sanitizer actually
  covers.

The same program, logical inputs, oracle, and relevant configuration are used
for every backend. An unsupported backend result is a reported rejection, not
an omitted comparison. C sanitizer coverage does not instrument handwritten
ASM memory operations. A future native backend joins only after it has a
verified support inventory and executable fixtures. No backend fallback is
allowed.

## 8. Safe execution, reproducibility, and regression lifecycle

A child process with a timeout is **not** by itself a sandbox. The design
distinguishes:

1. **Trusted local execution** — developer-controlled source and tools; the
   engine makes no containment guarantee.
2. **Isolated local execution** — a platform-specific profile with explicit
   CPU, memory, process, time, input-size, filesystem, network, and cleanup
   controls. If the requested profile cannot be enforced, fail closed or
   report it unsupported; do not silently run unisolated.
3. **Remote execution** — a separate future trust, transport, identity,
   resource, and artifact-integrity design; not implied by local execution.

FFI and native test programs execute in-process unless the harness specifically
isolates the whole child process. The engine does not assert that FFI libraries
are safe, and generated code is not an operating-system sandbox.

Every case/campaign records enough to replay it:

- Compiler version, commit, and executable/source fingerprint.
- Target, ABI, backend, toolchain versions, and relevant configuration.
- Generator/strategy version, root and derived seeds, case index, and exact
  input bytes or content-addressed artifact.
- Oracle ID/version and expected failure predicate.
- Time/resource limits, isolation profile, environment allowlist, and
  nondeterministic inputs.
- Exit status, stdout/stderr references or hashes, diagnostics, sanitizer
  findings, and failure signature.

Secrets and unrestricted environment variables are not copied into reports.
The original failing input remains immutable. Reduction creates a separate
candidate, verifies the same failure predicate, then proposes a regression.
Only a reviewed action promotes the candidate into the permanent corpus.
Existing cases are never deleted as “duplicates” without demonstrated
equivalence and review. Automated bots/agents may not promote or rewrite the
approved corpus.

## 9. AI, agents, and formal verification

Optional AI assistance may suggest inputs, properties, boundaries, reductions,
or explanations. Its outputs are labelled generated/unverified until the
compiler and runner execute them. The agent cannot certify correctness, change
an oracle silently, edit approved tests without authorization, or report a
candidate as passed. Machine-readable schemas, CLI JSON, and MCP contracts
remain English; human-facing text may use the approved localization service.

Testing and formal verification use separate status channels:

| Evidence | What it establishes | What it does not establish |
|---|---|---|
| Test executed/passed | One case ran and met its selected oracle. | General correctness or a theorem. |
| Property checked | Generated cases met a property over the observed sample/domain. | Universal truth outside that sample. |
| Fuzz campaign completed | A bounded campaign completed with recorded corpus/budget. | Exhaustive input coverage. |
| Path explored | A path condition was exercised or solved within stated limits. | All paths or termination unless separately proved. |
| Obligation generated | A formal claim was identified and linked to test evidence. | Obligation discharged. |
| Obligation discharged | Only the formal workflow's accepted evidence discharges it. | A test alone cannot produce this state. |
| Formal proof verified | A certificate was checked by the declared kernel. | Claims beyond the certificate's theorem and assumptions. |

The future integration can map `requires`, `ensures`, invariants, termination,
IR-preservation, and backend obligations to executable evidence and
counterexample candidates. It must preserve the separate formal status and
kernel decision in [the VFV roadmap](ROADMAP_VERIFICACION_FORMAL.md).

## 10. Open technical decisions

No option below is selected or approved by this document. The alternatives,
trade-offs, compiler impact, dependencies, and maintenance criteria are
recorded in [TEST_GENERATION_ARCHITECTURE.md](TEST_GENERATION_ARCHITECTURE.md);
selection belongs to TEST-0 and must avoid unnecessary mandatory dependencies.

## 11. Acceptance boundary

This document records a design, not an implementation. The complete future
capability is accepted only with reviewed oracles, reproducible campaigns,
generation and reduction, exact backend subsets, process-safety profiles,
auditable corpus promotion, formal-status separation, tests for the engine
itself, and integration into the required CI without replacing current
security gates. Detailed per-milestone exit evidence is in
[ROADMAP_AUTOMATIC_TESTING.md](ROADMAP_AUTOMATIC_TESTING.md).
