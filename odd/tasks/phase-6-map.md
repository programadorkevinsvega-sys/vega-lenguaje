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
- T2 — Implement Map runtime and direct C lowering from verified Resource SSA, including recursive ownership and destruction; route: inline; status: in_progress; current tested instances: Map[Int, Int] and Map[String, Int]; commit: 734d347.
- T3 — Implement native ASM Map lowering from the same verified semantics and add differential execution coverage; route: inline; status: in_progress; current tested instance: Map[Int, Int]; commit: 8ac97d8.
- T4 — Update directly related implementation-status documentation and run the required Map verification corpus; route: inline; status: in_progress; commit: 8ac97d8.
- T5 — Extend C Map key/value support to owned, nested, and generic instances with recursive Drop coverage; route: inline; status: pending; commit: TBD.
- T6 — Extend native ASM Map support to `keys`/`values` and additional verified key/value instances without fallback; route: inline; status: pending; commit: TBD.
- T7 — Complete Map-only certification, document remaining unsupported combinations, and run required quality gates; route: inline; status: pending; commit: TBD.

Risk: item 2 — Map changes affect ownership, dynamic allocation, aliasing, and exactly-once destruction in Resource SSA and both backends.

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
