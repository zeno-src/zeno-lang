// kept: 3
/* Kept functions named like the C library's (send, step) call each other, not the library's (decisions 156.13; audit convert-new-1). */
#include <stdio.h>
void send(int v) { printf("send %d\n", v); }
static int step(int v) { return v + 1; }
int main(void) {
    int i = 0;
    while (i++ < 2) send(step(i));
    return 0;
}
