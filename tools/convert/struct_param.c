// kept: 2
// A function kept as C that takes a struct, and that only the block calls (audit convert-py-c-10).
#include <stdio.h>
typedef struct { int x, y; } P;
int sum(P p) { static int calls = 0; calls++; return p.x + p.y + calls; }
int main(void) {
    P p = {1, 2};
    printf("%d\n", sum(p));
    return 0;
}
