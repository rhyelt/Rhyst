#include <stdio.h>
__attribute__((noinline)) long work(long n) {
    long s = 0;
    for (long i = 1; i <= n; i++) for (long j = 1; j <= 1000; j++) s += i * j % 7;
    return s;
}
int main() { volatile long n = 30000; printf("%ld\n", work(n)); }
