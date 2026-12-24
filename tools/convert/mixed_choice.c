// kept: 1
// `? :` of a signed and an unsigned number, stored wider (audit convert-py-c-4).
#include <stdio.h>
int main(void) {
    int k = 1, a = -1;
    unsigned b = 5;
    long long v = k ? a : b;
    printf("%lld\n", v);
    return 0;
}
