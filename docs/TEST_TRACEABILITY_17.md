# Matriz de trazabilidad de 17 pruebas originales

| Prueba padre `1f87fbb` | Ubicación padre | Cobertura actual equivalente | Estado |
|---|---|---|---|
| `accepts_move_store_and_exactly_one_drop` | `src/verified_ir/tests/cases_01.rs` | Drop transferido y limpieza en módulos Ownership/Resource SSA | Equivalente modularizado |
| `backend_module_verifies_when_frontend_snapshot_is_absent` | `src/verified_backend/tests.rs` | `backend_bundle_does_not_retain_the_frontend_snapshot` y pruebas `verified_backend` | Equivalente |
| `checks_own_call_consumes_the_owner` | `src/verified_ir/tests/cases_03.rs` | `own_call_runs_callee_and_drops_transferred_owner_once` | Equivalente |
| `instruction_inventory_rejects_scalar_variants_outside_resource_dispatch` | ASM capability inventory | Pruebas de inventario ASM y dispatch Resource | Equivalente |
| `ownership_analysis_reaches_a_loop_fixed_point` | `src/verified_ir/tests/cases_03.rs` | Pruebas CFG de bucles y punto fijo en Ownership CFG/Checker | Equivalente |
| `projection_definitions_require_parent_binding_and_deterministic_indices` | `src/owner_model/tests_cases_1.rs` | Tests OwnerModel de proyecciones y CFG de proyectos | Equivalente |
| `rejects_borrow_sets_that_differ_at_a_join` | `src/verified_ir/tests/cases_02.rs` | Pruebas CFG de join/loan sets | Equivalente |
| `rejects_double_drop` | `src/verified_ir/tests/cases_01.rs` | `drop_is_conditional_for_moved_places_but_rejects_double_drop` | Equivalente |
| `rejects_duplicate_mutable_aliases_at_call_site` | `src/verified_ir/tests/cases_03.rs` | Pruebas de exclusividad de aliases en Ownership CFG/Checker | Equivalente |
| `rejects_maybe_moved_owner_after_branch` | `src/verified_ir/tests/cases_02.rs` | Pruebas partial-move/checker de ramas | Equivalente |
| `rejects_mutation_while_shared_borrow_is_active` | `src/verified_ir/tests/cases_02.rs` | Pruebas CFG de préstamos compartidos | Equivalente |
| `rejects_reference_use_after_end_borrow` | `src/verified_ir/tests/cases_02.rs` | Pruebas CFG/last-use de préstamos | Equivalente |
| `rejects_unknown_call_contract` | `src/verified_ir/tests/cases_03.rs` | Pruebas de contratos externos y llamadas | Equivalente |
| `requires_cleanup_before_unreachable_terminator` | `src/verified_ir/tests/cases_03.rs` | Pruebas de terminadores Resource SSA/CFG | Equivalente |
| `requires_owned_parameters_to_be_destroyed` | `src/verified_ir/tests/cases_01.rs` | Pruebas Drop de parámetros y rutas Multi-function | Equivalente |
| `resource_ssa_c_emitter_rejects_valid_ir_from_another_frontend` | `src/ir_lowering/tests_cases_2.rs` | Pruebas VerifiedBackend/Resource C de bundle desacoplado | Equivalente |
| `verifier_rejects_a_resource_module_detached_from_its_verified_bundle` | `src/verified_backend/tests.rs` | `backend_bundle_does_not_retain_the_frontend_snapshot` y verificadores bundle | Equivalente |
