// kept: 0
// A struct given by value is a copy, also when the function changes the global it came from (audit convert-py-c-13).
#include <stdio.h>
typedef struct { int x; } T;
T g = {1};
int use(T t) { g.x += 10; return t.x; }
int main(void) {
    printf("%d\n", use(g));
    printf("%d\n", g.x);
    return 0;
}
