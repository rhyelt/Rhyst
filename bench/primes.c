#include <stdio.h>
static long prime(long n) {
    if (n < 2) return 0;
    for (long d = 2; d * d <= n; d++) if (n % d == 0) return 0;
    return 1;
}
int main() { volatile long n = 1500000; long c = 0; for (long i = 1; i <= n; i++) c += prime(i); printf("%ld\n", c); }
