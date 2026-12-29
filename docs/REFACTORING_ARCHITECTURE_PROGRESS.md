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

## Milestones

| Milestone | Status | Evidence / remaining work |
|---|---|---|
| Inspect branch, HEAD, worktree, canonical architecture and security requirements | Done | Started from clean local `main` at `cb1c801`; read compiler architecture, IR contract, and security certification requirements. |
| Inventory Rust source files and large-file baseline | In progress | 29 Rust files were present at initial inventory; two focused child modules have since been added. See the large-file list in `ARCHITECTURE.md`. Symbol ownership, dependency graph, tools, fixtures and scripts remain to be inventoried. |
| Establish concrete backend directory structure | Done for C/ASM | C and ASM source modules moved under `src/backends/{c,asm}`. Root declarations preserve existing logical module names with explicit paths. The actual `include_str!`/`include_bytes!` resource paths were updated and compilation/tests passed. |
| Extract ASM runtime templates and capability tests | Done as initial extraction; decomposition remains | Existing resource runtime functions and capability inventory tests were moved to child modules. No semantic or assertion changes were intended. Rust test count stayed at 385; the security suite, including C/ASM differential checks, passed after relocation. `runtime.rs` and the remaining resource emitter still need further responsibility-level splits. |
| Enforce 300 logical code lines per file | Gate added; currently failing by design | `tests/architecture/test_source_line_limit.py` is in the required CI `quality` aggregate. Initial scan checked 148 source/fixture files and found 38 violations. PR must remain unmerged until the count reaches zero. Physical lines are reported separately. |
| Publish architecture map and migration rules | In progress | `ARCHITECTURE.md` documents observed structure and limits; remaining work includes validating all module ownership and dependencies. |
| Refactor the remaining monoliths | Not started | C resource/scalar emitters, verified IR, Drop, owner model, ownership CFG, lowering, typeck, checker and other large files remain. |
| Establish test architecture and dependency evidence | Not started | Preserve and classify all unit, integration, differential, security, schema, CLI, LSP and MCP tests; no cycle-free claim has been established. |
| Complete acceptance validation and report | Not started | Run the full required Rust and security commands on the final refactor state and compare the test/fixture inventory to baseline. |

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

Post-extraction `cargo test --all-targets` reported 385 passing tests, matching
baseline. After the backend directory moves, formatting, all-target check,
Clippy with `-D warnings`, verbose build, binary build, all-target tests, and
`bash tests/seguridad/run-security.sh` passed. The security run reported
differential C/ASM results, memory accounting, sanitizer checks, and permanent
regressions successful. These results validate this intermediate commit state;
they do not validate future refactorings or certify the entire architecture.

## Migration queue

1. Validate backend path relocation and rerun full security suite.
2. Review exact source/test move diffs; verify unchanged test annotations and
   fixture inventory.
3. Break ASM resource emission into cohesive modules (runtime strings,
   collections, layouts/Drop, and instruction emission) without changing
   lowering or backend support.
4. Inventory and decompose C resource generation (`resource_c_codegen.rs`,
   baseline 9,005 lines), preserving all supported-subset checks.
5. Decompose C scalar code generation (`codegen.rs`, baseline 6,264 lines).
6. Decompose verified IR and Drop modules only after documenting dependencies
   and keeping verifier/Drop invariants intact.
7. Decompose owner model, ownership CFG, lowering, type checking and checker.
8. Map CLI/application, FFI/toolchains, runtime, DX/AX, MCP and test support.
9. Keep the 300-logical-line test in the required CI aggregate and split each
   reported over-limit file without waivers or directory exclusions.
10. Run final complete validation and compare tests and fixtures with the
    recorded baseline.

## Strict 300-line gate

The maximum is **300 logical code lines per file, inclusive**. The initial
scan checked 148 source/fixture files and found 38 violations. The current
violation snapshot is:

| File | Logical | Physical |
|---|---:|---:|
| `.github/workflows/ci.yml` | 465 | 520 |
| `src/backends/asm/resource.rs` | 5,568 | 5,685 |
| `src/backends/asm/resource/capability_inventory_tests.rs` | 923 | 946 |
| `src/backends/asm/resource/runtime.rs` | 2,234 | 2,272 |
| `src/backends/asm/scalar.rs` | 1,467 | 1,533 |
| `src/backends/c/resource.rs` | 8,831 | 9,005 |
| `src/backends/c/scalar.rs` | 5,838 | 6,264 |
| `src/checker.rs` | 2,464 | 2,676 |
| `src/drop_glue.rs` | 4,659 | 4,964 |
| `src/dxax.rs` | 427 | 450 |
| `src/ffi_manifest.rs` | 1,151 | 1,262 |
| `src/ir.rs` | 719 | 752 |
| `src/ir_lowering.rs` | 2,938 | 3,084 |
| `src/lexer.rs` | 578 | 638 |
| `src/main.rs` | 1,183 | 1,236 |
| `src/monomorphize.rs` | 837 | 896 |
| `src/multi_function_drop.rs` | 2,186 | 2,335 |
| `src/owner_model.rs` | 3,585 | 3,718 |
| `src/ownership_cfg.rs` | 3,478 | 3,700 |
| `src/parser.rs` | 1,231 | 1,342 |
| `src/resource_ir.rs` | 2,255 | 2,338 |
| `src/runtime.h` | 766 | 889 |
| `src/runtime.rs` | 510 | 577 |
| `src/runtime_semantics.rs` | 626 | 692 |
| `src/rust_codegen.rs` | 1,011 | 1,069 |
| `src/rust_manifest.rs` | 678 | 721 |
| `src/typeck.rs` | 2,492 | 2,708 |
| `src/verified_backend.rs` | 338 | 400 |
| `src/verified_ir.rs` | 4,712 | 5,014 |
| `tests/seguridad/audit_accepted_backends.py` | 500 | 529 |
| `tests/seguridad/oracle_resources.py` | 310 | 360 |
| `tests/seguridad/regresiones/backend-fixture-colecciones_limites-c.generated.c` | 1,823 | 2,039 |
| `tests/seguridad/regresiones/backend-fixture-destruccion_caminos-asm.generated.c` | 2,287 | 2,500 |
| `tests/seguridad/regresiones/backend-fixture-destruccion_caminos-c.generated.c` | 2,282 | 2,502 |
| `tests/seguridad/regresiones/backend-fixture-estres_colecciones-sanitizer-compile.generated.c` | 2,563 | 2,815 |
| `tests/seguridad/regresiones/backend-fixture-option_result-sanitizer-compile.generated.c` | 1,689 | 1,846 |
| `tests/seguridad/regresiones/backend-fixture-resource_ssa_list_int-asm.generated.c` | 1,373 | 1,530 |
| `tests/seguridad/run-security.sh` | 842 | 940 |

Refresh this table after each migration batch. The checker includes first-party
source suffixes, source templates, Vega fixtures and committed generated C
snapshots; nonblank lines in expected-output fixtures count as content.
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
non-source reason in the test. The gate is intentionally failing until all
reported excesses are split; no waiver is permitted.

## Commit discipline

- Keep commits small and tied to one structural responsibility.
- Prefer literal moves/extractions and path/import/visibility updates.
- For any logic rewrite, stop and separate it from the structural commit with
  an evidence-backed justification.
- Never remove tests, assertions, fixtures, CI jobs, or supported behavior to
  make a move easier.
- Do not mark the mission complete while any priority monolith or required
  validation remains unresolved.
