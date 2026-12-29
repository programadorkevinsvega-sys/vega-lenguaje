# Roadmap: Vega Automatic Testing Engine

> **Status: documented/designed, planned, and blocked from implementation.**
> This roadmap registers the future **Vega Automatic Testing Engine** phase.
> It does not claim that the engine exists or change the current P0, VFV, DX/AX,
> architecture-refactoring, or CI priorities.

The functional design is in [AUTOMATIC_TESTING_VEGA.md](AUTOMATIC_TESTING_VEGA.md);
the component, data, and decision design is in
[TEST_GENERATION_ARCHITECTURE.md](TEST_GENERATION_ARCHITECTURE.md).

## 1. Phase registration and gates

The phase identifier is **TEST**, with milestones TEST-0 through TEST-8. These
IDs are local to the Automatic Testing Engine roadmap. They do not reuse or
renumber VF1–VF8, DX1–DX6, IA phases, OOP milestones, or existing CI jobs.

The current work is documentation/design only. It does not start TEST-0 and
does not authorize production code changes. Before the Automatic Testing
Engine phase begins, verify on the relevant branch/commit:

1. The ongoing architectural refactoring is complete, reviewed, and supported
   by its required integration evidence.
2. The mandatory 300-logical-line source gate has zero violations.
3. Existing tests, fixtures, assertions, required security gates, and
   supported behavior have been preserved; none were weakened or removed.
4. P0 is closed by the current P0 criteria and observable CI evidence on the
   actual commit, not by a historical run or a documentation statement.
5. The initial TEST-0 design is coordinated with the then-current architecture,
   verified IR, backend inventories, and security/formal roadmaps.

If a prerequisite is missing, engine implementation remains blocked. Do not
rely on the current architecture progress snapshot as proof of readiness;
inspect current code, gates, and CI for the commit being considered.

Closing these gates must **not** make this phase a prerequisite for the start
or completion of already approved phases such as VFV or DX/AX. TEST owns its
own schedule. Existing manual/security testing remains in force throughout;
the engine may extend it but cannot replace or weaken it.

**First production-code milestone:** TEST-1. TEST-0 finalizes the design,
contracts, oracles, safety profile, persistence, reproducibility, and
dependency decisions. TEST-0 may proceed in parallel with VF1 after P0 closes
and its own entry gates pass. TEST-1 must wait for both TEST-0 exit and VF1
baseline closure before writing engine code. Neither milestone may implement
the engine before the phase-entry gates above.

The shared sequencing rule is recorded in
[ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md).

## 2. Milestones

| Milestone | Scope and dependencies | Acceptance evidence and exit condition |
|---|---|---|
| **TEST-0 — Design and contracts** | Begins only after the phase gates. Resolve the open decision register; define the programmer-authored test descriptor and source/discovery convention, `assert`/`assert_eq` contracts, fixture lifecycle, parameter cases, selection/filter behavior, unit/integration/e2e boundaries, expected outcomes, CLI compatibility, semantic snapshot boundary, independent oracle policy, persistence/report schema, seed/replay contract, and platform-specific safety profiles. | Reviewed, versioned manual-test contract; exact initial discovery roots, stable ID rules, assertion type/ownership semantics, fixture cleanup behavior, parameterization and selection rules, expected-failure classifications, and `vega test`/`vega --test` compatibility recorded; oracle independence, unsupported behavior, dependencies, and maintenance documented. No engine implementation is counted here. |
| **TEST-1 — Manual test foundation and unit generation** | Depends on TEST-0 and VF1 baseline closure. First implement deterministic discovery and execution of programmer-authored tests, assertion/expected-outcome reporting, fixture lifecycle, parameter cases, filters, and unit/integration/e2e selection as approved. Only after that foundation works, discover callable functions and use compiler facts to produce reviewable unit-test candidates in the same test model. | Positive and negative tests cover discovery, empty/malformed selections, assertion failures, fixture setup/cleanup paths, parameter-case isolation and IDs, expected `Result`/compile-rejection/panic outcomes, and category boundaries. Existing `--test` behavior is preserved. Generation is tied to a compilation snapshot; candidates re-enter normal frontend/IR/backend gates, carry explicit oracle provenance, cannot overwrite production/manual tests, and an unknown oracle means no verdict. |
| **TEST-2 — Property-based testing** | Depends on TEST-1 and approved property/test-spec contracts. Add typed and recursive generators, domain restrictions, boundary strategies, deterministic seeds, per-case budgets, and failure shrinking. | Positive and expected-rejection domains are independently classified; seeds replay exactly regardless of worker order; generated properties report sample/scope limitations; shrink preserves the same failure predicate; ownership/Drop cases use real supported values. |
| **TEST-3 — Fuzzing** | Depends on TEST-0 and stable case/report contracts; can reuse TEST-1/2 facilities where complete. Add mutation-based, grammar-aware, structure-aware and coverage-guided fuzzing; compiler/frontend/runtime/API targets; reviewed regression replay. | Bounded deterministic campaigns; distinct crash/panic/timeout/sanitizer/acceptance/oracle/divergence outcomes; valid and invalid corpora; reducer preserves failure identity; raw and minimized cases remain linked; permanent promotion requires review. |
| **TEST-4 — Coverage and differential testing** | Depends on verified target identity and backend support inventories. Implement coverage instrumentation/collection and execute common cases on C, ASM, and future native backend only when available. | Metrics state exact instrumentation scope; coverage is not called correctness; comparison uses the real support intersection and compares outputs, errors, exit status, effects, and resource/Drop evidence where implemented; unsupported cases are explicit; independent oracles remain distinct. |
| **TEST-5 — Symbolic and concolic testing** | Depends on stable verified CFG/IR access, constraint semantics, budgets, and TEST-0 solver decision. | Constraints originate from supported verified representations; integer/floating semantics and ownership states are preserved; solver identity/options are recorded; `unknown`, timeout, unsupported, bounded, and unreachable states differ; path explosion/loops/FFI/concurrency limits are explicit. |
| **TEST-6 — Contract generation and mutation testing** | Depends on approved contract/property semantics and disposable input snapshots. Add precondition-satisfying and invalid-domain candidates, postcondition/invariant checks, termination-related test evidence, mutation operators, and test-effectiveness reports. | Contracts and mutation sets are versioned; only independent oracles classify outcomes; original inputs/corpus stay immutable; surviving/killed/inapplicable mutants are distinguished; tests are not presented as formal proofs or universal contract discharge. |
| **TEST-7 — Formal-verification integration** | Depends on the relevant VF formal bundle/kernel interfaces when those milestones exist; unrelated TEST milestones need not wait for this integration. | Tests can link to obligations and produce executable evidence/counterexample candidates; formal proof status is read only from kernel-checked certificates; obligation generated, evidence attached, obligation discharged, and proof verified remain separate. No formal phase identifier is replaced. |
| **TEST-8 — Full ecosystem integration** | Depends on the preceding TEST milestones and the existing CLI/CI/security architecture. Integrate `vega test`, JSON/human reports, required CI, LSP/MCP/agent adapters where applicable, docs, performance, security, and certification. | Existing manual/security suites remain mandatory and unchanged in strength; all required capabilities have working implementations or an explicitly approved scope decision; tests/reports are replayable; isolation claims are verified per platform; regression promotion is auditable; supported matrices and all limitations are published. |

Milestones may proceed in parallel only where no listed dependency or shared
contract is violated. “Parallel” does not permit different ownership,
typechecking, oracle, or backend semantics. No listed capability disappears
because it is difficult: if it cannot be enabled, record the exact blocker and
keep the milestone/open status honest.

## 3. Shared milestone gates

Each milestone must:

- Keep all manual tests, source fixtures, security tests, original assertions,
  and existing pass/fail expectations. New generated tests are additive.
- Use one compiler pipeline and the verified semantic facts/IR already
  approved for the target. No hidden C-to-ASM or ASM-to-C fallback.
- Include positive and negative engine tests and a deterministic replay test
  for every introduced behavior.
- Attribute every expected result to a named oracle with documented scope and
  independence. Never equate backend agreement, AI output, or coverage with
  correctness.
- Fail clearly on unsupported profiles and record incomplete, unknown, and
  timed-out work rather than reporting success.
- Preserve original failure artifacts, reduction lineage, and review history.
- Respect source modularity and the 300-logical-line gate for every
  first-party code/test/script file.
- Pass the required repository CI and security gates on the actual commit.

No phase can be marked complete by documentation, a parser option, a single
green generated sample, sanitizer execution alone, or a differential fixture
outside the declared support matrix.

## 4. Relationship to existing work

The current suite includes deterministic security-focused generators,
differential frontend fuzzing, accepted-program audits, sanitizers, and
reviewed regression replay. Those controls remain independently required.
`vega --test <program>` remains the existing single-program build/run mode
unless a separately reviewed CLI compatibility decision says otherwise.

The phase consumes the canonical IR/backend contracts in
[IR_VEGA_V0.md](IR_VEGA_V0.md) and
[BACKENDS_C_ASM.md](BACKENDS_C_ASM.md), the security acceptance requirements
in [CERTIFICACION_INTEGRAL_SEGURIDAD.md](CERTIFICACION_INTEGRAL_SEGURIDAD.md),
and formal-status rules in
[ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). It neither
creates a formal proof kernel nor changes VF1–VF8 sequencing. Integration with
LSP/MCP is an adapter; neither becomes a compiler dependency.

## 5. Status reporting

Until the entry conditions pass, report **DOCUMENTED / DESIGNED / PLANNED —
IMPLEMENTATION BLOCKED**. TEST-0 is not complete until its decisions/contracts
are reviewed and recorded. Production implementation begins at TEST-1 only
after TEST-0 exit and the architecture/P0 gates.

For each later milestone, report separately:

- documented/designed/planned/implemented status;
- tests executed, command, revision, target, backend, and result;
- generated, passed, failed, inconclusive, unsupported, and incomplete case
  counts;
- oracle identity, coverage/path scope, and any reduction/promotion;
- formal evidence status and certificate identity, or explicit absence.

Never report “testing verified the compiler” without a scoped, named formal
certificate; never report “the engine supports all backends” without the
backend/target/operation matrix and executed evidence.
