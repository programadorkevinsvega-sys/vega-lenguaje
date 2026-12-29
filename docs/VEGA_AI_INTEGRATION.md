# Ecosistema de integración de IA de Vega

> **Decisión arquitectónica aprobada; implementación futura.** Los servicios locales del compilador son la fuente canónica. CLI, LSP y MCP son adaptadores neutrales al proveedor, no semánticas ni frontends adicionales.

## Alcance y autoridad

Esta ampliación conecta la interfaz DX/AX con editores y agentes. Los contratos de diagnósticos, capacidades, JSON, privacidad y consultas permanecen en [INTERFAZ_AGENTES_IA.md](INTERFAZ_AGENTES_IA.md), [DIAGNOSTICOS_Y_EXPLICACIONES.md](DIAGNOSTICOS_Y_EXPLICACIONES.md) y [EXPERIENCIA_DESARROLLADOR_AGENTES.md](EXPERIENCIA_DESARROLLADOR_AGENTES.md). Este documento fija sus adaptadores LSP/MCP y su relación con Formal Verification.

La decisión de internacionalización humana está en [MISION_I18N_NATIVA_COMPLETA.md](MISION_I18N_NATIVA_COMPLETA.md) y se integra en las fases DX/AX de [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md). LSP puede presentar texto localizado al programador, mientras MCP, agent-context, descripciones de herramientas, parámetros y respuestas estructuradas permanecen en inglés. Esta separación no altera el protocolo, los códigos, los spans ni los nombres de campos.

La cadena es: compilador y metadata canónica → servicios locales versionados → CLI, LSP y MCP. Las consultas se derivan de símbolos, firmas, contratos, diagnósticos, capacidades y artefactos reales de la compilación. El adaptador no inventa una capacidad ausente ni vuelve a analizar ownership de forma independiente.

Los agentes pueden proponer código, pruebas, lemas y certificados. El compilador ejecuta sus gates normales y el núcleo formal decide si un certificado es válido. Una respuesta plausible del modelo, un `build` exitoso, una prueba unitaria o una llamada MCP no constituye demostración matemática.

## Servicios previstos

Los servicios se exponen por contratos JSON versionados y límites explícitos: `project.inspect`, `project.structure`, `project.dependencies`, `language.capabilities`, `language.symbols`, `language.signatures`, `language.contracts`, `docs.search/read/explain`, `diagnostics.check/explain/suggest_fixes`, `compiler.check/build`, `tests.run/results` y `proofs.obligations/propose/check/status`. Estos identificadores son nombres de diseño; ninguno se considera CLI/API disponible hasta implementarse y probarse.

### LSP

LSP es un adaptador sobre los servicios canónicos para diagnósticos, completion, hover, definición/referencias, rename seguro, tipos inferidos, signature help, módulos, documentación, formato y code actions que tengan una corrección demostrablemente segura. El server negocia la versión del protocolo y anuncia solo las capacidades implementadas. Las visualizaciones de CFG, Verified IR, Resource SSA, préstamos, Drop y certificados se habilitan únicamente cuando el compilador pueda proporcionar esa representación real.

VS Code, Zed, Neovim, Emacs y otros clientes son integraciones posibles; ninguno es requisito del lenguaje. Los documentos editados se protegen mediante versiones/rangos del protocolo para impedir que un code action se aplique sobre una versión obsoleta.

### MCP

Vega MCP Server será opcional y local-first. Publica herramientas de proyecto, lenguaje, documentación, compilación, tests y estado formal como adaptadores de los mismos servicios. MCP no es dependencia del CLI ni del compilador. Primero se diseñan consultas de solo lectura; build, ejecución, edición, dependencias y cambios destructivos requieren permisos visibles y autorización de la configuración cliente/usuario. El servidor limita workspace, parámetros, tamaño, tiempo, cancelación y logging; excluye secretos y no interpreta instrucciones del agente como comandos shell.

Un transporte remoto exige una especificación separada de identidad, autenticación y límites. FFI in-process no se convierte por ello en sandbox.

## Versionado y confianza

Cada request/response declara schema major, versión de compilador/lenguaje, target y backend cuando aplican, snapshot/commit consultado, límites/paginación y estado de evidencia. Cambios incompatibles incrementan major. Los resultados formales identifican obligación, certificado, versión de semántica, kernel y estado comprobado. Ausencia de certificado se reporta como no demostrado.

## Lenguaje de implementación y migración

Los servicios locales, LSP y MCP se implementan inicialmente como tooling host en Rust. Self-hosting del compilador no obliga a migrarlos a Vega: pueden permanecer en Rust. La migración de herramientas es selectiva y requiere equivalencia/gates según [IMPLEMENTATION_LANGUAGE_POLICY.md](IMPLEMENTATION_LANGUAGE_POLICY.md). MCP sigue siendo un adaptador opcional y neutral al proveedor.

## Estado y aceptación

| Capacidad | Estado al documentar | Aceptación futura |
|---|---|---|
| CLI/JSON y registro de capacidades DX/AX | Diseñados; no se afirman disponibles | Servicios locales con schema, consultas deterministas y tests de contrato según [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md). |
| LSP | Planificado como AX3 | Interoperabilidad con clientes; diagnósticos/tipos/capacidades coinciden con el core; edits versionados y pruebas de cancelación. |
| MCP | Adaptador opcional planificado como AX4 | Protocolo fijado; scopes/permissions probados; queries coinciden con el core; sin dependencia de proveedor/modelo. |
| Consultas de pruebas/formal | Diseñadas, sin kernel VFV integrado | Solo devolver estado observado; certificados pasan el kernel fijado en [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md). |

El gate P0 permanece el de [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md) y [ROADMAP_AI_PARALLEL_BOOTSTRAP.md](ROADMAP_AI_PARALLEL_BOOTSTRAP.md). La misión original completa está en [MISION_AI_PARALLEL_BOOTSTRAP_COMPLETA.md](MISION_AI_PARALLEL_BOOTSTRAP_COMPLETA.md).
