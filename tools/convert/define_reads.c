// kept: 4
/* A #define that reads variables is a macro, worked out each time (156.15; audit convert-py-c-31). */
#include <stdio.h>
unsigned now = 0;
unsigned started = 0;
#define ELAPSED (now - started)
#define LIMIT 10
#define TWICE (LIMIT * 2)
int main(void) {
    now = 5;
    printf("%u %d\n", ELAPSED, TWICE);
    started = 2;
    printf("%u\n", ELAPSED);
    return 0;
}
