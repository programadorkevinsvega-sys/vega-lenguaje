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
9. Add architecture checks/reports only after the actual module boundaries and
   known exceptions are established; do not enforce arbitrary line limits.
10. Run final complete validation and compare tests and fixtures with the
    recorded baseline.

## Commit discipline

- Keep commits small and tied to one structural responsibility.
- Prefer literal moves/extractions and path/import/visibility updates.
- For any logic rewrite, stop and separate it from the structural commit with
  an evidence-backed justification.
- Never remove tests, assertions, fixtures, CI jobs, or supported behavior to
  make a move easier.
- Do not mark the mission complete while any priority monolith or required
  validation remains unresolved.
