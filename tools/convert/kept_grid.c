// kept: 2
// A 2-D array given to a function kept as C keeps the caller too (audit convert-py-c-11).
#include <stdio.h>
int find(int m[2][2], int v) {
    for (int i = 0; i < 2; i++)
        for (int j = 0; j < 2; j++)
            if (m[i][j] == v) goto yes;
    return 0;
yes:
    return 1;
}
int main(void) {
    int m[2][2] = {{1, 2}, {3, 4}};
    printf("%d\n", find(m, 4));
    return 0;
}
