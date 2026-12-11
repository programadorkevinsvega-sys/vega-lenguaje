# Regresiones minimizadas del fuzzing

Cada divergencia o crash del fuzzing diferencial se reduce primero con el
predicado original y se guarda como un par `.lang` + `.json` en este directorio.
El JSON conserva el modo de compilación y el resultado esperado; el SHA-256 corto
vincula los metadatos al contenido exacto.

`regression_replay.py` reproduce todos los pares versionados y forma parte del
gate obligatorio. Los archivos descubiertos durante CI también se archivan como
artefactos del workflow para que puedan revisarse y promoverse a este directorio.

Protocolo de promoción:
1. descargar el artefacto de regresiones del run fallido;
2. revisar el programa y confirmar que el reducer conservó el mismo fallo;
3. copiar juntos el `.lang` y su `.json` a este directorio;
4. corregir el defecto del compilador sin alterar el caso ni debilitar el oráculo;
5. comprobar que `regression_replay.py` pasa con el arreglo;
6. conservar ambos archivos en el PR como regresión permanente.

No se versionan automáticamente casos no revisados: los artefactos son evidencia
para revisión, no una aceptación automática de código generado.
