// kept: 0
// A variable declared again in an inner block or a `for` (audit convert-py-c-3).
#include <stdio.h>
int main(void) {
    int i = 42;
    for (int i = 8; i > 0; i /= 2) printf("%d\n", i);
    printf("i %d\n", i);
    {
        int i = 5;
        printf("in %d\n", i);
    }
    printf("i %d\n", i);
    return 0;
}
