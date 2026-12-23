// kept: 2
/* A #define of operators not in brackets is a macro: 3 * OFFSET is 34 (156.15; audit convert-py-c-2). */
#include <stdio.h>
#define OFFSET 10 + 4
#define BASE (10 + 4)
#define NEG -5
int main(void) {
    int x = 3;
    printf("%d %d %d\n", x * OFFSET, x * BASE, x * NEG);
    return 0;
}
