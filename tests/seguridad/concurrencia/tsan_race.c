#include <pthread.h>
#include <stdio.h>

enum { THREADS = 2, ITERATIONS = 100000 };
static int counter;

static void *worker(void *unused) {
    (void)unused;
    for (int i = 0; i < ITERATIONS; ++i)
        ++counter; /* Race intencional: TSan debe detectarla. */
    return NULL;
}

int main(void) {
    pthread_t threads[THREADS];
    for (int i = 0; i < THREADS; ++i)
        if (pthread_create(&threads[i], NULL, worker, NULL) != 0) return 2;
    for (int i = 0; i < THREADS; ++i)
        if (pthread_join(threads[i], NULL) != 0) return 3;
    printf("contador: %d\n", counter);
    return 0;
}
