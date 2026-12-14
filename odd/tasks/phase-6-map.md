Objective: Complete only `Map[K, V]` from Phase 6 through verified Resource SSA and native C/ASM backends.
Branch: `feature/phase-6-map`; delivery strategy: `ask-on-risk`; test runner: Cargo (`cargo test`).
Forecast: over 400 authored changed lines; keep code, tests, and directly related documentation together by work unit.

## Specs

### S1 — Map-only scope
User request: “ahora vamos con fase 6 de docs/tipos.md pero con solo map”.
Implement Map and only the auxiliary representations required by Map methods. Do not implement List, Set, SortedMap, SortedSet, or Deque as independent features.

### S2 — Map behavior
From `docs/tipos.md`, Phase 6:
> Map
> - Asignación dinámica.
> - Insertar, buscar, actualizar y eliminar.
> - Validación de claves.
> - contains_key, keys, values.
> - clear.
> - Identidad independiente de claves y valores.
> - Destrucción recursiva de entradas.

### S3 — Verified native backends
From `docs/tipos.md`:
> Ambos deberán tener runtime y generación nativa, sin reconstruir la semántica desde AST. Las colecciones ordenadas y no ordenadas deben conservar su contrato de orden, igualdad y hash en ambos backends.

Map's Resource SSA operations, key/value identities, owner transfers, and Drop behavior must be verified and consumed directly by C and ASM. No AST reconstruction, C-to-ASM translation, or fallback path is allowed.

### S4 — Hash and equality
From `docs/coleciones_estructuras.md`:
> Los mapas hash requieren contratos para Hash y Eq coherentes, semilla/aleatorización, colisiones, rehash y estabilidad de iteración. Los contenedores ordenados requieren un orden total consistente. No se permite que claves mutables cambien su hash/orden mientras están almacenadas, salvo una API que retire y reinserte de forma segura.

Apply the Hash/Eq requirements to Map only. A key type without a verified implementation remains explicitly rejected.

### S5 — Preserve unsupported cases
User instruction: “si algun tipo no es soportado me avisas no vas a eliminar nada ni a tapar ni ocultar nada”.
Keep unsupported Map key/value types and operations visible as explicit diagnostics. Do not delete existing tests or mask failures.

### S6 — Phase exit criteria
From `docs/tipos.md`:
> Criterio de salida: colecciones escalares, propietarias, anidadas y genéricas funcionan con destrucción comprobada de cada elemento.

Apply this criterion to the Map scope only. Do not claim the entire Phase 6 is closed while the other collection families remain unfinished.

## Tasks

- T1 — Extend Map Resource SSA operations and verifier for lookup, update, removal, clear, and distinct key/value identity; route: inline; status: done; commit: 734d347.
- T2 — Implement Map runtime and direct C lowering from verified Resource SSA, including recursive ownership and destruction; route: inline; status: done; tested recursive scalar, String, List, and Map instances; commit: dfa826f.
- T3 — Implement native ASM Map lowering from the same verified semantics and add differential execution coverage; route: inline; status: done; tested scalar, Bool, String, List, and nested Map instances; auxiliary List indexing remains limited to `List[Int]`; commit: eb0f09c.
- T4 — Update directly related implementation-status documentation and run the required Map verification corpus; route: inline; status: done; commits: dfa826f, eb0f09c.
- T5 — Extend C Map key/value support to owned, nested, and generic instances with recursive Drop coverage; route: delegated (parallel independent C/ASM units); status: done; preserve explicit Hash/Eq rejection for keys without verified contracts; commit: dfa826f.
- T6 — Extend native ASM Map support to `keys()`/`values()` and owner-aware Map instances without fallback; route: delegated (parallel independent C/ASM units); status: done; results preserve List order and retire generated element IDs exactly once in the tested cases; commit: eb0f09c.
- T7 — Complete Map-only certification, document remaining unsupported combinations, and run required quality gates; route: inline; status: partial; focused Map suites and Rust quality gates pass, but the complete Rust suite retains one pre-existing `Struct Record` failure; do not claim all of Phase 6 complete; commit: eb0f09c.

Risk: items 2 and 3 — Map changes affect ownership, dynamic allocation, aliasing, and exactly-once destruction; the shared Map template also serves the legacy AST test generator.

## Log

### L1 — Original request
“ahora vamos con fase 6 de docs/tipos.md pero con solo map”

### L2 — Scope confirmation
User selected “completo” for completing Map end-to-end with the minimum auxiliary support needed only by Map.

### L3 — Baseline and constraints
- Local base was `2235821` on `feature/phase-1-1-owner-model-completion`; created `feature/phase-6-map` from it. The pre-existing unstaged `.gitignore` edit is preserved.
- The public C backend rejects `Map[String, Int]` because its Resource SSA type is unsupported, explicitly without AST fallback. ASM also rejects the audit fixture.
- Resource SSA currently has Map allocation/literal insertion, insert/remove/clear mutation, and separate MapKey/MapValue IDs; get/contains/keys/values have no explicit Map instructions yet.
- Legacy AST codegen has a Map template, but its existence is not production Resource SSA support.
- At initial mapping, no Map implementation files had been changed; the T1 Resource SSA work is recorded below.

### L4 — Task transition
Started T1: Resource SSA Map operations and verifier. Implementation remains test-first; no source changes had been made yet.

### L5 — T1 results
- The initial regression failed because Resource SSA had no explicit Map read instruction. Added explicit Map reads for `get`, `contains_key`, `keys`, `values`, `len`, and `is_empty`; Map mutations now retain their call ValueId.
- The new test verifies that literal and mutation IDs distinguish MapKey from MapValue. A separate canonical-gate test rejects altered Map call/container metadata.
- A probe that also read `values[2]` stopped earlier in ownership checking with `no se puede mover un elemento por índice desconocido`; index syntax is not listed in the Phase 6 Map requirements and was not included in T1.
- Checks observed: `cargo test resource_ssa_models_map_accesses_and_mutations_explicitly -- --nocapture` passed; `cargo test canonical_gate_rejects_mismatched_map_calls_or_containers -- --nocapture` passed; `cargo test resource_ir:: -- --nocapture` passed (7 tests); `cargo test ir_lowering::tests:: -- --nocapture` passed (23 tests).

### L6 — Task transition
T1 is complete. Started T2: native C Map runtime/lowering directly from the canonical Resource SSA.

### L7 — C Map and ASM runtime progress
- The C backend currently implements `Map[Int, Int]` and `Map[String, Int]`; the three `resource_ssa_c_backend` tests pass, including `keys`, `values`, element-ID accounting, and owned String keys. T2 remains open because owned/nested/generic Map instances are not complete.
- T3 currently supports native Resource SSA `Map[Int, Int]`: allocation, insert/update, lookup, `contains_key`, `len`, `is_empty`, remove, clear, `own` transfer, and function return. `keys()`/`values()` and other Map type instances remain unsupported in ASM.
- The differential ASM test exposed that `Map.clear` retired a key ID using the Map record address rather than the live bucket address. Reloading the bucket pointer from its saved stack slot fixed the bug; the test now passes under ASan/UBSan and confirms C/ASM output equality and balanced dynamic IDs.
- Added a negative regression for `Map[String, Int]` in ASM. Its diagnostic now states that this backend currently accepts only `Map[Int, Int]`; it rejects rather than falling back to C.
- Checks observed: `cargo test emits_and_runs_map_operations_from_verified_resource_ssa -- --nocapture` passed; `cargo test rejects_map_string_keys_without_falling_back_to_c -- --nocapture` passed; `cargo test asm_codegen:: -- --nocapture` passed (6 tests); `cargo test resource_ssa_c_backend -- --nocapture` passed (3 tests).
- `docs/BACKENDS_C_ASM.md` now documents the exact C and ASM Map subsets and their remaining unsupported cases. The full Map roadmap remains open for other value/key types, nested/generic instances, ASM `keys`/`values`, and complete phase certification.

### L8 — Independent review and correction
- Independent review found that real Drop plans caused unsupported Map types to be rejected by an earlier generic guard before the new type-specific diagnostic. Moved that guard after frontend/Resource SSA type validation and changed the regression to build real Drop plans.
- The focused regression passed with real plans. A separate verifier recheck passed in a scratch copy; its CLI probe now exits 1 with `ASM solo admite Map[Int, Int], recibió ...`, while the baseline emitted only a generic Drop-glue error.
- Required Rust quality sequence passed after the correction: `cargo fmt --all`, `cargo fmt --all -- --check`, `cargo check --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo build --verbose`.
- `cargo test` ran 346 tests: 345 passed and `codegen::tests::runtime_retires_each_dynamic_list_and_map_element_id_once` failed because Resource SSA C rejects its `Struct Record` declaration. The identical focused test fails at baseline `2235821314c095caad950ae794078acd0fbcf7f7`; it is pre-existing and remains visible, not suppressed or removed.

### L9 — Local work-unit commit
- Committed the Resource SSA and C Map unit as `734d347` (`feat(map): lower verified Map operations to C`). It contains T1 and the currently supported C instances; T2 remains open for owned/nested/generic Map support.
- Committed the native ASM subset, its explicit unsupported-type regression, and backend status documentation as `8ac97d8` (`feat(map): add native ASM Map runtime`). T3 and T4 remain open.
- No remote operation was performed.

### L10 — User continuation
“vamos con `keys()` ni `values()`, y faltan tipos propietarios, anidados y genéricos.”

### L11 — Template compatibility and ownership coverage
- The shared Map template gained optional placeholders for Resource SSA C. The legacy AST test generator now substitutes both placeholders and retains its prior generic `values()` implementation; `cargo test mapas_funcionan_y_no_tienen_fugas -- --nocapture` passed.
- Extended `resource_ssa_c_backend_owns_nested_and_specialized_map_values` to exercise get/unwrap/remove/unwrap for `Map[Int, List[Int]]` and `Map[Int, Map[Int, String]]`. The focused test passed, including allocation and dynamic-ID accounting.
- Updated `docs/BACKENDS_C_ASM.md` to document only the tested concrete C instances and ASM `Map[Int, Int]` projections. Clarified that the root-String ASM limitation is route-specific; Map remains a separate limited route.
- Independent recheck confirmed the documentation clarification and inspected the added ownership test. `cargo test --offline los_mapas_generan_su_tabla_hash_y_se_liberan -- --nocapture` passed in isolated copies of both baseline `73fe1fa` and the candidate (one test each). This legacy test checks code-generation assertions but does not execute generated C.
- Required Rust quality sequence passed: `cargo fmt --all`, `cargo fmt --all -- --check`, `cargo check --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo build --verbose`. Full `cargo test` ran 350 tests: 349 passed; `codegen::tests::runtime_retires_each_dynamic_list_and_map_element_id_once` still fails because Resource SSA C rejects `Struct Record`, a baseline failure already recorded in L8.
- T5/T6 and final certification remain open. ASM still rejects owner-valued, nested, and other non-`Int` Map instances; the independent recheck did not run the new nested C test itself, which was run by the parent.

### L12 — Independent recheck and IR status
- The verifier confirmed the S5 documentation ambiguity is resolved and inspected the added nested-value test. Its isolated baseline/candidate run of `cargo test --offline los_mapas_generan_su_tabla_hash_y_se_liberan -- --nocapture` passed one test on each revision; that legacy test checks code-generation assertions but does not execute generated C.
- Updated `docs/IR_VEGA_V0.md` to reflect the actual verified C Map specializations and ASM `Map[Int, Int]` projection subset instead of saying C rejects Map.
- After review noted that the nested List payload was checked by length only, strengthened the test to assert `contains(2)` after `get` and `contains(3)` after `remove`. The parent reran `cargo test resource_ssa_c_backend_owns_nested_and_specialized_map_values -- --nocapture`; it passed with content, allocation, and dynamic-ID assertions.
- The final required Rust quality sequence passed after this test change. Full `cargo test` again ran 350 tests: 349 passed; the known baseline `Struct Record` rejection remained the sole failure.
- Next implementation gap remains ASM owner-valued/nested Map support. Keep unsupported combinations explicitly rejected until the native representation and owner/Drop paths are implemented and tested; do not claim T5/T6 or Phase 6 complete.

### L13 — User clarification
“por que asam y c no soporta todo si te dije que para soportar todo lo de map”

### L14 — C backend implementation handoff
- The C worker reports adding owned/nested Map values and owned `keys()`/`values()` List projections through the verified Resource SSA path, with recursive child destruction. It reports RED on unsupported projections and incompatible Drop pointers, then GREEN after fixes.
- Worker-reported checks: `cargo test resource_ssa_c_backend -- --nocapture` passed 5/5; targeted `rustfmt --check` passed. Parent spot-check and independent high-risk verification remain pending, so T5 is still in progress.
- ASM implementation and its runtime verification remain in progress; no phase-completion claim is made.

### L15 — ASM owner transfer and final Map verification
- Reproduced the nested ASM Map removal failure in `emits_owned_and_nested_map_specializations_from_resource_ssa`: the generated `remove` routine copied an owned Map into the `Option` result, then reused the insert-time move-clear snippet to zero the result buffer. Removed that invalid clear; the returned Map now retains its owner record and its nested String can be read and destroyed.
- Fixed scalar Map `get`/`remove` lowering to avoid requiring `OwnerId` for non-owning result values. Owner metadata remains required for owned `get` results, and `remove` transfers the stored record unchanged.
- Added executable coverage for `Map[Int, Bool]`, nested `Map[Int, Map[Int, String]]`, and removed-value reads/Drop. The ASM test compares output against C and runs generated binaries with ASan/UBSan and leak detection. ASM projection lists other than `List[Int]` can currently be obtained, sized, and destroyed, but not indexed; this remains explicitly documented.
- Updated `docs/BACKENDS_C_ASM.md` and `docs/IR_VEGA_V0.md` to reflect recursive Map specialization and the exact tested/unsupported boundaries.
- Checks observed: `cargo fmt --all -- --check`, `cargo check --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo build --verbose` passed. `cargo test asm_codegen:: -- --nocapture` passed 8/8; `cargo test resource_ssa_c_backend -- --nocapture` passed 5/5. Full `cargo test -- --nocapture` ran 350 tests: 349 passed; `codegen::tests::runtime_retires_each_dynamic_list_and_map_element_id_once` still fails because C Resource SSA rejects `Struct Record`, matching the previously observed baseline failure. No unrelated struct support or fallback was added.
- Independent verification found no significant Map blockers, confirmed both focused suites, and compared the existing scalar Map ASM regression at baseline `73fe1fa` and candidate with identical output and exit status. It did not rerun the full suite; the parent did.
- `git diff --check` now passes after removing only added blank lines at EOF in the Map runtime headers. Preserved the existing `.gitignore` changes and untracked `Cargo.lock`; no remote operation was performed.

### L16 — Local work-unit commits
- Committed the Resource SSA C Map unit as `dfa826f` and native ASM Map unit plus final backend status documentation as `eb0f09c`. The changes remain local; nothing was pushed.
- Map implementation tasks T2–T6 are complete for the documented recursive type grammar. T7 remains partial because full `cargo test` has the known out-of-scope `Struct Record` failure; ASM also explicitly limits indexing of projection Lists to `List[Int]`.
