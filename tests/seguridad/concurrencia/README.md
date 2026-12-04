# Concurrencia y ThreadSanitizer

El runtime Vega actual declara explícitamente que la red es bloqueante y monohilo. El lenguaje aún no ofrece una API de hilos/Shared/Mutex implementada y comprobada de extremo a extremo.

Mientras esa funcionalidad no exista, el CI ejecuta dos controles C bajo ThreadSanitizer:

- `tsan.c`: varios hilos modifican un contador protegido por mutex; debe terminar sin reporte.
- `tsan_race.c`: carrera intencional sin sincronización; TSan debe detectarla y terminar con el código configurado.

Esto valida el funcionamiento del detector y el toolchain del runner. **No demuestra que los programas Vega sean libres de data races.**

Antes de habilitar hilos en Vega será obligatorio:
1. Definir semántica formal de `Send`, `Shared`, `Weak`, `Mutex` y transferencia de ownership entre hilos.
2. Añadir pruebas Vega positivas y negativas de envío, aliasing, exclusión mutua y acceso concurrente.
3. Compilar y ejecutar todos los programas Vega concurrentes bajo TSan.
4. Añadir pruebas negativas que provoquen races intencionales y verificar que el checker las rechace cuando la regla sea estática.
5. Mantener ambos tests TSan de runtime C y hacer fallar CI si TSan no está disponible, no detecta la carrera intencional o reporta una carrera en el escenario sincronizado.

No se marca la seguridad de concurrencia de Vega como cubierta hasta completar esos puntos.
