# Concurrencia y ThreadSanitizer

El runtime Vega actual declara explícitamente que la red es bloqueante y monohilo. El lenguaje aún no ofrece una API de hilos/Shared/Mutex implementada y comprobada de extremo a extremo.

Mientras esa funcionalidad no exista, `tsan.c` prueba que el runner de CI puede compilar y ejecutar una carga concurrente C sincronizada bajo ThreadSanitizer. **No demuestra que los programas Vega sean libres de data races.**

Antes de habilitar hilos en Vega será obligatorio:
1. Definir semántica de `Send`, `Shared`, `Weak`, `Mutex` y transferencia de ownership entre hilos.
2. Añadir pruebas Vega positivas y negativas de envío, aliasing, exclusión mutua y acceso concurrente.
3. Compilar y ejecutar todos los programas Vega concurrentes bajo TSan.
4. Añadir pruebas negativas que provoquen races intencionales y verificar que el checker las rechace cuando la regla sea estática.
5. Mantener el test TSan de runtime C y hacer fallar CI si TSan no está disponible o reporta una race.

No se marca la seguridad de concurrencia como cubierta hasta completar esos puntos.
