// kept: 0
/* Lists written into a program: a CRC table, a curve, a font's widths.
   Each that is only read item by item is a table in Zeno. */
#include <stdio.h>
#include <stdint.h>

/* The CRC-8 of the polynomial 0x07, for the first sixteen bytes. */
static const uint8_t crc_table[16] = {
    0x00, 0x07, 0x0E, 0x09, 0x1C, 0x1B, 0x12, 0x15,
    0x38, 0x3F, 0x36, 0x31, 0x24, 0x23, 0x2A, 0x2D,
};

/* Readings of a sensor at each step, and what each step means. */
const int16_t offsets[] = {-40, -12, 0, 15, 61};
static const double curve[4] = {0.5, 1.25, 2.0};

/* Handed to a function as a pointer: a list, as before. */
static const uint16_t limits[] = {100, 250, 900};

static int largest(const uint16_t *values, int count) {
    int best = 0;
    for (int i = 0; i < count; i++) {
        if (values[i] > best) {
            best = values[i];
        }
    }
    return best;
}

static uint8_t crc_of(const uint8_t *bytes, int count) {
    uint8_t crc = 0;
    for (int i = 0; i < count; i++) {
        crc = crc_table[(crc ^ bytes[i]) & 0x0F];
    }
    return crc;
}

int main(void) {
    uint8_t message[3] = {1, 2, 3};
    printf("%d\n", crc_of(message, 3));
    int total = 0;
    for (unsigned i = 0; i < sizeof offsets / sizeof offsets[0]; i++) {
        total += offsets[i];
    }
    printf("%d\n", total);
    printf("%.2f %.2f\n", curve[1], curve[3]);
    printf("%d\n", largest(limits, 3));
    return 0;
}
