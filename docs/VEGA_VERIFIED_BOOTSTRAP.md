# Verified Bootstrap de Vega

> **Decisión arquitectónica comprometida; ninguna etapa se declara implementada aquí.** El objetivo es reducir y justificar la confianza en el comprobador formal y en las herramientas que construyen Vega, sin una cadena circular.

## Alcance y dependencia

Verified Bootstrap comprende el núcleo formal, el elaborador/generador de obligaciones, compilador, bibliotecas de pruebas, build tools, runtime y artefactos relevantes. La referencia actual para el kernel inicial es Lean 4 bajo versión/configuración fijadas y con política explícita de axiomas, según [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md). Esta elección no demuestra por sí sola la corrección del kernel ni de su implementación; esos componentes permanecen en el registro de confianza.

El bootstrap extiende la misma semántica y Verified IR/Resource SSA. No reemplaza Rust con Vega ni altera el compilador actual. Self-hosting solo se considera tras cumplir las pruebas de equivalencia, reconstrucción y preservación establecidas aquí y en la arquitectura del compilador.

## Lenguajes de implementación y límites de migración

El tooling host de bootstrap, manifiestos, orquestación y servicios auxiliares se implementa inicialmente en Rust cuando corresponda. El kernel formal inicial permanece en Lean 4 fijado; no se reemplaza por uniformidad ni solo para lograr self-hosting. El compilador puede migrarse progresivamente a Vega después de self-hosting, pero LSP/MCP, toolchains, drivers, ensambladores, linkers y otros host tools pueden permanecer en Rust u otra tecnología adecuada. Cada migración requiere equivalencia y una cadena de reconstrucción independiente. Véase [IMPLEMENTATION_LANGUAGE_POLICY.md](IMPLEMENTATION_LANGUAGE_POLICY.md).

## Escalera propuesta

| Etapa | Entrega | Evidencia para avanzar |
|---|---|---|
| B0 — raíz inicial | Kernel/versiones, política de axiomas, checker y toolchain identificados; bundle raíz auditable. | Certificados positivos/negativos reproducibles y dependencias transitivas registradas. |
| B1 — build inicial | Manifiesto de fuentes, dependencias, configuración, target, toolchain y artefactos con digest. | Procedencia verificable; nadie confunde hash/build exitoso con teorema. |
| B2 — comprobación cruzada | Verificación de certificados con kernel fijado y, cuando exista, comprobador independiente de la misma teoría. | Semántica/axiomas compatibles y discrepancias resueltas; los comprobadores independientes no se equiparan por nombre. |
| B3 — reconstrucción | Builds repetidos en entornos descritos, comparación binaria o explicación estructurada de diferencias. | Entradas completas y variaciones controladas; no hay caché no confiable necesaria para el resultado. |
| B4 — bootstrap formal | Teoremas de preservación del checker, transformaciones y etapas de construcción dentro de un modelo explícito. | Cada afirmación vinculada a código/versión y alcance, sin salto desde reproducibilidad a corrección. |
| B5 — self-hosting verificable | Migración incremental de componentes a Vega y reconstrucción desde raíz documentada. | Equivalencia y garantías al menos tan fuertes como implementación anterior, ciclos de confianza identificados y bootstrap independiente conservado. |

## Identidad, procedencia y reproducibilidad

Los manifiestos futuros registran digest criptográfico, revisión/commit, versión de semántica, dependencias transitivas y su origen, kernel/certificado/imports, flags/configuración, compilador, target/ABI/toolchain, entorno relevante y hashes de artefactos. Las claves de caché incluyen todas las entradas semánticamente relevantes; el modo de auditoría puede reconstruir sin reutilizar cache.

Un digest identifica bytes, no prueba que sean correctos. Provenance informa cómo se construyó algo; un build reproducible permite comparar salidas con entradas equivalentes; ninguno implica corrección matemática. SLSA/in-toto y prácticas de reproducible builds pueden orientar attestations/provenance, sin reemplazar VFV ni convertirse en semántica de Vega.

## Registro de confianza

El estado de cada componente usa los cinco niveles canónicos de VFV: formalmente demostrado, certificado externamente, validado por pruebas pero no demostrado, hipótesis confiada, pendiente. Debe registrar propietario/versión, evidencia, alcance, dependencias y excepción. Componentes iniciales explícitos: kernel, teoría/biblioteca formal, elaborador, checker de certificados, generador de obligaciones, frontend, IR, optimizaciones, backends, runtime/allocators, toolchains, assembler/linker, CPU/ISA, OS/loader y FFI. Este documento no afirma cero confianza.

## Aceptación

Pruebas futuras cubren bundle alterado, dependencia cambiada, certificado inválido, axioma prohibido, versión incompatible, cache contaminada, diferencias de rebuild, target equivocado y provenance incompleta. Las etapas formalmente declaradas necesitan teorema y certificado comprobado; las demás se etiquetan con su evidencia más limitada.

La implementación de VFV comienza según [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). Bootstrap-1 depende de un núcleo formal operacional y certificados versionados; B4/B5 dependen de las demostraciones de preservación pertinentes. Secuencia completa: [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md).

Como referencias de mecanismos de build, la definición de [reproducible builds](https://reproducible-builds.org/docs/definition/) describe reproducibilidad bajo entradas y entorno; [SLSA provenance](https://slsa.dev/spec/v1.1/provenance) describe datos sobre cómo se construye un artefacto. Vega puede usar mecanismos de identidad/procedencia compatibles cuando se implemente, pero ninguno de ellos prueba por sí solo la corrección matemática del compilador.
