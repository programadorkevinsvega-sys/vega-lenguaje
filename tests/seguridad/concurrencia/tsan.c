#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

enum { THREADS = 4, ITERATIONS = 100000 };
static int64_t counter;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;

static void *worker(void *unused) {
    (void)unused;
    for (int i = 0; i < ITERATIONS; ++i) {
        if (pthread_mutex_lock(&lock) != 0) abort();
        ++counter;
        if (pthread_mutex_unlock(&lock) != 0) abort();
    }
    return NULL;
}

int main(void) {
    pthread_t threads[THREADS];
    for (int i = 0; i < THREADS; ++i)
        if (pthread_create(&threads[i], NULL, worker, NULL) != 0) abort();
    for (int i = 0; i < THREADS; ++i)
        if (pthread_join(threads[i], NULL) != 0) abort();
    if (counter != (int64_t)THREADS * ITERATIONS) {
        fprintf(stderr, "contador incorrecto: %lld\n", (long long)counter);
        return 1;
    }
    puts("TSan: sincronizacion correcta");
    return 0;
}
