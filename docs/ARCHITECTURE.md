# Vega Architecture

This document describes the repository structure observed during the
architecture refactoring. It is an implementation map, not a claim that the
full target architecture has been completed. The normative compiler design
remains in [ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md), and the
verified IR contract remains in [IR_VEGA_V0.md](IR_VEGA_V0.md).

## Current crate boundary

The repository currently builds one Rust binary crate, `lenguaje`, from
`src/main.rs`. The compiler modules and CLI responsibilities are declared
through bounded modules under `src/`; they are not yet independent library
crates or a Cargo workspace. Refactoring should first
establish meaningful module boundaries; crate extraction requires separate
evidence of an independently useful API and controlled dependencies.

`main.rs` preserves the binary entry point and module declarations. Command-line
parsing, compilation orchestration, source analysis, and backend dispatch live
in bounded modules under `src/main/`. The source files still declared there under their existing logical names may
use explicit `#[path]` attributes to live in responsibility-based
directories. This preserves current `crate::module` references while files
are moved; it does not by itself establish a new semantic layer.

## Existing module responsibilities

| Area | Current modules and ownership |
|---|---|
| CLI and orchestration | `main.rs` preserves the binary entry point and module declarations; CLI options, special modes, source orchestration, and C/ASM/Rust dispatch are composed in bounded modules under `main/`. |
| Frontend | `ast.rs` re-exports program/declaration/statement/expression models from `ast/`; `lexer.rs` delegates tokens, scanning, and indentation to `lexer/`; `parser.rs` preserves the parser API and delegates declaration, signature, external, nominal-type, statement, pattern, and expression methods to same-scope implementations under `parser/`, with tests in `parser/tests.rs`. `typeck.rs` preserves its type/facts APIs and delegates unification, facts, FFI checks, declaration registration, statements, patterns, inference, calls, and tests to focused modules under `typeck/`; `checker.rs` preserves the ownership-checker API and now declares implementation, liveness, analysis-helper, and test modules under `checker/` instead of textual `include!` fragments. |
| Contracts and native toolchains | `contracts.rs` owns the registry API and delegates parsing/tests to `contracts/`; `ffi_manifest.rs` is the facade for the manifest model, operations, validation, and AST interface derivation, with bounded tests under `ffi_manifest/`; `rust_manifest.rs` preserves Rust-native manifest discovery/build APIs and delegates Cargo context, metadata, descriptors, fingerprints, sealed-manifest writing, build orchestration, and tests to `rust_manifest/`; `ffi_toolchain.rs`, `rust_toolchain.rs`. |
| Ownership and destruction | `ownership_cfg.rs` preserves the public CFG API and composes same-module FlowState, Builder, liveness, verification, transfer, and test fragments under `ownership_cfg/`; `owner_model.rs` preserves public owner identities/actions/models and composes models, lowering, verification, action, flow, and test fragments under `owner_model/`, with `owner_model/identity.rs` for dynamic identity allocation. `drop_glue.rs` is a declarations/re-exports facade: layout, plan, target-layout, and runtime models are owned by their model modules; layout calculation and an independent plan verifier are separate; ownership-path resolution/transfers, Drop execution, runtime integration, CFG harness, and C probe are separate modules. The verifier derives expected plan bodies by traversing verified layouts without calling the plan builder; plan construction and C/ASM input boundaries invoke it. Production children import sibling or domain types directly, not private imports from the facade. `multi_function_drop.rs` is a facade over real Rust modules for state/identities, frame execution, call resolution/transfers, unwind cleanup, place helpers, and focused tests under `multi_function_drop/`; child modules import their dependencies directly rather than borrowing imports from the facade. |
| IR and verification | `ir.rs` exposes scalar IR models; `ir/lowering.rs` owns lowering with separate statement/expression visitors. `monomorphize.rs` preserves the specialization API and delegates inference, substitution, runtime instances, and type identity helpers to `monomorphize/`. `ir_pipeline.rs` coordinates post-frontend runtime-instance attachment and verifies frontend and Resource representations at that integration point. `verified_ir.rs` preserves the frontend/scalar model and verifier APIs and composes bounded models, CFG, frontend, flow, instruction, call-expression, scalar lowering, and test fragments under `verified_ir/`; it does not depend on Resource IR. `resource_ir.rs` owns the Resource SSA and Resource low-level models and delegates model, support utilities, lowering, verification, conversions, and tests to `resource_ir/`. `verified_backend.rs` owns bundle construction and the combined Resource SSA/low-level compatibility check (`verify_resource_bundle`) before backend emission. `ir_lowering.rs` preserves the AST-to-verified-frontend facade; `ir_lowering/` separates module construction, function preparation/lowering, declarations, locals, type/ownership facts, layouts, external metadata, borrow contracts, expression origins, and expression/statement lowering. Production uses `lower_for_backend` to relate each lowered function to its source and checked facts before yielding a private-field `LoweredFrontendModule`; the internal lowering still constructs `FrontendModule`. Resource SSA, runtime coordination, Drop planning, and backend emission remain distinct stages. |
| C backend | `backends/c/scalar.rs` (formerly `codegen.rs`) is the compatibility facade for scalar SSA, Drop/FFI, expression, collection, method, statement, and test modules under `backends/c/scalar/`; its AST generator entry points are test-only. `backends/c/resource.rs` (formerly `resource_c_codegen.rs`) separates verified input validation, Resource instruction/function emission, type/layout handling, ownership/Drop, calls, expressions, terminators, collections, and runtime helpers under `backends/c/resource/`. The verified C bundle path separately validates Resource/layout/Drop inputs and assembles runtime plus final C output in `scalar/resource_module_validation.rs` and `scalar/resource_module_emission.rs`. |
| ASM backend | `backends/asm/scalar.rs` (formerly `asm_codegen.rs`) preserves the scalar facade and delegates API/dispatch, validation, final emission, function/frame generation, terminators, and tests to `backends/asm/scalar/`. `backends/asm/resource.rs` (formerly `asm_string_codegen.rs`) delegates input validation/module planning and bounded instruction, call, terminator, and function-emitter modules under `backends/asm/resource/`. Resource expression/value, String, binary-operation, Map read/mutation, List, collection-transfer, ownership-transfer, aggregate-construction, and Drop emission live in named function-emitter modules rather than numbered fragments. Its runtime generator in `resource/runtime.rs` composes fixed assembly fragments (`.s`) and parameterized List/Map templates (`.tmpl`) from `resource/runtime/templates/`; the source fragments retain their original ordering and are individually bounded. Capability-inventory classification and tests also live in child files. |
| Native Rust backend | `rust_codegen.rs` preserves the generation API and delegates validation, scope/type tracking, statement emission, expression/call emission, and Rust type/path helpers to focused modules under `rust_codegen/`; the separate Cargo/rustc route remains independent of C. |
| Developer/agent tooling | `dxax.rs` re-exports capability, diagnostic and symbol producers from focused children; `mcp_server.rs` remains separate. |
| Runtime | `runtime.rs` composes the legacy C runtime sections under `runtime/`; `runtime.h` is a compatibility umbrella over the ordered C runtime fragments under `runtime_c/`, which the scalar backend concatenates into generated programs. `runtime_semantics.rs` re-exports separate Rust dynamic-container, monomorphization, unwind, async-cancellation, and ABI-profile models. |
| Tests | Rust unit tests are currently mostly colocated in source modules; end-to-end and security checks live under `tests/`, especially `tests/seguridad/`. |

## Continuation boundaries

- `frontend_model.rs` owns shared frontend/CFG/identity models. Verified IR,
  Ownership CFG, Resource IR, and lowering consume those shared contracts rather
  than duplicating model definitions.
- `layout_contracts.rs` owns target-independent layout contracts and
  verification. Drop glue builds plans over those verified layouts and does not
  own the canonical layout model.
- ASM scalar and ASM Resource share ABI symbols through
  `backends/asm/abi.rs`; neither backend direction imports the other for ABI
  constants.
- `ir_pipeline.rs` is productive post-frontend coordination. It attaches
  monomorphized runtime instances and invokes verification; it is not a test
  harness.
- `multi_function_drop.rs` is a test harness behind `cfg(test)`. It exercises
  call-frame, unwind, and nested Drop behavior from the verified Drop modules.

These are observed ownership groupings by file and existing documentation.
`tests/architecture/test_module_boundaries.py` builds the Rust-AST-based
`architecture_boundaries` checker and validates the current module graph
against `tests/architecture/boundaries.json`, with production and test edges
kept separate. Using the manifest's root-layer labels, the checker rejects
cross-layer cycles and explicit forbidden dependencies, including
`verified-ir` → `resource-ir`. This is structural
dependency evidence, not proof of semantic independence or formal
certification. The current Fase I source census and its static dependency
candidates are recorded in
[ARCHITECTURE_REAL_MODULES_INVENTORY.md](ARCHITECTURE_REAL_MODULES_INVENTORY.md).

## Current source layout

```text
src/
├── ast.rs
├── ast/
│   ├── declarations.rs
│   ├── expressions.rs
│   ├── program.rs
│   └── statements.rs
├── backends/
│   ├── asm/
│   │   ├── scalar.rs
│   │   ├── scalar/
│   │   │   ├── emission.rs
│   │   │   ├── functions.rs
│   │   │   ├── function_output.rs
│   │   │   ├── frame_layout.rs
│   │   │   ├── terminators.rs
│   │   │   ├── validation.rs
│   │   │   ├── tests.rs
│   │   │   └── tests/
│   │   │       ├── dispatch.rs
│   │   │       ├── owner_parity.rs
│   │   │       ├── rejections.rs
│   │   │       ├── scalar_ssa.rs
│   │   │       ├── resource_maps.rs
│   │   │       └── specialized_maps.rs
│   │   ├── resource.rs
│   │   └── resource/
│   │       ├── capability_inventory.rs
│   │       ├── capability_inventory_tests.rs
│   │       ├── capability_inventory_tests/
│   │       │   ├── symbol_and_type.rs
│   │       │   ├── instruction_matrix.rs
│   │       │   ├── supported_cases.rs
│   │       │   └── unsupported_values.rs
│   │       ├── validation.rs
│   │       ├── module_plan.rs
│   │       ├── type_helpers.rs
│   │       ├── layout_helpers.rs
│   │       ├── resource_type_support.rs
│   │       ├── frame_support.rs
│   │       ├── module_emission.rs
│   │       ├── function_emitter/
│   │       │   ├── frame_setup_01.rs
│   │       │   ├── module_emission_01.rs
│   │       │   ├── allocation_collection_instructions.rs
│   │       │   ├── assignment_instructions.rs
│   │       │   ├── owner_instructions.rs
│   │       │   ├── call_*.rs
│   │       │   ├── terminator_*.rs
│   │       │   ├── ownership_*.rs
│   │       │   ├── collections_*.rs
│   │       │   └── expressions_*.rs
│   │       ├── runtime.rs
│       └── runtime/
│           └── templates/
│               ├── map_i64_*.s
│               ├── map_i64_projection_*.s
│               ├── string_runtime.s
│               └── List/Map template fragments
│   └── c/
│       ├── resource.rs
│       ├── resource/
│       │   ├── api.rs
│       │   ├── call_expression.rs
│       │   ├── direct_call.rs
│       │   ├── external_call.rs
│       │   ├── expression_dispatch.rs
│       │   ├── platform_calls.rs
│       │   ├── generated_drop_tests.rs
│       │   ├── shared_helpers.rs
│       │   ├── support_context.rs
│       │   ├── support_error.rs
│       │   ├── named_call_support.rs
│       │   ├── method_call_support.rs
│       │   ├── map_method_support.rs
│       │   ├── value_support.rs
│       │   ├── type_support.rs
│       │   ├── layout_declarations.rs
│       │   ├── layout_drop.rs
│       │   ├── specialized_layouts.rs
│       │   ├── specialized_resource_layouts.rs
│       │   ├── emit_resources.rs
│       │   ├── validate_resource_metadata.rs
│       │   ├── terminator_support.rs
│       │   ├── instruction_support.rs
│       │   ├── owner_construction.rs
│       │   ├── pattern_assignment.rs
│       │   ├── owner_reads.rs
│       │   ├── owner_moves.rs
│       │   ├── owner_drop_assign.rs
│       │   ├── allocation_instructions.rs
│       │   ├── instruction_emitter.rs
│       │   ├── function_emitter_new.rs
│       │   ├── function_emit.rs
│       │   ├── ownership_runtime.rs
│       │   ├── runtime_helpers.rs
│       │   ├── list and Map operation modules
│       │   ├── Option/Result operation modules
│       │   ├── value_access.rs
│       │   ├── field/local/binary/index expression modules
│       │   ├── value_expressions.rs
│       │   ├── method_call.rs
│       │   ├── match_terminator.rs
│       │   ├── option_i64_match.rs
│       │   └── ForNext/Try/Propagate/Return terminator modules
│       ├── scalar.rs
│       └── scalar/
│           ├── api.rs
│           ├── model.rs
│           ├── program_run.rs
│           ├── scalar_ssa.rs
│           ├── verified_scalar_functions.rs
│           ├── verified_scalar_instruction.rs
│           ├── type/layout/Drop/FFI modules
│           ├── expression/method/collection modules
│           └── tests/
├── dxax/
│   ├── diagnostics.rs
│   └── symbols.rs
├── ir/
│   └── lowering/
│       ├── expressions.rs
│       ├── statements.rs
│       └── tests.rs
├── owner_model/
│   └── identity.rs
├── drop_glue/
│   ├── layout_model.rs
│   ├── layout_compute_helpers.rs
│   ├── layout_map_compute.rs
│   ├── layout_named_compute.rs
│   ├── layout_queries.rs
│   ├── layout_support.rs
│   ├── layout_type_compute.rs
│   ├── layout_verifier.rs
│   ├── plan_build.rs
│   ├── plan_builder.rs
│   ├── plan_model.rs
│   ├── plan_verifier.rs
│   ├── path_place.rs
│   ├── path_transfers.rs
│   ├── drop_execution.rs
│   ├── runtime_api.rs
│   ├── runtime_model.rs
│   ├── target_layout_model.rs
│   ├── verified_path.rs
│   ├── c_probe.rs
│   ├── tests.rs
│   └── tests/
│       └── cases_*.rs
├── runtime_semantics/
│   ├── async_lifecycle.rs
│   ├── dynamic_container.rs
│   ├── monomorphization.rs
│   ├── target_abi.rs
│   ├── unwind.rs
│   └── tests.rs
├── runtime.rs
├── runtime/
│   ├── core.h
│   ├── filesystem.h
│   ├── network.h
│   ├── http_request.h
│   └── http_response.h
├── monomorphize.rs
├── monomorphize/
│   ├── inference.rs
│   ├── runtime_instances.rs
│   ├── specialization.rs
│   ├── substitution.rs
│   ├── tests.rs
│   └── type_helpers.rs
├── ffi_manifest.rs
├── ffi_manifest/
│   ├── interface.rs
│   ├── interface_types.rs
│   ├── interface_validation.rs
│   ├── manifest_validation.rs
│   ├── model.rs
│   ├── operations.rs
│   ├── tests.rs
│   └── tests/
├── verified_backend/
│   └── tests.rs
├── verified_ir/
│   ├── tests.rs
│   └── tests/
│       └── cases_*.rs
├── [frontend, semantic, IR, ownership, tooling, runtime and FFI modules]
├── contracts.rs
├── contracts/
│   ├── parser.rs
│   └── tests.rs
├── lexer.rs
├── lexer/
│   ├── indentation.rs
│   ├── scanner.rs
│   ├── tests.rs
│   └── token.rs
├── parser.rs
├── parser/
│   ├── expressions.rs
│   ├── extern_items.rs
│   ├── items.rs
│   ├── nominal_types.rs
│   ├── patterns.rs
│   ├── signatures.rs
│   ├── statements.rs
│   └── tests.rs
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

Physical line counts below were measured on the `main` baseline commit
`cb1c8019a713a5f7cd3d67c972711f07e252c9ab` (`2026-12-29T03:40:31-05:00`)
before this refactor branch. The 300-line requirement applies to logical code
lines; physical counts are reported separately by the mandatory test.

| Baseline file | Lines | Follow-up |
|---|---:|---|
| `resource_c_codegen.rs` | 9,005 | Separate concrete C resource-emission responsibilities while preserving dispatch and outputs. |
| `asm_string_codegen.rs` | 8,900 | Initial runtime and test extractions are underway; split the remaining emitter by cohesive responsibilities. |
| `codegen.rs` | 6,264 | Initial scalar C emission split is complete; review coupling and continue extracting only where a concrete responsibility remains. |
| `verified_ir.rs` | 5,014 | Completed: preserved models, independent verifier, and scalar lowering APIs while composing bounded fragments under `verified_ir/`. The root facade is 37 physical/logical lines; all 18 verified-IR focalized tests pass. |
| `drop_glue.rs` | 4,964 | Completed 5.7: facade contains only module declarations/re-exports; models, layout computation/verification, plan construction/verification, transfers, execution, runtime API/model, and harness are separated. An independent traversal verifies plan bodies against layouts at construction and C/ASM input boundaries. |
| `owner_model.rs` | 3,718 | Completed: preserved public owner identities/actions/models and split model definitions, lowering, verification, flow, Event/Operation lowering, and test fragments under `owner_model/`. The current facade is 205 physical / 205 logical in the latest observed split; all 19 owner-model tests pass. |
| `ownership_cfg.rs` | 3,700 | Completed: the thin facade preserves the public CFG/lowering/verifier APIs; `ownership_cfg::model` exposes fundamental types separately, while Builder, flow state, expression/instruction lowering, liveness, edge cleanup, transfer, successor resolution, verification, and tests are split into responsibility modules. `PlaceState` is independent of its join operation; all 23 ownership CFG tests pass. |
| `ir_lowering.rs` | 3,084 | Completed: the facade produces `FrontendModule`; `ir_lowering/` separates module construction, function preparation/lowering, declarations, locals, semantic facts, layouts, external metadata, borrow contracts, expression origins, and expression/statement lowering. Post-lowering runtime-instance orchestration lives in `ir_pipeline.rs`. |
| `typeck.rs` | 2,708 | Preserve type facts and diagnostic behavior. |
| `checker.rs` | 2,676 | Completed: declares implementation, liveness, analysis-helper, and test modules under `checker/` instead of textual `include!` fragments; preserves the ownership API and both verification barriers. The current facade is within the 300-logical-line limit, and all 61 checker tests pass. |

This architecture map does not carry evolving source-scan totals. The dated
current result, including commit, measurement time, and logical/physical
maxima, is maintained in
[REFACTORING_ARCHITECTURE_PROGRESS.md](REFACTORING_ARCHITECTURE_PROGRESS.md).
The checker reports both logical and physical counts. No source or test
directory is excluded; explicit non-source classifications and
temporary-output/cache exclusions are documented next to the test
implementation.

The complete current milestone status and remaining migration queue are
maintained in [REFACTORING_ARCHITECTURE_PROGRESS.md](REFACTORING_ARCHITECTURE_PROGRESS.md).
