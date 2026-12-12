// kept: 0
/* A text with a zero inside: C reads it up to the zero, and so does
   the converted program. */
#include <stdio.h>
#include <string.h>

int main(void) {
    const char *greeting = "hello\0 and what C never reads";
    printf("%s, %d letters\n", greeting, (int)strlen(greeting));
    printf("joined: %s\n", "ab\0cd" "ef");
    return 0;
}
