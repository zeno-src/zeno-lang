// kept: 0
// Two `for` loops written as `while` that each declare their `i`.
#include <stdio.h>
int main(void) {
    int t = 0;
    for (int i = 1; i < 100; i *= 2) t += i;
    for (int i = 1; i < 100; i *= 3) t += i;
    printf("%d\n", t);
    return 0;
}
