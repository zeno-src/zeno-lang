// kept: 3
/* A call given a variable's address, and the variable read again in the same statement (decisions 156.14; audit convert-py-c-1). */
#include <stdio.h>
int read_reg(int *v) { *v = 7; return 0; }
int next(int *p) { *p = *p + 1; return *p; }
int main(void) {
    int v = 1;
    if (read_reg(&v) == 0 && v > 5) printf("ok %d\n", v);
    else printf("bad %d\n", v);
    int pos = 0, rounds = 0;
    while (next(&pos) < 9 && pos != 4) rounds++;
    printf("%d %d\n", pos, rounds);
    return 0;
}
