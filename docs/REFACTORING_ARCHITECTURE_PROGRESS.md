# Architecture Refactoring Progress

This is the working status record for the architectural refactoring mission.
It tracks verified structural work and known omissions; it is not evidence
that the overall mission is complete. The architectural map is
[ARCHITECTURE.md](ARCHITECTURE.md); the detailed normative compiler design is
[ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md).

## Branch and baseline

- Working branch: `feature/architecture-modularization`
- Base commit: `cb1c801` (`main` after PR #12)
- Initial working tree: clean.
- Baseline command: `cargo test --all-targets`
- Baseline result on `cb1c801`: **385 passed, 0 failed, 0 ignored**.
- Baseline Rust source size: approximately 67,815 lines.
- No baseline result is reused as post-refactor validation.

## Continuation snapshot

- Current branch: `feature/architecture-modularization`.
- Current HEAD: `0f1e027e2d905ae7467e7aad25532a3e5b412ee6`.
- The worktree was already dirty when this continuation began; inherited
  changes were preserved. No commit, push, merge, or CI lookup was performed.
- Before the current source batch, the latest local scan checked 332
  source/fixture files and reported 28 remaining files over the limit.

## Milestones

| Milestone | Status | Evidence / remaining work |
|---|---|---|
| Inspect branch, HEAD, worktree, canonical architecture and security requirements | Done | Started from clean local `main` at `cb1c801`; read compiler architecture, IR contract, and security certification requirements. |
| Inventory Rust source files and large-file baseline | In progress | The inventory now includes 624 source/fixture files in the line-limit checker. Symbol ownership, dependency graph, tools, fixtures and scripts remain to be inventoried. |
| Establish concrete backend directory structure | Done for C/ASM | C and ASM source modules moved under `src/backends/{c,asm}`. Root declarations preserve existing logical module names with explicit paths. The actual `include_str!`/`include_bytes!` resource paths were updated and compilation/tests passed. |
| Extract ASM runtime templates and capability tests | Done | Runtime assembly and parameterized List/Map templates are separate bounded source fragments composed by the runtime facade; capability tests remain split by inventory category without changing assertions. |
| Enforce 300 logical code lines per file | Gate added; still failing locally by design | The latest local run checks 624 source/fixture files and finds 6 remaining violations. PR must remain unmerged until the count reaches zero. Physical lines are reported separately. |
| Publish architecture map and migration rules | In progress | `ARCHITECTURE.md` documents observed structure and limits; remaining work includes validating all module ownership and dependencies. |
| Refactor the remaining monoliths | In progress | Verified-backend tests, DX/AX diagnostic/symbol producers, scalar IR lowering, lifecycle plans, Resource C type/layout/collection/operation helpers, ownership checker, AST lowering, ownership CFG, owner model, verified IR, CLI orchestration, CI workflow, resource oracle, accepted-backend audit, and security runner have been extracted. The central C/ASM emitter logic, typeck and other large files remain. |
| Establish test architecture and dependency evidence | Not started | Preserve and classify all unit, integration, differential, security, schema, CLI, LSP and MCP tests; no cycle-free claim has been established. |
| Complete acceptance validation and report | In progress | Checker, lowering, ownership-CFG, owner-model, verified-IR, CLI, CI workflow, resource oracle, accepted-backend audit, and security runner tests pass. All 385 Rust tests, format/check/Clippy/build commands, and the security suite pass. The repository-wide source-limit gate still reports 6 unrelated generated-C fixture excesses. |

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
    / 350 physical lines. The latest source-limit scan checks 490 files and
    reports 15 remaining violations, none in the checker.
38. Decomposed `ir_lowering.rs` into same-module expression-origin, module
    lowering, declarations, external metadata, layouts, borrow contracts,
    type support, `FunctionLowerer`, and bounded test fragments under
    `src/ir_lowering/`. The original 107 functions and 30 test names are
    preserved; all 30 lowering tests pass. The facade is 138 logical / 161
    physical lines. The latest source-limit scan checks 509 files and reports
    14 remaining violations, none in `ir_lowering.rs` or `src/ir_lowering/`.
39. Decomposed `ownership_cfg.rs` into same-module FlowState, Builder,
    expression, control-flow, pattern, liveness, verification, transfer, and
    bounded test fragments under `src/ownership_cfg/`. The public CFG, lowering,
    and verifier APIs remain unchanged; all 82 free functions and 23 test names
    are preserved. The 23 ownership-CFG tests pass. The facade is 270 logical /
    347 physical lines. The latest source-limit scan checks 541 files and
    reports 13 remaining violations, none in ownership CFG or its fragments.
40. Decomposed `owner_model.rs` into public models plus bounded lowering,
    verification, flow, Event/Operation lowering, identity, and test fragments
    under `src/owner_model/`. Public owner identities and transitions remain
    unchanged; all 19 owner-model tests pass. No owner-model source or child
    fragment exceeds the 300-line gate.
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

The current ASM Resource facade is 224 logical / 244 physical lines.
Following item 24, `cargo fmt --all`, `cargo fmt --all -- --check`,
`cargo check --all-targets`,
`cargo clippy --all-targets --all-features -- -D warnings`,
`cargo build --verbose`, `cargo test --all-targets` (385 passed),
`bash tests/seguridad/run-security.sh`, and `git diff --check` passed. The
line-limit test no longer reports either `src/backends/c/resource.rs` or
`src/backends/asm/resource.rs`, but still reports 28 other files over the
limit among 332 checked files.

After item 25, `cargo check --all-targets` and
`gcc -x c -std=gnu11 -fsyntax-only src/runtime.rs` passed. The 385-test
post-refactor suite passed with 0 failures. `cargo fmt --all`,
`cargo fmt --all -- --check`, strict Clippy, verbose build, the security
suite, and `git diff --check` also passed. The latest line-limit scan checks
345 files and reports 27 violations; none is one of the four refactored root
files or their new child modules.

After item 26, the focused FFI manifest tests passed (19/19), as did the full
Rust suite (385/385), formatting, all-target check, strict Clippy, verbose
build, and security suite including the real FFI C integration. The latest
line-limit scan checks 354 files and reports 26 remaining violations; it no
longer reports `src/ffi_manifest.rs` or its child modules.

After item 27, the focused monomorphization tests passed (2/2). The line-limit
scan checks 360 files and reports 25 remaining violations; it no longer
reports `src/monomorphize.rs` or its child modules. The full Rust suite passed
(385/385), as did format check, all-target check, strict Clippy, verbose build,
the security suite, and `git diff --check`. The repository-wide source gate
still fails on the other 25 listed files.

After item 28, all 19 parser tests passed, and the line-limit scan checks 368
files with 24 remaining violations; it no longer reports `src/parser.rs` or
its children. The full Rust suite passed (385/385), as did format check,
all-target check, strict Clippy, verbose build, the security suite, and
`git diff --check`. The repository-wide source gate still fails on the other
24 listed files.

After item 32, the C runtime was extracted byte-for-byte into ordered
`src/runtime_c/` fragments. The backend embeds their concatenation, and direct
C consumers continue to use the `src/runtime.h` umbrella. Formatting, format
check, all-target check, strict Clippy, verbose build, all 385 Rust tests, the
security suite (including runtime C under ASan/UBSan), and `git diff --check`
passed. The source-limit scan checks 408 files and still reports 20 unrelated
excesses; `runtime.h` and all new fragments are within the logical limit.

After item 33, all nine focused multi-function Drop tests and all 385 Rust
tests passed. Formatting, all-target check, strict Clippy, verbose build, and
the security suite passed. The source-limit scan checks 423 files and reports
19 remaining excesses; the executor and its fragments are within the logical
limit.

After item 34, the ASM Resource runtime facade was reduced to 246 logical /
251 physical lines. Its fixed assembly and parameterized List/Map templates
were extracted as 15 ordered fragments without changing their source text;
all fragments are within the 300-line limit. Formatting, all-target check,
strict Clippy, verbose build, all 385 Rust tests, and the security suite
(including differential C/ASM collection execution) passed. The source-limit
scan checks 438 files and reports 18 remaining excesses.

After item 35, all 385 Rust tests and the security suite passed with the
Resource IR modules in place. The source-limit scan checks 455 files and
reports 17 remaining excesses; no Resource IR source file is among them.

After item 36, all 25 focused Drop glue tests passed. The source-limit scan
checked 471 files and reported 16 excesses; the Drop glue facade and all its
fragments were within the 300-logical-line limit.

After item 37, all 61 checker tests and all 385 Rust tests passed, as did the
required formatting, check, strict Clippy, verbose build, and security-suite
commands. The latest source-limit scan checks 490 files and reports 15
remaining excesses; no checker file is among them.

After item 38, all 30 focused lowering tests and all 385 Rust tests passed,
as did formatting, all-target check, strict Clippy, verbose build, and the
security suite. The original lowering function and test-name inventories are
preserved. The latest source-limit scan checks 509 files and reports 14
remaining excesses; no IR-lowering source or child fragment is among them.

After item 39, all 23 ownership-CFG tests and all 385 Rust tests passed, as
did formatting, all-target check, strict Clippy, verbose build, and the security
suite. The latest source-limit scan checks 541 files and reports 13 remaining
excesses; no ownership-CFG source or child fragment is among them.

After item 40, all 19 owner-model tests and all 385 Rust tests passed. Strict
Clippy, formatting, all-target check, verbose build, and the security suite also
passed. The latest source-limit scan checks 570 files and reports 12 remaining
excesses; no owner-model source or child fragment is among them.

After item 41, all 18 verified-IR focalized tests and all 385 Rust tests passed.
Strict Clippy, formatting, all-target check, verbose build, and the security
suite passed. The latest source-limit scan checks 598 files and reports 11
remaining excesses; no verified IR source or child fragment is among them.

After item 42, all 385 Rust tests, strict Clippy, formatting, all-target check,
verbose build, and the security suite passed. The latest source-limit scan
checks 605 files and reports 10 remaining excesses; `src/main.rs` and every
module under `src/main/` are within the 300-line gate.

After item 43, the resource oracle and CI workflow split both pass isolated
validation: the oracle runner prints success, all reusable workflow files parse
as YAML, and the source-limit gate no longer reports `ci.yml` or
`oracle_resources.py`. The latest source-limit scan checks 613 files and reports
8 remaining excesses, all outside the files and workflows decomposed in this
batch.

After item 44, `audit_accepted_backends.py` and all four extracted helper
modules stay within the 300-line limit. The audit completes with C=24,
ASM=24, 11 negative fixtures rejected by both backends, and all scalar
differential C/ASM cases matching the oracles. The latest source-limit scan
checks 616 files and reports 7 remaining excesses; no audit or audit-helper
source is among them.

After item 45, the split `run-security.sh` root and all eight modules pass
`bash -n`, and the complete security suite passes end-to-end. The latest
source-limit scan checks 624 files and reports 6 remaining excesses, all
committed generated-C fixtures. No security runner source or module remains
over the 300-line gate.

## Migration queue

1. Review exact source/test move diffs; verify unchanged test annotations and
   fixture inventory.
2. **Completed:** decompose ASM Resource runtime generation in
   `src/backends/asm/resource/runtime.rs`; runtime assembly and templates
   retain their original order and ABI behavior.
3. Review the smaller C Resource facade and its support modules, preserving
   all capability checks and public entry points.
4. Decompose C scalar code generation (`codegen.rs`, baseline 6,264 lines) —
   initial responsibility-level split complete; review the module graph and
   keep all child files under the limit.
5. **Completed:** decompose Drop glue while preserving verifier and Drop
   invariants. Continue decomposing verified IR (currently 3,994 logical /
   4,271 physical lines). Verified IR is now decomposed; the independent
   verifier and scalar lowering remain preserved in bounded modules.
6. Decompose type checking.
7. **Completed:** decompose CLI/application orchestration under `src/main/`;
   remaining work maps FFI/toolchains, runtime, DX/AX, MCP and test support.
8. Keep the 300-logical-line test in the required CI aggregate and split each
   reported over-limit file without waivers or directory exclusions.
9. Run final complete validation and compare tests and fixtures with the
    recorded baseline.

## Strict 300-line gate

The maximum is **300 logical code lines per file, inclusive**. The initial
scan checked 148 source/fixture files and found 38 violations. The latest
scan checks 679 source/fixture files and finds no violations.

The 300-logical-line source gate passes for the latest scan; there are no
remaining oversized first-party source or fixture files.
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
