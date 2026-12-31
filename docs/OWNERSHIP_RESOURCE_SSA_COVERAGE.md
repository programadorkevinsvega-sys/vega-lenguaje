# Matriz de conservación: ownership y Resource SSA

Esta matriz conserva la intención de los 17 casos que antes ejercitaban
ownership mediante la IR escalar. Los tests nuevos usan la representación
canónica disponible para cada propiedad; el término "equivalente" se refiere a
la garantía observable, no a conservar la antigua estructura de prueba.

`cargo test --all-targets` ejecutó 445 tests: 445 pasaron y ninguno falló en la
validación de esta revisión.
Las filas indican el test actualmente ejecutado y la entrada/representación
real. Cuando un test negativo no expone la etapa precisa que devuelve el error,
la matriz lo señala en vez de atribuirle cobertura de una etapa posterior.

## Correspondencia de los 17 casos originales

| Caso original | Test actual y propiedad preservada | Entrada y representación comprobada | Fallo que detecta / resultado |
| --- | --- | --- | --- |
| `verifies_frontend_drop_layouts_with_the_explicit_aarch64_profile` | `verifies_frontend_drop_layouts_with_the_explicit_aarch64_profile`: layout de parámetros propietarios bajo AArch64 AAPCS64. | `FrontendModule` construido en el test; verificador frontend con perfil AArch64 explícito. No parte de fuente Vega. | Rechazar layouts incompatibles con el perfil; pasa en la suite. |
| `accepts_typed_scalar_return` | `accepts_typed_scalar_return`: retorno escalar tipado válido. | `ScalarLowLevelModule` construido directamente; verificador Scalar SSA. | Rechazar un retorno escalar bien tipado; pasa. |
| `rejects_result_type_forgery` | `rejects_result_type_forgery`: el tipo declarado del resultado debe coincidir con el valor retornado. | `ScalarLowLevelModule` construido directamente. | Detecta resultado con tipo falsificado; pasa. |
| `rejects_non_dominating_value` | `rejects_non_dominating_value`: el uso requiere una definición dominante. | `ScalarLowLevelModule` construido directamente con ramas. | Detecta uso de un `ValueId` no definido en el bloque de retorno; pasa. |
| `requires_owned_parameters_to_be_destroyed` | `source_pipeline_models_exact_drop_and_rejects_duplicate_or_missing_drop` y `source_pipeline_requires_cleanup_on_early_return_paths`: un parámetro propietario se destruye en cada salida y exactamente una vez. | Fuente Vega; `verified_resources` ejecuta lexer, parser, typeck, ownership checker, lowering, verificadores frontend, OwnerModel, Resource SSA y Resource Low-Level. Después se muta el OwnerModel canónico para probar la falta de Drop. | Detecta Drop ausente, duplicado y cleanup ausente en retorno temprano; pasa. |
| `accepts_move_store_and_exactly_one_drop` | `source_pipeline_preserves_transfers_between_functions` y `source_pipeline_models_exact_drop_and_rejects_duplicate_or_missing_drop`: transferencia de un propietario entre bindings/llamadas, seguida de destrucción única. | Fuente Vega; comprobación de `TransferCall`, `Return`, `MoveOwner` y OwnerModel desde Resource SSA verificada. | Detecta pérdida de la transferencia o del Drop; pasa. |
| `rejects_double_drop` | `source_pipeline_models_exact_drop_and_rejects_duplicate_or_missing_drop`: el test duplica el Drop derivado de un programa fuente y vuelve a ejecutar el verificador Resource SSA. | Fuente Vega más mutación negativa de OwnerModel; verificador `resource_ir::verify`. | Detecta la segunda destrucción; pasa. |
| `rejects_mutation_while_shared_borrow_is_active` | `source_pipeline_rejects_mutation_while_shared_loan_is_active`: una mutación no puede preceder al último uso de una vista compartida. | Fuente Vega; el helper recorre lexer/parser/typeck/checker/lowering/verificación y el test exige un diagnóstico que menciona el préstamo. El helper no reporta una etiqueta de etapa para el error. | Detecta conflicto entre préstamo compartido activo y mutación; pasa. |
| `rejects_borrow_sets_that_differ_at_a_join` | `source_pipeline_rejects_borrow_conflicts_across_branches_and_loops` y `source_pipeline_tracks_shared_loan_until_last_use_then_allows_mutation`: se conserva el préstamo de los orígenes posibles tras una rama; mutar un origen mientras la vista sigue viva se rechaza, y la mutación después del último uso se acepta. | Programas Vega; la ruta positiva verifica eventos de Ownership CFG (`BorrowShared`, `EndBorrow`) y `EndResourceBorrow`; la ruta negativa exige un error de préstamo. No afirma que el nuevo OwnerModel use el antiguo diagnóstico interno de igualdad de conjuntos. | Detecta que una unión pierda un préstamo todavía vivo; pasa. |
| `rejects_maybe_moved_owner_after_branch` | `source_pipeline_rejects_moves_aliases_and_use_after_move`: incluye el fixture `movimiento_condicional.lang` y exige el diagnóstico `pudo haberse movido`. | Fuente Vega y fixture negativo; se rechaza en la primera etapa del pipeline que detecta el estado condicional. El test no atribuye la falla a Resource SSA. | Detecta uso/destrucción cuando una rama movió el propietario; pasa. |
| `rejects_reference_use_after_end_borrow` | `source_generated_cfg_rejects_early_borrow_end`: parte de una fuente Vega válida, adelanta el `EndBorrow` generado por el Ownership CFG respecto de una lectura y exige que `verify_frontend` rechace el CFG alterado. | Fuente Vega seguida de mutación negativa del Ownership CFG; el rechazo ocurre en el verificador frontend, antes de OwnerModel/Resource SSA. | Detecta que una vista se use después del fin registrado de su préstamo o que el CFG alterado no corresponda al frontend; pasa. |
| `rejects_duplicate_mutable_aliases_at_call_site` | `source_pipeline_rejects_moves_aliases_and_use_after_move`: incluye `alias_mutable.lang` y exige el diagnóstico de que el argumento aparece varias veces en la misma llamada con modo `mut`/`own`. | Fuente Vega y fixture negativo; el test exige el diagnóstico de alias y no solo un `Err` genérico. | Detecta alias mutable duplicado en una llamada; pasa. |
| `requires_cleanup_before_unreachable_terminator` | `source_pipeline_executes_verified_drop_before_unreachable_exactly_once` y `source_pipeline_rejects_live_owner_at_unreachable_when_drop_is_removed`. | Fuente Vega; el positivo sigue CFG y ejecuta el plan Drop verificado. El negativo quita el Drop del OwnerModel derivado y ejecuta `resource_ir::verify`. | El positivo destruye el propietario correcto exactamente una vez y termina sin slots vivos; el negativo rechaza el propietario vivo en `Unreachable`; ambos pasan. |
| `ownership_analysis_reaches_a_loop_fixed_point` | `source_pipeline_verifies_owner_state_across_loop_backedges`: el programa fuente válido atraviesa el pipeline completo; una mutación derivada añade `Read` en el header y `Move` antes de la arista de retorno. | Fuente Vega, Ownership CFG y OwnerModel canónico; el negativo vuelve a ejecutar `owner_model::verify_module`. | Detecta lectura del propietario tras moverlo en una iteración previa. La unión `Valid`/`InTransit` ahora produce `MaybeValid`, no restaura silenciosamente `Valid`; pasa. |
| `requires_explicit_integer_overflow_policy` | `requires_explicit_integer_overflow_policy`: una operación entera debe declarar su política de overflow. | `ScalarLowLevelModule` construido directamente; no es una prueba de ownership ni parte de un programa Vega. | Detecta operación sin política explícita; pasa. |
| `rejects_unknown_call_contract` | `source_pipeline_rejects_unknown_external_calls`: fuente con llamada externa sin contrato verificado; la assertion exige `contrato` o `firma verificada` en el diagnóstico. | Fuente Vega; el helper ejecuta el pipeline común hasta su primera etapa de rechazo, sin exponer una etiqueta de etapa. | Detecta la llamada externa sin contrato; pasa. |
| `checks_own_call_consumes_the_owner` | `source_pipeline_preserves_transfers_between_functions`: el programa fuente mueve un `String` a una función `own`, devuelve otro desde `identity` y lo transfiere a `consume`. | Fuente Vega; se comprueban `TransferCall`, `Return`, `MoveOwner` y los verificadores de OwnerModel/Resource SSA/Resource Low-Level. | Detecta que la transferencia `own` no llegue a la representación canónica o deje de verificarse; pasa. |

Los casos de Scalar SSA y el test AArch64 construyen sus representaciones
directamente y se identifican como tales. Los negativos de fuente que usan
`lower_and_verify_source` solo afirman la etapa que el test observa; no se
presentan como pruebas de una representación que no alcanzaron.

## Regresiones adicionales

| Test | Entrada y representación | Propiedad comprobada / resultado |
| --- | --- | --- |
| `backend_factory_derives_all_views_from_one_frontend_input` | Una fuente Vega; `lower_for_backend` produce el `LoweredFrontendModule` exigido por `VerifiedBackendModule::lower_and_verify`, que deriva las vistas Scalar/Resource. | La fuente y sus hechos tipados/de ownership se cotejan antes del bundle; Resource SSA y Resource Low-Level siguen verificándose como pareja. Pasa. |
| `resource_verifier_rejects_low_level_from_another_frontend_compilation` | Dos programas Vega; Resource SSA de una compilación y Resource Low-Level de otra. | La verificación detecta procedencia incompatible. Pasa. |
| `backend_bundle_does_not_retain_the_frontend_snapshot` | Fuente Vega con layout propietario; bundle autocontenido. | Comprueba metadata/layout y planes Drop, y emite C y ASM sin snapshot frontend. Pasa. |
| `resource_low_level_verification_does_not_relower_the_frontend` y `verifier_rejects_resource_ssa_with_unmatched_low_level` | Resource SSA/Low-Level verificados o deliberadamente incompatibles. | Verifica sin frontend y rechaza una pareja no correspondiente; pasa. |
| `source_pipeline_derives_result_payload_identity_from_the_active_parent` | Fixture Vega de `Result`/`?`; Resource SSA y OwnerModel derivados; negativo con origen padre inexistente. | Conserva identidad de payload y rechaza padre ausente; pasa. |
| `owner_lookup_rejects_two_active_parent_candidates` | Estado OwnerModel construido para la invariante estructural. | Rechaza dos padres propietarios activos sin elegir por orden de ID; pasa. |
| `projection_id_reuse_rejects_a_different_payload_type` | Registro tipado de OwnerModel. | Rechaza reutilización de ID de proyección con tipo distinto; pasa. |
| `unwrap_try_rejects_an_unmaterialized_result_parent` y `unwrap_try_preserves_payload_identity_and_drop_destroys_it` | OwnerModel estructural. | Rechaza `UnwrapTry` sin padre activo y comprueba que el payload conserva identidad y se destruye al hacer Drop; pasan. |
| `source_pipeline_preserves_partial_field_moves_and_reinitialization` | Fixture positivo Vega; Ownership CFG y OwnerModel derivados. | Comprueba movimiento proyectado y `StoreField` tras reinicialización; pasa. |

Reutilizar el builder canónico y ejecutar tests empíricos no constituye un
verificador independiente, una prueba formal de preservación frontend→IR ni
certificación integral de seguridad de memoria. La obligación formal y la
certificación del pipeline completo continúan siendo independientes.
