# Architecture Refactoring Progress

This is the working status record for the architectural refactoring mission.
It tracks verified structural work and known omissions; it is not evidence
that the overall mission is complete. The architectural map is
[ARCHITECTURE.md](ARCHITECTURE.md); the detailed normative compiler design is
[ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md).

## Original branch and refactoring baseline (historical)

- Working branch: `feature/verified-resource-ssa-continuation`
- Original refactoring snapshot HEAD: `ed1fcbbb030167ef4efa85a699d529b80fee8142`
  (historical; not the current branch HEAD).
- Base commit: `cb1c8019a713a5f7cd3d67c972711f07e252c9ab`
  (`2026-12-29T03:40:31-05:00`; `main` after PR #12)
- The statements and measurements in this baseline section describe that
  historical snapshot only.
- Baseline command: `cargo test --all-targets`
- Baseline result on `cb1c801`: **385 passed, 0 failed, 0 ignored**.
- Baseline Rust source size: approximately 67,815 lines.
- No baseline result is reused as post-refactor validation.

## Historical continuation snapshot

- Snapshot recorded at commit `0f1e027e2d905ae7467e7aad25532a3e5b412ee6`
  (`2026-12-29T04:03:59-05:00`); it is historical, not the current HEAD.
- The worktree was already dirty when this continuation began; inherited
  changes were preserved. No commit, push, merge, or CI lookup was performed.
- The source-limit counts from this historical continuation are superseded by
  the dated current measurement in the strict-gate section below.

## PR #14 verifier hardening continuation

This continuation starts from `626bfd1ff4d20d8ff2a3e4cd3235ad747936f119` on
`feature/verified-resource-ssa-continuation`; it preserves the previously
published extractions and does not change Vega language semantics.

The corrected module graph exposed the production cycle
`verified_ir → resource_ir → owner_model → verified_ir`. Both direct
`verified_ir → resource_ir` dependencies were removed: `verified_ir` no longer
lowers/verifies Resource SSA from frontend verification and no longer owns the
combined Resource SSA/low-level verifier or re-exports the Resource low-level
model. `resource_ir` retains its Resource SSA verifier and owns
`ResourceLowLevelModule`. The integration boundary in `verified_backend`
performs `verify_resource_bundle`, which revalidates Resource SSA and compares
the low-level module against the canonical lowering before a backend consumes
the pair. `VerifiedBackendModule::lower_and_verify` and the existing
`ir_pipeline` runtime-instance coordinator keep the frontend, Resource,
low-level, and Drop checks in the production path. Direct C/ASM emission APIs
retain the same pair validation; diagnostics for invalid Resource SSA remain
specific and actionable.

`tests/architecture/boundaries.json` now prohibits a direct
`verified-ir → resource-ir` dependency, and
`tests/architecture/test_module_boundaries.py` runs the AST-based module graph
checker against the production repository and isolated positive/negative
fixtures. The cycle walker retains same-layer edges, reports only directed
cycles that cross classified layers, and keeps test-only and production edges
separate. `cfg` classification is conservative: only expressions proven
exclusive to tests are test-only; unsupported conditional forms fail
explicitly. These checks establish structural evidence, not formal semantic
preservation or full certification of the compiler.

## Milestones

| Milestone | Status | Evidence / remaining work |
|---|---|---|
| Inspect branch, HEAD, worktree, canonical architecture and security requirements | Done | Started from clean local `main` at `cb1c801`; read compiler architecture, IR contract, and security certification requirements. |
| Inventory Rust source files and large-file baseline | In progress | Symbol ownership, dependency graph, tools, fixtures and scripts remain to be inventoried. Use the dated strict-gate record below for the current number of scanned files. |
| Establish concrete backend directory structure | Done for C/ASM | C and ASM source modules moved under `src/backends/{c,asm}`. Root declarations preserve existing logical module names with explicit paths. The actual `include_str!`/`include_bytes!` resource paths were updated and compilation/tests passed. |
| Extract ASM runtime templates and capability tests | Done | Runtime assembly and parameterized List/Map templates are separate bounded source fragments composed by the runtime facade; capability tests remain split by inventory category without changing assertions. |
| Enforce 300 logical code lines per file | Gate added; current local measurement passes | The dated strict-gate record below is the sole current repository-wide result. Physical lines are reported separately. |
| Publish architecture map and migration rules | In progress | `ARCHITECTURE.md` documents observed structure and limits; remaining work includes validating all module ownership and dependencies. |
| Refactor the remaining monoliths | In progress | Verified-backend tests, DX/AX diagnostic/symbol producers, scalar IR lowering, lifecycle plans, Resource C type/layout/collection/operation helpers, ownership checker, AST lowering, ownership CFG, owner model, verified IR, CLI orchestration, CI workflow, resource oracle, accepted-backend audit, and security runner have been extracted. The central C/ASM emitter logic, typeck and other large files remain. |
| Establish test architecture and dependency evidence | Not started | Preserve and classify all unit, integration, differential, security, schema, CLI, LSP and MCP tests; no cycle-free claim has been established. |
| Complete acceptance validation and report | In progress | Checker, lowering, ownership-CFG, owner-model, verified-IR, CLI, CI workflow, resource oracle, accepted-backend audit, and security runner tests pass in their recorded historical runs. The current repository-wide source-limit result is recorded separately below. |

## Completed structural changes in this branch

1. Added `src/backends/c/` and `src/backends/asm/` containing real existing
   scalar/resource emitters, rather than empty placeholders.
2. Moved the ASM capability-inventory tests out of the resource emitter into
   `src/backends/asm/resource/capability_inventory_tests.rs`.
3. Moved the contiguous ASM resource runtime-template implementations into
   `src/backends/asm/resource/runtime.rs`.
4. Preserved the existing root-level logical module names via explicit
   `#[path]` declarations. No compiler API or command behavior was intended to
   change.
5. Moved verified-backend regression tests to
   `src/verified_backend/tests.rs`; the production module now contains only
   bundle validation and accessors.
6. Split DX/AX diagnostics and symbol serialization into
   `src/dxax/diagnostics.rs` and `src/dxax/symbols.rs`, preserving the existing
   `crate::dxax` API through re-exports.
7. Split scalar IR model declarations from its lowering. Statement and
   expression visitors and their original regressions now live in focused
   `src/ir/lowering/` modules; `crate::ir::lower` and its data types retain
   their existing paths.
8. Split lifecycle plans into dynamic-container, monomorphization, unwind,
   async-cancellation and target-ABI modules while preserving
   `crate::runtime_semantics` re-exports.
9. Extracted C Resource type support, layouts, Drop glue helpers, runtime
   declarations, List/Map/Option/Result helpers, and `FunctionEmitter`
   operation methods under `src/backends/c/resource/`.
10. Moved borrowed/owned expression access, field/local/binary/index lowering,
    method calls, Match lowering, Option[Int] Match lowering, and
    ForNext/Try/Propagate/Return terminator handlers to separate Resource
    emitter modules. The parent emitter remains oversized.
11. Split the C scalar backend into API, model, legacy AST test generator,
    scalar SSA, Resource module, Drop/FFI, expression, collection, method,
    statement, and test modules. Existing `crate::codegen` entry points remain
    available through the facade, and 38 scalar tests retain their assertions
    in focused children.
12. Split the ASM scalar backend into validation, function emission, frame
     layout, terminator emission, assembly finalization, and test modules.
     Existing verified scalar and Resource entry points remain available; the
     original tests and embedded Vega fixture indentation are preserved.
13. Split ASM capability-inventory tests into symbol/type, instruction
     matrix, supported-case, and unsupported-value modules, retaining their
     shared fixture and classification helpers.
14. Began decomposing the ASM Resource backend: separated input validation and
     per-module planning, then moved frame setup, function emission, ownership,
     collection, and expression helper methods into same-scope implementation
     fragments. At that checkpoint the large instruction, call, and terminator
     dispatchers still remained in the parent; subsequent work is recorded in
     items 21-24.
15. Continued C Resource decomposition: moved owner construction, pattern
     binding/assignment, owner reads/moves/drop/assignment, allocation
     instructions, instruction dispatch, function setup/emission, and ownership
     bookkeeping into focused child modules. Extracted layout specialization,
     module emission, declaration prechecks, and terminator/instruction
     capability checks while preserving the fail-closed support predicate.
     At that checkpoint, `resource.rs` had 1,980 logical / 2,029 physical
     lines; later work is tracked in item 18 below.
16. Moved Drop layout verification and verified-path execution behind their
     existing public re-exports. The 25 Drop glue tests remain in the same test
     module and are included from ten bounded source fragments.
17. The 17 verified-IR tests remain unchanged in the same module and are now
     included from three bounded fragments. `verified_ir.rs` is now 3,994
     logical / 4,271 physical lines.
18. Continued C Resource decomposition: extracted platform and external-call
      emission, direct Vega calls, and the call-expression dispatcher into
      focused modules. Moved the Resource emission API and its two regression
      tests and shared type/layout/name lookup helpers to dedicated modules
      without removing assertions or changing public call paths. At that
      checkpoint the parent had 1,138 logical / 1,155 physical lines.
19. Extracted C Resource expression dispatch and separated call, map-method,
      and value capability checks into focused support modules. The parent now
      meets the inclusive limit at 300 logical / 315 physical lines. No
      capability case was removed; the strict gate confirms it is no longer an
      excess.
20. Moved the Resource SSA C backend's central `support_error` capability
      predicate into `src/backends/c/resource/support_error.rs`, keeping the
      public facade re-export and all prior checks intact. This reduces the
      parent to 165 logical / 176 physical lines without changing its
      fail-closed subset.
21. Extracted ASM Resource capability classification, type/layout helpers,
      frame support, and module emission into bounded same-scope child files.
      The predicates and rejection messages remain unchanged.
22. Split ASM Resource terminator handling into separate ForNext, Match, Try,
      Propagate, and Return fragments, retaining the common dispatcher.
23. Split instruction handling into allocation/collection, owner, and
      assignment fragments. Existing variant checks and emitted operations
      were moved without changing their conditions.
24. Split call emission into named builtins, supported methods, unwraps,
      printing, direct Vega calls, and ABI argument preparation. The public
      emitter still receives the same verified Resource SSA input.
25. Split AST definitions into program, declaration, statement, and
      expression modules while preserving `crate::ast` re-exports. Extracted
      contract parsing/tests and lexer scanning/indentation without changing
      grammar or tokenization. Split the legacy C runtime template into ordered
      core, filesystem, network, HTTP request, and HTTP response headers; the
      moved runtime sections remain byte-identical and in order.
26. Split the FFI manifest into model, operations, general validation,
      interface validation, AST interface derivation, and bounded test modules.
      The `crate::ffi_manifest` facade and all existing manifest fields,
      validation methods, derivation helpers, and 19 regression tests remain.
      Only visibility/import plumbing changed to connect sibling modules.
27. Split generic specialization into inference/unification, substitution,
    specialization orchestration, runtime-instance generation, and type
    identity helpers under `src/monomorphize/`. The public facade and existing
    tests remain; the extraction changed only module placement, imports, and
    sibling visibility plumbing.
28. Split the parser implementation into same-scope declaration, signature,
    extern, nominal-type, statement, pattern, and expression modules under
    `src/parser/`. The public `Parser` API and all 19 tests remain; internal
    method visibility is limited to the parser parent, and the moved fixture
    include path was adjusted for its new test-file location.
29. Split `rust_manifest.rs` into Cargo context/metadata, Rust interface and
    local-package descriptors, environment/fingerprint collection, sealed
    manifest writing, native build orchestration, and tests under
    `src/rust_manifest/`. The public discovery/build/result APIs remain
    available; only module placement and internal imports/visibility changed.
    The five existing manifest tests pass after extraction.
30. Split `rust_codegen.rs` into validation, scope/type tracking, statement
    emission, expression/call emission, Rust type/path helpers, and preserved
    tests under `src/rust_codegen/`. Its public `generate` API and all nine
    existing tests remain; the moved implementation only required internal
    imports and sibling-method visibility changes.
31. Split `typeck.rs` into focused helpers, state/unification/facts, external
    FFI validation, declaration registration and program checks, function and
    pattern checking, expression inference, generic/call resolution, and
    bounded test fragments under `src/typeck/`. The public type/facts models
    and analysis APIs remain; all 32 typechecker tests pass after extraction.
    The original program-pass order is retained by the `run` coordinator.
32. Split the embedded C runtime into byte-preserved ordered fragments under
    `src/runtime_c/`. `runtime.h` remains a compatibility umbrella for direct
    C consumers, while the backend concatenates the fragments into generated
    sources so emission does not depend on include paths.
33. Split `multi_function_drop.rs` into same-scope state, helper, call, unwind,
    frame, entry, and focused test fragments under `multi_function_drop/`.
    The public executor and all nine tests remain. The frame setup returns its
    local state from a block so the selected-path body can be included
    separately without changing its control flow.
34. Split the ASM Resource runtime into 15 ordered fixed-assembly and
    parameterized List/Map template fragments, retaining source order and
    runtime behavior.
35. Decomposed `resource_ir.rs` into a facade plus model, support, lowering,
    verification, and low-level conversion modules. Lowering is split across
    metadata, blocks, values, literals, and List/Map calls; verification is
    split across value IDs, typed operations, containers, and ownership
    instructions. The public API and existing Resource IR tests remain
    available, and the source-limit gate no longer reports this file.
36. Decomposed `drop_glue.rs` into same-scope fragments for layout support and
    calculation, recursive Drop-plan construction, C probe generation,
    runtime models/execution, and ownership-path transfers. Existing layout
    verification and CFG path execution modules remain intact; the facade
    retains its public API and all 25 Drop glue tests pass. No ownership,
    destruction, layout, or backend behavior was intentionally changed.
37. Decomposed `checker.rs` into same-module implementation, liveness,
    analysis-helper, and bounded test fragments under `src/checker/`. The
    public ownership-checker API and verification barriers remain unchanged;
    all 61 checker tests and all 385 Rust tests pass. The facade is 271 logical
    / 350 physical lines. Historical scan totals are not current status.
38. Decomposed `ir_lowering.rs` into same-module expression-origin, module
    lowering, declarations, external metadata, layouts, borrow contracts,
    type support, `FunctionLowerer`, and bounded test fragments under
    `src/ir_lowering/`. The original 107 functions and 30 test names are
    preserved; all 30 lowering tests pass. The facade is 138 logical / 161
    physical lines. Historical scan totals are not current status.
39. Decomposed `ownership_cfg.rs` into real Rust submodules under
    `src/ownership_cfg/`. CFG types are defined in `model.rs`, builder state in
    `builder.rs`, flow-state types and operations in `flow_state.rs`, and tests
    are declared as test modules; the facade exposes the existing CFG, lowering,
    and verifier APIs. There are no `include!` directives or `use super::*`
    imports in this component. All 23 ownership-CFG tests pass. The facade is
    95 physical lines.
40. Decomposed `owner_model.rs` into public models plus bounded lowering,
    verification, flow, Event/Operation lowering, identity, and test fragments
    under `src/owner_model/`. Public owner identities and transitions remain
    unchanged; all 19 owner-model tests pass. The identity registry no longer
    depends on the flow-state module, and final verification delegates
    duplicate-name validation to the module verifier. No owner-model source or
    child fragment exceeds the 300-line gate.
41. Decomposed `verified_ir.rs` into bounded model, low-level verification,
    frontend verification, CFG flow, scalar lowering, and test fragments under
    `src/verified_ir/`. The public IR model/verifier APIs remain unchanged;
    all 17 verified-IR test cases and the 18 focalized verified-IR/ir-lowering
    tests pass. The root facade is 37 physical/logical lines, and no
    `verified_ir.rs` source or child fragment exceeds the 300-line gate.
42. Decomposed `main.rs` into a short binary entry point plus bounded CLI
    options, special-mode/manifest orchestration, frontend/source, Rust,
    ASM, FFI-header and C backend modules under `src/main/`. The original
    CLI modes and diagnostic/build helper functions are preserved; `main.rs`
    and every child module stay within the 300-line gate.
43. Decomposed CI and the resource oracle. `.github/workflows/ci.yml` is now a
    root trigger/aggregate; focused reusable workflows live under
    `.github/workflows/ci-*.yml`. `tests/seguridad/oracle_resources.py` is a
    compatibility facade for `tests/seguridad/oracle_resources_model.py`;
    existing imports and the independent oracle runner remain usable. Neither
    CI nor the oracle remains in the source-limit inventory.
44. Decomposed the accepted-backend auditor. `audit_accepted_backends.py`
    remains the executable facade and delegates context/reduction/sanitizer
    helpers, scalar differential cases, and accepted-fixture partitioning to
    focused modules under `tests/seguridad/audit_accepted_backends_*.py`.
    The audit retains C/ASM expected outputs, P0 fixtures, negative fixtures,
    ASM inventory checks and the current 24/24 positive / 11/11 negative
    classification. It no longer remains in the source-limit inventory.
45. Decomposed `run-security.sh` into a short root runner plus eight ordered
    modules under `tests/seguridad/run_security/`. The root keeps compiler,
    workdir/trap, environment variables and `compile_sanitized`; the modules
    preserve all 30 group ranges, command order and final success output.
    The complete security suite passes from the new root runner, and
    `run-security.sh` and all modules are within the 300-line gate.
46. Completed `5.5.md` for `ir_lowering`: module construction, function
    preparation, function lowering, declarations, locals, type/ownership
    facts, layouts, external metadata, borrow contracts, expression origins,
    expression lowering, and statement/pattern lowering are separate
    same-module files. Runtime-instance attachment and its verification/Drop
    orchestration moved to `src/ir_pipeline.rs`; `ir_lowering` now only
    transforms checked frontend data into `FrontendModule`. Existing lowering
    behavior and all 30 focused tests are preserved.
47. Completed `5.6.md` for `multi_function_drop`: the facade contains only
    real Rust module declarations/re-exports; state and owner identity,
    frame execution, call resolution/transfers, unwind cleanup, place helpers,
    and tests are separate modules. Child modules now import their crate and
    sibling dependencies directly instead of depending on imports in the
    facade. The implementation and all nine focused tests are preserved; no
    ownership/Drop behavior was intentionally rewritten.
48. Completed the structural scope of `5.7.md` for `drop_glue`: the facade
    now contains only module declarations and API re-exports. Layout, plan,
    target-layout, and runtime models are in model modules; layout
    calculation, layout verification, plan construction, independent plan
    verification, path-place resolution, ownership transfers, Drop execution,
    runtime APIs, CFG-path execution, and the C probe are separated. Children
    import sibling/domain dependencies directly rather than relying on
    facade-level imports. `drop_path_place_of` moved unchanged out of
    `verified_path` to avoid a path-transfer/path-execution dependency cycle.
    The plan verifier traverses verified layouts independently of the builder
    and does not call the builder or its arity/substitution helpers. It checks
    exact reachable bodies, generic instantiations, recursive edges,
    unreachable entries, and layout-only aggregate metadata. Plan production
    and C/ASM input boundaries invoke this verifier. The C probe also checks
    it before emission. Regression tests cover recursive generic plans,
    malformed arity, changed/missing bodies, and valid layout-only metadata.
    This is independent algorithmic validation, not a formal proof of Drop
    correctness or external-library behavior.
    Final validation on this worktree passed: `cargo fmt --all`,
    `cargo fmt --all -- --check`, `cargo check --all-targets`,
    `cargo clippy --all-targets --all-features -- -D warnings`,
    `cargo build --verbose`, `cargo test --all-targets` (389 passed),
    `python3 tests/architecture/test_source_line_limit.py` (713
    files; 0 violations), `git diff --check`, and
    `bash tests/seguridad/run-security.sh` (10 security tests and backend
    checks passed). Branch `feature/architecture-real-modules`, HEAD
    `1f87fbb`; no commit or push was made.

49. Completed the structural scope of `5.8.md` for the C and ASM backends.
    C Resource validation, verified Resource emission, and runtime/final C
    assembly are separate modules; ASM scalar API/dispatch is separate from
    the facade, validation, and emission. Both production routes consume the
    canonical verified backend inputs. Backend-specific C and x86-64 assembly
    emission remain independent; no shared emitter abstraction was added.
    Existing lowering, ownership, Drop, collection, and ABI behavior was
    preserved. Validation passed: `cargo fmt --all`,
    `cargo fmt --all -- --check`, `cargo check --all-targets`,
    `cargo clippy --all-targets --all-features -- -D warnings`,
    `cargo build --verbose`, `cargo test --all-targets` (389 passed),
    `python3 tests/architecture/test_source_line_limit.py` (716 files,
    0 violations), `git diff --check`, and
    `bash tests/seguridad/run-security.sh` (10 tests and backend checks).
    This structural refactor and its tests do not constitute a formal proof
    of frontend-to-backend preservation or global memory safety.

50. Reorganized the ASM Resource `FunctionEmitter` fragments by responsibility:
    expression dispatch, owned values, String construction/conversion, binary
    operations, Map reads/mutations, List operations, collection transfers,
    owner instructions/transfers, aggregate construction, String/Struct/container
    Drop, function-body emission, and emitter context are now named Rust
    modules. The old numbered expression, collection, ownership, frame-setup,
    and function-emission module names are absent from this backend subtree;
    its implementation no longer relies on `include!`. Emission logic was
    moved without intended semantic changes; imports and module dispatch were
    adapted to the current Resource instruction representation. The initial
    line-limit run identified oversized Map and Drop modules, which were split
    into Map-read and Struct-Drop responsibilities; the final gate passed.
    Validation on this dirty worktree passed: `cargo fmt --all`,
    `cargo fmt --all -- --check`, `cargo check --all-targets`,
    `cargo clippy --all-targets --all-features -- -D warnings`,
    `cargo build --verbose`, `cargo test --all-targets` (389 passed),
    `cargo test asm` (22 passed), the source-line gate (720 files,
    0 violations), `git diff --check`, and
    `bash tests/seguridad/run-security.sh`. These tests do not prove formal
    frontend-to-backend preservation or global memory safety. Branch
    `feature/architecture-real-modules`, HEAD
    `1f87fbb132cd887b365963cb0b66cbd91f393631`; no commit or push was made.

51. Applied an encapsulation pass to the C and ASM backend API boundary:
    backend generation entry points, the FFI header generator, support
    predicates, backend error types/fields, and facade re-exports that are
    consumed only inside this binary crate now use `pub(crate)` instead of
    unrestricted `pub`. The required crate-internal callers and tests still
    compile. No `pub`-unrestricted declarations remain under
    `src/backends/c/` or `src/backends/asm/`. This is a scoped pass for those
    backend trees, not completion of rule B across every module in the
    repository. Validation passed: `cargo fmt --all`,
    `cargo fmt --all -- --check`, `cargo check --all-targets`,
    `cargo clippy --all-targets --all-features -- -D warnings`,
    `cargo build --verbose`, `cargo test --all-targets` (389 passed),
    the source-line gate (720 files, 0 violations), `git diff --check`, and
    `bash tests/seguridad/run-security.sh`. Branch
    `feature/architecture-real-modules`, HEAD
    `1f87fbb132cd887b365963cb0b66cbd91f393631`; no commit or push was made.

The current ASM Resource facade is 224 logical / 244 physical lines.
Following item 24, `cargo fmt --all`, `cargo fmt --all -- --check`,
`cargo check --all-targets`,
`cargo clippy --all-targets --all-features -- -D warnings`,
`cargo build --verbose`, `cargo test --all-targets` (385 passed),
`bash tests/seguridad/run-security.sh`, and `git diff --check` passed. The
line-limit test no longer reports either `src/backends/c/resource.rs` or
`src/backends/asm/resource.rs`. Historical scan totals are omitted here
because their execution timestamps were not retained.

After item 25, `cargo check --all-targets` and
`gcc -x c -std=gnu11 -fsyntax-only src/runtime.rs` passed. The 385-test
post-refactor suite passed with 0 failures. `cargo fmt --all`,
`cargo fmt --all -- --check`, strict Clippy, verbose build, the security
suite, and `git diff --check` also passed. The line-limit scan at that
checkpoint did not report the four refactored root files or their new child
modules as violations.

After item 26, the focused FFI manifest tests passed (19/19), as did the full
Rust suite (385/385), formatting, all-target check, strict Clippy, verbose
build, and security suite including the real FFI C integration. The line-limit
scan at that checkpoint no longer reported `src/ffi_manifest.rs` or its child
modules.

After item 27, the focused monomorphization tests passed (2/2). The line-limit
scan at that checkpoint no longer reported `src/monomorphize.rs` or its child
modules. The full Rust suite passed
(385/385), as did format check, all-target check, strict Clippy, verbose build,
the security suite, and `git diff --check`.

After item 28, all 19 parser tests passed, and the line-limit scan at that
checkpoint no longer reported `src/parser.rs` or its children. The full Rust
suite passed (385/385), as did format check,
all-target check, strict Clippy, verbose build, the security suite, and
`git diff --check`. The repository-wide source gate still fails on the other
24 listed files.

After item 32, the C runtime was extracted byte-for-byte into ordered
`src/runtime_c/` fragments. The backend embeds their concatenation, and direct
C consumers continue to use the `src/runtime.h` umbrella. Formatting, format
check, all-target check, strict Clippy, verbose build, all 385 Rust tests, the
security suite (including runtime C under ASan/UBSan), and `git diff --check`
passed. `runtime.h` and all new fragments are within the logical limit.

After item 33, all nine focused multi-function Drop tests and all 385 Rust
tests passed. Formatting, all-target check, strict Clippy, verbose build, and
the security suite passed. The executor and its fragments are within the
logical limit.

After item 34, the ASM Resource runtime facade was reduced to 246 logical /
251 physical lines. Its fixed assembly and parameterized List/Map templates
were extracted as 15 ordered fragments without changing their source text;
all fragments are within the 300-line limit. Formatting, all-target check,
strict Clippy, verbose build, all 385 Rust tests, and the security suite
(including differential C/ASM collection execution) passed.

After item 35, all 385 Rust tests and the security suite passed with the
Resource IR modules in place; no Resource IR source file was reported over
the logical limit at that checkpoint.

After item 36, all 25 focused Drop glue tests passed; the Drop glue facade and
all its fragments were within the 300-logical-line limit.

After item 37, all 61 checker tests and all 385 Rust tests passed, as did the
required formatting, check, strict Clippy, verbose build, and security-suite
commands. No checker file was reported over the logical limit at that
checkpoint.

After item 38, all 30 focused lowering tests and all 385 Rust tests passed,
as did formatting, all-target check, strict Clippy, verbose build, and the
security suite. The original lowering function and test-name inventories are
preserved. No IR-lowering source or child fragment was reported over the
logical limit at that checkpoint.

After item 39, all 23 ownership-CFG tests and all 385 Rust tests passed, as
did formatting, all-target check, strict Clippy, verbose build, and the security
suite. No ownership-CFG source or child fragment was reported over the
logical limit at that checkpoint.

After item 40, all 19 owner-model tests and all 385 Rust tests passed. Strict
Clippy, formatting, all-target check, verbose build, and the security suite also
passed. No owner-model source or child fragment was reported over the logical
limit at that checkpoint.

After item 41, all 18 verified-IR focalized tests and all 385 Rust tests passed.
Strict Clippy, formatting, all-target check, verbose build, and the security
suite passed. No verified IR source or child fragment was reported over the
logical limit at that checkpoint.

After item 42, all 385 Rust tests, strict Clippy, formatting, all-target check,
verbose build, and the security suite passed. `src/main.rs` and every module
under `src/main/` were within the 300-line gate at that checkpoint.

After item 43, the resource oracle and CI workflow split both pass isolated
validation: the oracle runner prints success, all reusable workflow files parse
as YAML, and the source-limit gate no longer reports `ci.yml` or
`oracle_resources.py`.

After item 44, `audit_accepted_backends.py` and all four extracted helper
modules stay within the 300-line limit. The audit completes with C=24,
ASM=24, 11 negative fixtures rejected by both backends, and all scalar
differential C/ASM cases matching the oracles. No audit or audit-helper
source was reported over the logical limit at that checkpoint.

After item 45, the split `run-security.sh` root and all eight modules pass
`bash -n`, and the complete security suite passes end-to-end. This historical
checkpoint's source-scan count was recorded without an execution timestamp and
is not used as current status. No security runner source or module remained
over the 300-line gate.

After item 47, all nine focused multi-function Drop tests passed; the facade
and its child modules have explicit module boundaries, with no `include!` or
`use super::*`. `cargo fmt --all`, `cargo fmt --all -- --check`,
`cargo check --all-targets`,
`cargo clippy --all-targets --all-features -- -D warnings`,
`cargo build --verbose`, `cargo test --all-targets` (387 passed),
`bash tests/seguridad/run-security.sh`,
`python3 tests/architecture/test_source_line_limit.py` (707 files, no
violations), and `git diff --check` all passed.

After item 46, all 30 focused lowering tests and all 387 Rust tests passed.
Formatting, all-target check, strict Clippy, verbose build, and the complete
security suite passed. The source-line gate checks extant tracked/untracked
files in the worktree and passed with no logical-line violations. Its initial
run exposed a stale tracked path for the moved `function_setup.rs`; the gate
now skips index entries whose file no longer exists in the worktree, without
excluding any extant source or directory.

## PR #14 implementation update

Starting from `626bfd1ff4d20d8ff2a3e4cd3235ad747936f119`, this follow-up
corrects the module graph and removes the verified-IR/Resource-IR cycle
without reverting or repeating the structural extractions above.

The cycle route was `verified_ir → resource_ir → owner_model → verified_ir`.
The two `verified_ir → resource_ir` edges came from frontend verification
lowering Resource SSA and from the combined Resource SSA/low-level check.
Resource validation now remains in `resource_ir`; the combined compatibility
check is `verified_backend::verify_resource_bundle`, called by
`VerifiedBackendModule::lower_and_verify` and by direct C/ASM Resource emission
boundaries. The Resource low-level type remains owned by `resource_ir`. The
bundle continues to derive both representations from one frontend compilation,
and mismatched representations remain rejected.

The architecture manifest explicitly rejects `verified-ir → resource-ir`.
The verifier retains intra-layer edges while searching directed cross-layer
cycles, reports full routes/imports, and scopes production and test graphs
separately. Its `cfg` parser only labels a dependency test-only when that is
provable; unsupported conditional forms report an error. The architecture
suite currently includes 17 tests, including real-source graph validation,
same-layer-only cycles, A→A→B→A and indirect cycles, test-only cycles,
production `cfg` evasions, and the prohibited-layer negative fixture. This is
structural evidence only and does not close the remaining refactoring,
semantic-preservation, or formal-verification criteria.

Local validation of the source tree based on
`626bfd1ff4d20d8ff2a3e4cd3235ad747936f119` passed before publication; those
source and test contents were published unchanged in
`9071d2f4ec3a8d6cb21617a094a2d857b12b4ac5`:

- `cargo fmt --all -- --check`, `cargo check --all-targets`, strict Clippy,
  `cargo build --all-targets`, `cargo build --verbose`,
  `cargo build --bin lenguaje`, and `cargo test --all-targets` (435 passed).
- `python3 tests/architecture/test_module_boundaries.py` (17 passed) and
  `python3 tests/architecture/test_source_line_limit.py` (755 files, no
  violations).
- DX/AX schema/producer validation and the complete security suite.
- CI-equivalent C/ASM backend, C ABI, Rust-native ABI, and example workflows.
  GCC emitted a nonfatal `memchr` bounds warning while compiling
  `ejemplos/servidor.lang`; all examples compiled and the finite examples ran.
- GitHub CI completed successfully for both `push` and `pull_request` events
  on `9071d2f4ec3a8d6cb21617a094a2d857b12b4ac5`; `quality` and all required
  component jobs passed. See the
  [PR run](https://github.com/programadorkevinsvega-sys/vega-lenguaje/actions/runs/53020982650)
  and [push run](https://github.com/programadorkevinsvega-sys/vega-lenguaje/actions/runs/53020976737).

## Migration queue

1. Review exact source/test move diffs; verify unchanged test annotations and
   fixture inventory.
2. **Completed:** decompose ASM Resource runtime generation in
   `src/backends/asm/resource/runtime.rs`; runtime assembly and templates
   retain their original order and ABI behavior.
3. Review the smaller C Resource facade and its support modules, preserving
   all capability checks and public entry points.
4. **Completed structurally:** decompose C scalar code generation
   (`codegen.rs`, baseline 6,264 lines); review the module graph and keep all
   child files under the limit.
5. **Completed structurally:** decompose Drop glue and verified IR while
   preserving their existing verifiers and scalar lowering. Their structural
   extraction is not a formal correctness certification.
6. **Completed structurally:** decompose type checking; semantic and security
   certification remain separate gates.
7. **Completed structurally:** decompose CLI/application orchestration under
   `src/main/`; this does not claim every CLI mode or integration is formally
   certified.
8. Keep the 300-logical-line test in the required CI aggregate and split each
   reported over-limit file without waivers or directory exclusions.
9. **Local validation complete for this follow-up:** verify the final
   published commit's GitHub CI and preserve its result; broader baseline
   comparisons remain separate from this cycle/cfg correction.

## Strict 300-line gate

The maximum is **300 logical code lines per file, inclusive**. This section
is the single authoritative current repository-wide measurement; historical
scan totals without execution timestamps are intentionally not repeated.

| Measurement field | Recorded value |
|---|---|
| Command | `python3 tests/architecture/test_source_line_limit.py` |
| Source revision | Source/tests published unchanged in `9071d2f4ec3a8d6cb21617a094a2d857b12b4ac5`; gate ran immediately before commit on the content-identical worktree. |
| Revision timestamp | Measured pre-publication; content subsequently committed as `9071d2f4ec3a8d6cb21617a094a2d857b12b4ac5`. |
| Measurement timestamp | `2026-12-31T13:54:42-05:00` |
| Worktree scope | All extant tracked and untracked first-party source/fixture files. |
| Result | 755 source/fixture files checked; 0 logical-line violations. |
| Largest logical count | `src/backends/asm/resource/module_plan.rs`: 299 lines. |
| Largest physical count | `src/verified_ir/frontend_models.rs`: 347 lines. |

The gate passes for the recorded source contents published in the implementation
commit. Do not treat this local measurement as proof that a later source change
passes.

The checker includes first-party source suffixes, source templates, Vega
fixtures and committed generated C snapshots; nonblank lines in expected-output
fixtures count as content.
The `backend-fixture-resource_ssa_list_int-asm.generated.c` snapshot is
preserved byte-for-byte across seven included fragments; each fragment and the
wrapper is below the limit, and the reconstructed C compiles and executes.
The `backend-fixture-option_result-sanitizer-compile.generated.c` snapshot is
preserved byte-for-byte across eight included fragments. Both the original and
split source retain the existing `try_result_0` unused-variable warning under
`-Werror`; sanitizer builds allowing that warning execute with identical
output and exit status.
The `backend-fixture-colecciones_limites-c.generated.c` snapshot is preserved
byte-for-byte across nine included fragments, with byte-identical
preprocessor output. Both the original and split source retain the recorded
`value` undeclared C compilation error.
The `backend-fixture-destruccion_caminos-c.generated.c` snapshot is preserved
byte-for-byte across ten included fragments, with byte-identical preprocessor
output. The original and split sources both retain the four recorded
undeclared-`v` C compilation errors.
The `backend-fixture-destruccion_caminos-asm.generated.c` snapshot is
preserved byte-for-byte across ten included fragments, with byte-identical
preprocessor output. Original and split C compile and execute with identical
output and exit status; the ASM rejection remains represented by its fixture
metadata.
The `backend-fixture-estres_colecciones-sanitizer-compile.generated.c`
snapshot is preserved byte-for-byte across eleven included fragments, with
byte-identical preprocessor output. Strict compilation retains the original
unused-`value` warning; sanitizer builds allowing that warning execute with
identical output and exit status.
Explicit non-source classifications are documentation (`.md`), serialized
schemas/data (`.json`), package/configuration and lock metadata (`.toml`,
`.lock`), repository ignore metadata (`.gitignore`) and model prompt profiles
(`.wormai-*`). The only path-component exclusions are temporary build or
dependency outputs and caches (`target`, `node_modules`, Python environments
and bytecode, and named tool caches). No source, test, example or fixture
directory is excluded. No unmodified vendored third-party source is currently
classified or excluded.

Logical counts ignore blank/comment-only lines; physical counts are reported
independently. Multiline strings/templates containing source count as code.
Every new file extension must be classified as source or given an explicit
non-source reason in the test. No waiver is used.

## Commit discipline

- Keep commits small and tied to one structural responsibility.
- Prefer literal moves/extractions and path/import/visibility updates.
- For any logic rewrite, stop and separate it from the structural commit with
  an evidence-backed justification.
- Never remove tests, assertions, fixtures, CI jobs, or supported behavior to
  make a move easier.
- Do not mark the mission complete while any priority monolith or required
  validation remains unresolved.
