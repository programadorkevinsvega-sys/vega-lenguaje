# Vega Architecture

This document describes the repository structure observed during the
architecture refactoring. It is an implementation map, not a claim that the
full target architecture has been completed. The normative compiler design
remains in [ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md), and the
verified IR contract remains in [IR_VEGA_V0.md](IR_VEGA_V0.md).

## Current crate boundary

The repository currently builds one Rust binary crate, `lenguaje`, from
`src/main.rs`. The compiler modules are declared by that root. They are not yet
independent library crates or a Cargo workspace. Refactoring should first
establish meaningful module boundaries; crate extraction requires separate
evidence of an independently useful API and controlled dependencies.

`main.rs` currently owns command-line parsing and compilation orchestration.
The source files still declared there under their existing logical names may
use explicit `#[path]` attributes to live in responsibility-based
directories. This preserves current `crate::module` references while files
are moved; it does not by itself establish a new semantic layer.

## Existing module responsibilities

| Area | Current modules and ownership |
|---|---|
| CLI and orchestration | `main.rs` parses command modes, validates options, loads source/contracts, and sequences compiler work. |
| Frontend | `ast.rs`, `lexer.rs`, `parser.rs`; `typeck.rs` resolves/checks types and `checker.rs` checks ownership-related source facts. |
| Contracts and native toolchains | `contracts.rs`, `ffi_manifest.rs`, `ffi_toolchain.rs`, `rust_manifest.rs`, `rust_toolchain.rs`. |
| Ownership and destruction | `ownership_cfg.rs`, `owner_model.rs` (with `owner_model/identity.rs`), `drop_glue.rs`, `multi_function_drop.rs`. |
| IR and verification | `ir.rs`, `ir_lowering.rs`, `verified_ir.rs`, `resource_ir.rs`, `verified_backend.rs`. These are distinct representations and must not be collapsed into one presumed lowering. |
| C backend | `backends/c/scalar.rs` (formerly `codegen.rs`) and `backends/c/resource.rs` (formerly `resource_c_codegen.rs`). |
| ASM backend | `backends/asm/scalar.rs` (formerly `asm_codegen.rs`) and `backends/asm/resource.rs` (formerly `asm_string_codegen.rs`), with ASM resource runtime templates and capability tests in child modules. |
| Native Rust backend | `rust_codegen.rs`, using the separate Cargo/rustc route. |
| Developer/agent tooling | `dxax.rs` and `mcp_server.rs`. |
| Runtime models | `runtime.rs` and `runtime_semantics.rs`. |
| Tests | Rust unit tests are currently mostly colocated in source modules; end-to-end and security checks live under `tests/`, especially `tests/seguridad/`. |

These are observed ownership groupings by file and existing documentation.
The dependency graph has not yet been exhaustively measured, so this document
does not claim that all cycles or excessive coupling have been eliminated.

## Current source layout

```text
src/
├── backends/
│   ├── asm/
│   │   ├── scalar.rs
│   │   ├── resource.rs
│   │   └── resource/
│   │       ├── capability_inventory_tests.rs
│   │       └── runtime.rs
│   └── c/
│       ├── resource.rs
│       └── scalar.rs
├── owner_model/
│   └── identity.rs
├── [frontend, semantic, IR, ownership, tooling, runtime and FFI modules]
└── main.rs
```

The bracketed line represents existing root-level modules, not a directory or
an empty placeholder. Further directories are introduced only when concrete
source files are moved into them.

## Pipeline and dependency constraints

The implemented compilation flow and limits are detailed in
[ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md). In summary, the
frontend checks precede lowering and verification; verified representations
are the backend boundary. Resource SSA, low-level data, and scalar routes have
specific existing limits. The C and ASM emitters must retain their exact
supported subsets and reject unsupported operations; Rust remains a separate
Cargo/rustc route.

The following are architectural constraints for every refactoring change:

- Do not move semantic decisions into a backend or tooling adapter.
- Do not make a backend depend on CLI parsing or re-interpret source AST to
  compensate for missing verified data.
- Do not combine Resource SSA, low-level IR, frontend facts, or backend
  capability checks into an invented common representation.
- Keep each existing verification gate and its ordering.
- Keep runtime and FFI boundaries explicit; a module move cannot strengthen
  claims about external code.
- Prefer a direct module dependency over a new abstraction when the latter
  has no demonstrated consumer or invariant.

## Refactoring and review rules

1. Establish a baseline for the affected tests before moving code.
2. Make one responsibility-level extraction per commit where practical.
3. Keep moved function bodies and test assertions unchanged. Imports and
   visibility may change only as required by the new module boundary.
4. Review the diff as a move/extraction: distinguish moved lines from
   rewritten lines and justify any non-mechanical logic changes separately.
5. Preserve every test and fixture. Compare test counts and run the relevant
   integration/security suites after each coherent extraction.
6. Do not update expected outputs merely to accommodate a refactor.
7. Update this map only after the resulting structure exists and is verified.
8. Do not claim the architecture is complete while high-priority monoliths or
   unverified dependency boundaries remain.
9. Every first-party maintained source file has a hard maximum of 300 logical
   code lines, inclusive. The automated test also reports physical lines.
   The gate covers Rust, C/C++, headers, assembly, Python, Shell,
   JavaScript/TypeScript, Vega, executable examples, tests, fixtures, scripts,
   source templates, and committed first-party generated source.
10. The mandatory gate is
    `python3 tests/architecture/test_source_line_limit.py`; CI includes it in
    the required `quality` aggregate. It is intentionally blocking while
    existing oversized files remain.

## Known large-file work remaining

Physical line counts below were measured on the `main` baseline `cb1c801`
before this refactor branch. The 300-line requirement applies to logical code
lines; physical counts are reported separately by the mandatory test.

| Baseline file | Lines | Follow-up |
|---|---:|---|
| `resource_c_codegen.rs` | 9,005 | Separate concrete C resource-emission responsibilities while preserving dispatch and outputs. |
| `asm_string_codegen.rs` | 8,900 | Initial runtime and test extractions are underway; split the remaining emitter by cohesive responsibilities. |
| `codegen.rs` | 6,264 | Separate scalar C emission responsibilities after mapping shared helpers. |
| `verified_ir.rs` | 5,014 | Inventory model, verifier, and test ownership before extraction; preserve the independent verifier. |
| `drop_glue.rs` | 4,964 | Separate plan/model/verification responsibilities without changing Drop contracts. |
| `owner_model.rs` | 3,718 | Preserve canonical owner identities and verified transitions. |
| `ownership_cfg.rs` | 3,700 | Separate CFG construction and verification only after mapping shared state. |
| `ir_lowering.rs` | 3,084 | Identify lowering responsibilities without changing frontend facts or IR semantics. |
| `typeck.rs` | 2,708 | Preserve type facts and diagnostic behavior. |
| `checker.rs` | 2,676 | Preserve ownership checker behavior and both existing verification barriers. |

The initial strict scan checks 148 source/fixture files. It found 38 files
over the logical limit; CI prints both logical and physical counts for every
violation. No source or test directory is excluded. The scan's explicit
non-source classifications and temporary-output/cache exclusions are
documented next to the test implementation.

The complete current milestone status and remaining migration queue are
maintained in [REFACTORING_ARCHITECTURE_PROGRESS.md](REFACTORING_ARCHITECTURE_PROGRESS.md).
