// kept: 0
// A struct chosen by `? :` is a copy (audit convert-py-c-5).
#include <stdio.h>
typedef struct { int x; } T;
int main(void) {
    T a = {1}, b = {2};
    int k = 1;
    T c = k ? a : b;
    c.x = 9;
    printf("%d %d\n", a.x, c.x);
    return 0;
}
