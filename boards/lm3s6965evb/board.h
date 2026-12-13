/* The LM3S6965 evaluation board under a Zeno program.
 *
 * `zeno build --board boards/lm3s6965evb` puts this file between the
 * program and the chip (docs/board.md has the list of functions a
 * board supplies, and what each must do). Everything here is a
 * register of the chip, written from its data sheet. QEMU emulates the
 * board, and that is the only place this file has run: it has never
 * run on the chip itself.
 *
 * The pins. The chip has seven ports of eight pins, A to G, and a
 * Zeno program numbers them in that order:
 *
 *      0 to  7   PA0 to PA7        32 to 39   PE0 to PE7
 *      8 to 15   PB0 to PB7        40 to 47   PF0 to PF7
 *     16 to 23   PC0 to PC7        48 to 55   PG0 to PG7
 *     24 to 31   PD0 to PD7
 *
 * To a Zeno program the LED is always pin 13. On this board the LED is
 * on PF0, so 13 is PF0 here, as 40 is. (PB5, which the table would
 * give that number, is not reached from Zeno on this board.) The
 * button marked "select" is PF1: `input_pin(41, pull_up)`.
 *
 * The serial ports. `serial(0, ...)` is UART0, where `print` goes too,
 * `serial(1, ...)` is UART1 (pins PD2 and PD3) and `serial(2, ...)` is
 * UART2 (PG0 and PG1). A port the program opens keeps the bytes that
 * come in a ring of 256, filled by an interrupt (see "The serial ports"
 * below).
 *
 * The storage is 256 bytes kept in memory, which outlast a restart and
 * not the power (see "Storage" below).
 *
 * A pin's edges are counted by the interrupt of its port (see "A pin's
 * edges" below). There is no analog pin or PWM pin here yet: a program
 * that asks for one is not built for this board, and the build says
 * so (zeno.board's `lacks`). */

/* This board prints, warns, reads and stops itself (decision 52). */
#define ZENO_BOARD_PRINTS

/* startup.c */
void board_time(uint64_t *whole, uint32_t *millionths);
void board_doze(void);
void board_says(char one);
__attribute__((noreturn)) void board_stops(int status);

/* The speed of the processor, as in startup.c. */
#define BOARD_CLOCK_HZ 50000000u

/* SysTick's period: startup.c sets its reload to a millisecond. A doze
 * ends at the next interrupt, so it lasts at most this long. */
#define BOARD_TICK_MICROS 1000u

#define BOARD_REGISTER(address) (*(volatile uint32_t *)(address))

/* A port or a UART does nothing until it is given a clock. */
#define BOARD_CLOCK_UARTS BOARD_REGISTER(0x400FE104u)
#define BOARD_CLOCK_PORTS BOARD_REGISTER(0x400FE108u)

/* ------------------------------------------------------------------ Pins */

#define ZENO_PINS 56

static const uint32_t board_ports[7] = {0x40004000u, 0x40005000u, 0x40006000u, 0x40007000u, 0x40024000u, 0x40025000u, 0x40026000u};

/* The registers of a port, from where the port begins. The level of a
 * pin is read and written at an address that names the pin: the bits
 * of the address say which pins of the port are meant, so that one pin
 * is changed and the other seven are left alone, in one step. */
#define BOARD_PIN_LEVEL(port, bit) BOARD_REGISTER((port) + ((uint32_t)(bit) << 2))
#define BOARD_PIN_OUT(port) BOARD_REGISTER((port) + 0x400u)
#define BOARD_PIN_OTHER_USE(port) BOARD_REGISTER((port) + 0x420u)
#define BOARD_PIN_PULL_UP(port) BOARD_REGISTER((port) + 0x510u)
#define BOARD_PIN_PULL_DOWN(port) BOARD_REGISTER((port) + 0x514u)
#define BOARD_PIN_DIGITAL(port) BOARD_REGISTER((port) + 0x51Cu)

/* Where a pin is: its port, with the port's clock on, and its bit. */
static uint32_t board_pin(int pin, uint32_t *bit) {
    if (pin == ZENO_LED) pin = 40;
    BOARD_CLOCK_PORTS |= 1u << (pin / 8);
    *bit = 1u << (pin % 8);
    return board_ports[pin / 8];
}

static void zeno_board_write(int pin, bool level) {
    uint32_t bit, port = board_pin(pin, &bit);
    /* The pin is made an output, given its level, and only then joined
     * to the world, so that it never drives a level nobody asked for. */
    BOARD_PIN_OUT(port) |= bit;
    BOARD_PIN_LEVEL(port, bit) = level ? bit : 0u;
    BOARD_PIN_DIGITAL(port) |= bit;
}

static bool zeno_board_read(int pin) {
    uint32_t bit, port = board_pin(pin, &bit);
    return BOARD_PIN_LEVEL(port, bit) != 0u;
}

/* An input: nothing pulls it (0), or the chip's own pull-up (1) or
 * pull-down (2) does. */
static void zeno_board_input(int pin, int pull) {
    uint32_t bit, port = board_pin(pin, &bit);
    BOARD_PIN_OUT(port) &= ~bit;
    if (pull == 1) BOARD_PIN_PULL_UP(port) |= bit; else BOARD_PIN_PULL_UP(port) &= ~bit;
    if (pull == 2) BOARD_PIN_PULL_DOWN(port) |= bit; else BOARD_PIN_PULL_DOWN(port) &= ~bit;
    BOARD_PIN_DIGITAL(port) |= bit;
}

/* ------------------------------------------------------------- The clock */

/* The clock is whole: microseconds since the reset, from the
 * milliseconds SysTick counts and the part of one it has counted. The
 * runtime makes the clock in milliseconds from it (docs/board.md), so
 * this board gives only these two. */
#define ZENO_BOARD_MICROS

static uint64_t zeno_board_micros(void) {
    uint64_t whole;
    uint32_t millionths;
    board_time(&whole, &millionths);
    return whole * 1000u + millionths / 1000u;
}

/* The processor sleeps between the ticks of the clock while a whole
 * tick or more is left, and reads the clock for the rest: a doze lasts
 * until the next tick, so a short sleep would last to its end. */
static void zeno_board_sleep_micros(uint64_t us) {
    uint64_t until = zeno_board_micros() + us;
    for (;;) {
        uint64_t now = zeno_board_micros();
        if (now >= until) break;
        if (until - now >= BOARD_TICK_MICROS) board_doze();
    }
}

/* ------------------------------------------------------ The serial ports */

#define ZENO_SERIALS 3

static const uint32_t board_uarts[ZENO_SERIALS] = {0x4000C000u, 0x4000D000u, 0x4000E000u};

#define BOARD_UART_DATA(uart) BOARD_REGISTER((uart) + 0x000u)
#define BOARD_UART_FLAGS(uart) BOARD_REGISTER((uart) + 0x018u)
#define BOARD_UART_WHOLE(uart) BOARD_REGISTER((uart) + 0x024u)
#define BOARD_UART_FRACTION(uart) BOARD_REGISTER((uart) + 0x028u)
#define BOARD_UART_LINE(uart) BOARD_REGISTER((uart) + 0x02Cu)
#define BOARD_UART_CONTROL(uart) BOARD_REGISTER((uart) + 0x030u)
#define BOARD_UART_NOTHING_IN 0x10u
#define BOARD_UART_NO_ROOM 0x20u

static void board_uart_send(uint32_t uart, const char *bytes, size_t count) {
    for (size_t i = 0; i < count; i++) {
        while (BOARD_UART_FLAGS(uart) & BOARD_UART_NO_ROOM) {
        }
        BOARD_UART_DATA(uart) = (uint32_t)(unsigned char)bytes[i];
    }
}

/* The next byte, after waiting for it: a serial port has no end. */
static int board_uart_next(uint32_t uart) {
    while (BOARD_UART_FLAGS(uart) & BOARD_UART_NOTHING_IN) board_doze();
    return (int)(BOARD_UART_DATA(uart) & 0xFFu);
}

/* A port the program opens keeps the bytes that come. The UART holds
 * one byte, and its receive interrupt, one for each byte, moves it into
 * a ring of 256; `ready` and `read` take them from the ring. No line of
 * the program runs in the interrupt (decision 87.1). A program that
 * waits a few milliseconds between reads, or prints, loses nothing that
 * comes meanwhile. When the ring is full, the interrupt leaves the byte
 * in the UART and turns itself off, and the read that makes room turns
 * it on again: a byte is lost only when the ring is full and the UART
 * holds one, and then by the chip.
 *
 * The price: the interrupt must come within the time of a byte, 87 us
 * at 115,200 baud, and nothing here turns interrupts off for longer.
 * A board with more to do in its interrupts would turn the chip's queue
 * of sixteen on, and take the bytes at a pause too, with the interrupt
 * the chip has for that. QEMU has no such interrupt, and empties the
 * queue when it is turned on, so a byte that came before the port was
 * opened would be lost and the port would fall silent there: every line
 * here is one that has run on QEMU. */
#define BOARD_UART_INTERRUPTS(uart) BOARD_REGISTER((uart) + 0x038u)
#define BOARD_UART_CLEAR(uart) BOARD_REGISTER((uart) + 0x044u)
#define BOARD_UART_RECEIVED 0x10u

/* The processor's registers that turn an interrupt on, and that ask for
 * one as if it had come: a bit for each, 32 to a register. */
#define BOARD_INTERRUPT_ON(n) BOARD_REGISTER(0xE000E100u + 4u * ((n) / 32u)) = 1u << ((n) % 32u)
#define BOARD_INTERRUPT_ASK(n) BOARD_REGISTER(0xE000E200u + 4u * ((n) / 32u)) = 1u << ((n) % 32u)

/* `in` counts the bytes put in, `out` the bytes taken: the ring holds
 * in - out, and is full at 256. Only the interrupt changes `in`, and
 * only the program changes `out`. */
struct board_ring {
    uint8_t bytes[256];
    volatile uint16_t in, out;
    volatile bool held; /* full, with the interrupt turned off */
    uint32_t uart;
    uint8_t interrupt;
};

static struct board_ring board_rings[ZENO_SERIALS];

/* UART0 is the console too: once `serial(0, ...)` is open, what is
 * typed is read from its ring, so that one function reads a UART. */
static struct board_ring *board_console_ring;

static void board_uart_received(int port) {
    uint32_t uart = board_uarts[port];
    struct board_ring *ring = &board_rings[port];
    /* Cleared before the byte is read, not after: a byte that comes
     * while it is read is read too, and one that comes after asks again.
     * Cleared after, a byte that came in between would be left with
     * nothing to ask for it, and the port would fall silent. */
    BOARD_UART_CLEAR(uart) = BOARD_UART_RECEIVED;
    while ((BOARD_UART_FLAGS(uart) & BOARD_UART_NOTHING_IN) == 0u) {
        if ((uint16_t)(ring->in - ring->out) == 256u) {
            /* Full: the byte waits in the UART until the program
             * reads (board_ring_next). */
            ring->held = true;
            BOARD_UART_INTERRUPTS(uart) = 0;
            return;
        }
        ring->bytes[ring->in & 255u] = (uint8_t)BOARD_UART_DATA(uart);
        ring->in++;
    }
}

static void board_uart0_received(void) {
    board_uart_received(0);
}

static void board_uart1_received(void) {
    board_uart_received(1);
}

static void board_uart2_received(void) {
    board_uart_received(2);
}

/* ----------------------------------------------------- A pin's edges */

/* The registers of a port for its pins' interrupts (the data sheet's
 * GPIOIS, GPIOIBE, GPIOIEV, GPIOIM, GPIOMIS and GPIOICR): an edge or a
 * level, both edges or one, rising or falling, which pins may ask,
 * which asked, and the write that answers them. */
#define BOARD_PIN_LEVELS(port) BOARD_REGISTER((port) + 0x404u)
#define BOARD_PIN_BOTH(port) BOARD_REGISTER((port) + 0x408u)
#define BOARD_PIN_RISING(port) BOARD_REGISTER((port) + 0x40Cu)
#define BOARD_PIN_ASKS(port) BOARD_REGISTER((port) + 0x410u)
#define BOARD_PIN_ASKED(port) BOARD_REGISTER((port) + 0x418u)
#define BOARD_PIN_CLEAR(port) BOARD_REGISTER((port) + 0x41Cu)

/* The edges counted for each pin since the program last took them.
 * Only the interrupt of the pin's port adds, and the program takes
 * them with the interrupts held off, since a count is more than one
 * step to read and set again. */
static volatile int board_edges[ZENO_PINS];

/* ---------------------------------------------------------- An encoder
 *
 * A knob on two pins, A and B (decision 91). The program's runtime says
 * ZENO_BOARD_FOLLOWS_ENCODERS before it reads this file when the program
 * makes one: only then is any of this built, so a program that counts
 * edges and makes no encoder is the bytes it was. Both pins ask on both
 * edges; the handler of the port answers first and then reads the two
 * levels, so a change after the read asks again. Where the two are, in
 * the order of a turn to the right: both high, A low, both low, B low.
 * One place on is +1, one back is -1; two places (both changed between
 * two looks) and none are no step, and the place is the new one either
 * way. A bounce is a step and its undoing. The chip's QEI is not used:
 * QEMU has none, so it could not be tried. */
#define ZENO_ENCODERS 4

#ifdef ZENO_BOARD_FOLLOWS_ENCODERS
struct board_encoder {
    uint32_t port[2];
    uint32_t bit[2];
    int place;
    int steps;
};
static struct board_encoder board_encoders[ZENO_ENCODERS];
static int board_encoders_made;

static int board_encoder_place(bool a, bool b) {
    return a ? (b ? 0 : 3) : (b ? 1 : 2);
}

static int board_encoder_step(int before, int now) {
    int moved = (now - before + 4) % 4;
    return moved == 1 ? 1 : moved == 3 ? -1 : 0;
}

/* Inside a port's handler, after it has answered: each encoder with a
 * pin among those that asked takes its step from the levels now. */
static void board_encoders_see(uint32_t port, uint32_t came) {
    for (int which = 0; which < board_encoders_made; which++) {
        struct board_encoder *one = &board_encoders[which];
        bool asked = (one->port[0] == port && (one->bit[0] & came) != 0u) || (one->port[1] == port && (one->bit[1] & came) != 0u);
        if (!asked) continue;
        int now = board_encoder_place(BOARD_PIN_LEVEL(one->port[0], one->bit[0]) != 0u, BOARD_PIN_LEVEL(one->port[1], one->bit[1]) != 0u);
        one->steps += board_encoder_step(one->place, now);
        one->place = now;
    }
}
#endif /* ZENO_BOARD_FOLLOWS_ENCODERS */

/* Which pins of the port asked: each is answered first, then counted.
 * Answered after, an edge that came in between would be answered with
 * the rest and never counted. */
static void board_port_changed(int number) {
    uint32_t port = board_ports[number];
    uint32_t came = BOARD_PIN_ASKED(port);
    BOARD_PIN_CLEAR(port) = came;
    for (int bit = 0; bit < 8; bit++) {
        if (came & (1u << bit)) board_edges[number * 8 + bit]++;
    }
#ifdef ZENO_BOARD_FOLLOWS_ENCODERS
    board_encoders_see(port, came);
#endif /* ZENO_BOARD_FOLLOWS_ENCODERS */
}

static void board_port_a_changed(void) { board_port_changed(0); }
static void board_port_b_changed(void) { board_port_changed(1); }
static void board_port_c_changed(void) { board_port_changed(2); }
static void board_port_d_changed(void) { board_port_changed(3); }
static void board_port_e_changed(void) { board_port_changed(4); }
static void board_port_f_changed(void) { board_port_changed(5); }
static void board_port_g_changed(void) { board_port_changed(6); }

/* ------------------------------------------- The chip's own interrupts */

/* The chip's own interrupts come after the sixteen of the processor
 * that startup.c gives: ports A to E are the first five (0 to 4), UART0
 * and UART1 the next two (5 and 6), ports F and G are 30 and 31, and
 * UART2 is 33. The table is in four pieces, each in a section of its
 * own that link.ld puts where the processor looks for it, and each named
 * only by the function that needs it: a program that opens no port has
 * no rings and no handlers of a port, one that counts no edge has no
 * counts, and the linker drops what nothing names. The places between
 * pieces hold nothing: nothing here turns those interrupts on, and one
 * that came would end in the fault handler of startup.c. */
__attribute__((section(".vectors.pins.low"))) static void (*const board_pin_vectors_low[5])(void) = {
    board_port_a_changed, board_port_b_changed, board_port_c_changed, board_port_d_changed, board_port_e_changed,
};
__attribute__((section(".vectors.uarts.low"))) static void (*const board_uart_vectors_low[2])(void) = {
    board_uart0_received, board_uart1_received,
};
__attribute__((section(".vectors.pins.high"))) static void (*const board_pin_vectors_high[2])(void) = {
    board_port_f_changed, board_port_g_changed,
};
__attribute__((section(".vectors.uarts.high"))) static void (*const board_uart_vectors_high[1])(void) = {
    board_uart2_received,
};

/* The port gets its clock and its two pins, and its speed: a divisor
 * of the processor's clock, in sixty-fourths. 8 bits, no parity, one
 * stop bit, and one byte held at a time. */
static void zeno_board_serial_open(int port, double baud) {
    /* The pins of each UART, receive then send: PA0 PA1, PD2 PD3, PG0 PG1. */
    static const int pins[ZENO_SERIALS] = {0, 26, 48};
    static const uint8_t interrupts[ZENO_SERIALS] = {5, 6, 33};
    uint32_t bit, where = board_pin(pins[port], &bit);
    BOARD_PIN_OTHER_USE(where) |= bit * 3u;
    BOARD_PIN_DIGITAL(where) |= bit * 3u;
    BOARD_CLOCK_UARTS |= 1u << port;
    uint32_t uart = board_uarts[port];
    /* The data sheet asks for three clocks after a gate is opened before
     * its registers are written: the divisor's arithmetic takes more. */
    uint32_t divisor = (uint32_t)((double)BOARD_CLOCK_HZ * 4.0 / baud + 0.5);
    /* A port opened a second time: its interrupt goes off before its
     * ring is emptied, so that the handler does not run over it. */
    BOARD_UART_INTERRUPTS(uart) = 0;
    BOARD_UART_CONTROL(uart) = 0;
    BOARD_UART_WHOLE(uart) = divisor / 64u;
    BOARD_UART_FRACTION(uart) = divisor % 64u;
    BOARD_UART_LINE(uart) = 0x60; /* 8 bits, one byte held */
    struct board_ring *ring = &board_rings[port];
    ring->in = ring->out = 0;
    ring->held = false;
    ring->uart = uart;
    ring->interrupt = interrupts[port];
    if (port == 0) board_console_ring = ring;
    __asm__ volatile("" : : "r"(board_uart_vectors_low), "r"(board_uart_vectors_high)); /* linked with the port */
    BOARD_UART_INTERRUPTS(uart) = BOARD_UART_RECEIVED;
    BOARD_INTERRUPT_ON(interrupts[port]);
    BOARD_UART_CONTROL(uart) = 0x301; /* on, sending and receiving */
}

/* `button.interrupt(falling)`: the pin's edges counted from now on,
 * starting from none: 1 rising, 2 falling, 3 either. In the order the
 * data sheet gives, so that no edge that was not one is counted: the
 * pin may not ask while it is set, the old asking is answered, and only
 * then may it ask. A second call starts again with the new edge. Every
 * port has an interrupt, so every pin can; the pin stays what
 * `input_pin` made it. */
static bool zeno_board_interrupt(int pin, int edge) {
    static const uint8_t interrupts[7] = {0, 1, 2, 3, 4, 30, 31};
    uint32_t bit, port = board_pin(pin, &bit);
    if (pin == ZENO_LED) pin = 40;
    BOARD_PIN_ASKS(port) &= ~bit;
    BOARD_PIN_LEVELS(port) &= ~bit;
    if (edge == 3) BOARD_PIN_BOTH(port) |= bit; else BOARD_PIN_BOTH(port) &= ~bit;
    if (edge == 1) BOARD_PIN_RISING(port) |= bit; else BOARD_PIN_RISING(port) &= ~bit;
    BOARD_PIN_CLEAR(port) = bit;
    board_edges[pin] = 0;
    __asm__ volatile("" : : "r"(board_pin_vectors_low), "r"(board_pin_vectors_high)); /* linked with the counts */
    BOARD_PIN_ASKS(port) |= bit;
    BOARD_INTERRUPT_ON(interrupts[pin / 8]);
    return true;
}

/* The edges counted since the last time, and none from now. */
static int zeno_board_edges(int pin) {
    if (pin == ZENO_LED) pin = 40;
    __asm__ volatile("cpsid i" ::: "memory");
    int edges = board_edges[pin];
    board_edges[pin] = 0;
    __asm__ volatile("cpsie i" ::: "memory");
    return edges;
}

#ifdef ZENO_BOARD_FOLLOWS_ENCODERS
/* `encoder(a, b)`: both pins ask on both edges from now on, starting
 * from no step and the place they are at. As for an edge, the pins may
 * not ask while they are set, and what they asked before is answered. */
static bool zeno_board_encoder(int which, int a, int b) {
    static const uint8_t interrupts[7] = {0, 1, 2, 3, 4, 30, 31};
    if (which < 0 || which >= ZENO_ENCODERS) return false;
    struct board_encoder *one = &board_encoders[which];
    int pins[2] = {a, b};
    for (int at = 0; at < 2; at++) {
        uint32_t bit, port = board_pin(pins[at], &bit);
        BOARD_PIN_ASKS(port) &= ~bit;
        BOARD_PIN_LEVELS(port) &= ~bit;
        BOARD_PIN_BOTH(port) |= bit;
        BOARD_PIN_CLEAR(port) = bit;
        one->port[at] = port;
        one->bit[at] = bit;
    }
    one->place = board_encoder_place(BOARD_PIN_LEVEL(one->port[0], one->bit[0]) != 0u, BOARD_PIN_LEVEL(one->port[1], one->bit[1]) != 0u);
    one->steps = 0;
    if (which >= board_encoders_made) board_encoders_made = which + 1;
    __asm__ volatile("" : : "r"(board_pin_vectors_low), "r"(board_pin_vectors_high)); /* linked with the encoders */
    for (int at = 0; at < 2; at++) {
        int pin = pins[at] == ZENO_LED ? 40 : pins[at];
        BOARD_PIN_ASKS(one->port[at]) |= one->bit[at];
        BOARD_INTERRUPT_ON(interrupts[pin / 8]);
    }
    return true;
}

/* The steps since the last time, and none from now, with the
 * interrupts held off, as the edges are taken. */
static int zeno_board_encoder_steps(int which) {
    __asm__ volatile("cpsid i" ::: "memory");
    int steps = board_encoders[which].steps;
    board_encoders[which].steps = 0;
    __asm__ volatile("cpsie i" ::: "memory");
    return steps;
}
#endif /* ZENO_BOARD_FOLLOWS_ENCODERS */

/* The same, once there is at least one: the processor sleeps until an
 * interrupt comes. It sleeps with the interrupts held off, so that an
 * edge that comes between the look and the sleep is not lost: it is
 * pending, and wakes the processor at once. */
static int zeno_board_edges_wait(int pin) {
    if (pin == ZENO_LED) pin = 40;
    for (;;) {
        __asm__ volatile("cpsid i" ::: "memory");
        int edges = board_edges[pin];
        board_edges[pin] = 0;
        if (edges == 0) __asm__ volatile("wfi" ::: "memory");
        __asm__ volatile("cpsie i" ::: "memory");
        if (edges > 0) return edges;
    }
}

static void zeno_board_serial_write(int port, const uint8_t *bytes, size_t count) {
    board_uart_send(board_uarts[port], (const char *)bytes, count);
}

/* The next byte of a ring, after waiting for it. */
static int board_ring_next(struct board_ring *ring) {
    while (ring->in == ring->out) board_doze();
    uint8_t byte = ring->bytes[ring->out & 255u];
    ring->out++;
    if (ring->held) {
        ring->held = false;
        BOARD_UART_INTERRUPTS(ring->uart) = BOARD_UART_RECEIVED;
        /* The byte waiting in the UART was asked for once, and that was
         * cleared: the UART will not ask again for it, so the interrupt
         * is asked for here. */
        BOARD_INTERRUPT_ASK(ring->interrupt);
    }
    return byte;
}

static bool zeno_board_serial_ready(int port) {
    return board_rings[port].in != board_rings[port].out;
}

static int zeno_board_serial_read(int port) {
    return board_ring_next(&board_rings[port]);
}

/* ----------------------------------------------------------------- Storage */

/* 256 bytes, kept in a part of the RAM that startup.c does not clear
 * (`.kept` in link.ld): they outlast a restart (`restart()`, the reset
 * pin, the watchdog), and not the power (decision 87.3). QEMU does not
 * emulate this chip's flash controller, and keeps the RAM over a reset.
 * A real board writes its flash or its EEPROM in these two functions,
 * erasing a page first where the chip needs it: docs/storage.md. */
#define ZENO_STORAGE_BYTES 256

__attribute__((section(".kept"))) static uint8_t board_storage[ZENO_STORAGE_BYTES];

/* Beside the bytes, a mark that says they were begun: a value and its
 * complement. After the power comes on the RAM holds what it holds,
 * which is not the mark, but for a chance of one in 2^64. */
__attribute__((section(".kept"))) static uint32_t board_storage_mark[2];
#define BOARD_STORAGE_BEGUN 0x5A4B5054u

/* Never written, a byte reads 255, as erased flash does. */
static void board_storage_begin(void) {
    if (board_storage_mark[0] == BOARD_STORAGE_BEGUN && board_storage_mark[1] == ~BOARD_STORAGE_BEGUN) return;
    for (size_t i = 0; i < ZENO_STORAGE_BYTES; i++) board_storage[i] = 255;
    board_storage_mark[0] = BOARD_STORAGE_BEGUN;
    board_storage_mark[1] = ~BOARD_STORAGE_BEGUN;
}

static void zeno_board_storage_read(size_t at, uint8_t *bytes, size_t count) {
    board_storage_begin();
    for (size_t i = 0; i < count; i++) bytes[i] = board_storage[at + i];
}

static void zeno_board_storage_write(size_t at, const uint8_t *bytes, size_t count) {
    board_storage_begin();
    for (size_t i = 0; i < count; i++) board_storage[at + i] = bytes[i];
}

/* ----------------------------------------------------------- The I2C bus */

/* I2C0, its master, on PB2 (clock) and PB3 (data). One transfer is
 * the address, the bytes sent, then the bytes read; a byte the device
 * does not take, or an address nobody answers, is false (decision 81.4).
 *
 * Two things this chip, or QEMU's model of it, cannot do as the
 * runtime asks, and what is done instead:
 *
 * - QEMU's model of this master does not make a repeated start: a
 *   START while it holds the bus is not sent. So between the bytes sent
 *   and the bytes read this sends a STOP and then a fresh START. Most
 *   sensors keep the register they were told across a STOP; a device
 *   that needs the repeated start needs a real chip, where the second
 *   START is made without the STOP by leaving the STOP bit out of the
 *   last byte sent.
 * - The master cannot send an address alone (no "quick command": that
 *   came with the later Tiva parts). So `answers()` and a write of no
 *   bytes read one byte and let it go. Most devices do not mind; an
 *   EEPROM's position moves on by one.
 *
 * Every wait has a deadline of 25 ms on the board's clock, about two
 * hundred bytes at 100 kHz. A bus held low that long is not answering:
 * the transfer is stopped and is false. */
#define ZENO_I2C_BUSES 1

#define BOARD_CLOCK_I2C BOARD_REGISTER(0x400FE104u)
#define BOARD_I2C_ADDRESS BOARD_REGISTER(0x40020000u)
#define BOARD_I2C_CONTROL BOARD_REGISTER(0x40020004u)
#define BOARD_I2C_DATA BOARD_REGISTER(0x40020008u)
#define BOARD_I2C_PERIOD BOARD_REGISTER(0x4002000Cu)
#define BOARD_I2C_MASTER BOARD_REGISTER(0x40020020u)
#define BOARD_PIN_OPEN_DRAIN(port) BOARD_REGISTER((port) + 0x50Cu)
/* What is written to BOARD_I2C_CONTROL, and what it reads. */
#define BOARD_I2C_RUN 0x01u
#define BOARD_I2C_START 0x02u
#define BOARD_I2C_STOP 0x04u
#define BOARD_I2C_ACK 0x08u
#define BOARD_I2C_BUSY 0x01u
#define BOARD_I2C_ERROR 0x02u
#define BOARD_I2C_LOST 0x10u

/* The clock is the processor's over 20 x (1 + the period): six low and
 * four high, twice. The period is the smallest that is not faster than
 * asked, and at most 127: the slowest is 19.5 kHz, and a speed asked
 * below that runs at 19.5 kHz. */
static void zeno_board_i2c_open(int bus, double hertz) {
    (void)bus;
    uint32_t bit, where = board_pin(10, &bit);
    BOARD_PIN_OTHER_USE(where) |= bit * 3u;
    BOARD_PIN_DIGITAL(where) |= bit * 3u;
    BOARD_PIN_OPEN_DRAIN(where) |= bit * 2u;
    BOARD_CLOCK_I2C |= 1u << 12;
    BOARD_I2C_MASTER = 0x10u;
    double period = (double)BOARD_CLOCK_HZ / (20.0 * hertz) - 1.0;
    uint32_t whole = period <= 0.0 ? 0u : (uint32_t)period;
    if ((double)whole < period) whole++;
    BOARD_I2C_PERIOD = whole > 127u ? 127u : whole;
}

/* One step of the master: `control` written, then waited on. False if
 * the device did not answer or the deadline passed; the bus is let go
 * then, unless another master took it. */
static bool board_i2c_step(uint32_t control, uint64_t deadline) {
    BOARD_I2C_CONTROL = control;
    while (BOARD_I2C_CONTROL & BOARD_I2C_BUSY) {
        if (zeno_board_micros() > deadline) {
            BOARD_I2C_CONTROL = BOARD_I2C_STOP;
            return false;
        }
    }
    uint32_t status = BOARD_I2C_CONTROL;
    if (status & BOARD_I2C_ERROR) {
        if (!(status & BOARD_I2C_LOST) && !(control & BOARD_I2C_STOP)) BOARD_I2C_CONTROL = BOARD_I2C_STOP;
        return false;
    }
    return true;
}

static bool zeno_board_i2c_transfer(int bus, int address, const uint8_t *send, size_t sent, uint8_t *read,
                                    size_t count) {
    (void)bus;
    uint64_t deadline = zeno_board_micros() + 25000u;
    for (size_t i = 0; i < sent; i++) {
        BOARD_I2C_ADDRESS = (uint32_t)address << 1;
        BOARD_I2C_DATA = send[i];
        uint32_t control = BOARD_I2C_RUN | (i == 0 ? BOARD_I2C_START : 0u) | (i + 1 == sent ? BOARD_I2C_STOP : 0u);
        if (!board_i2c_step(control, deadline)) return false;
    }
    uint8_t ignored;
    if (sent == 0 && count == 0) {
        read = &ignored;
        count = 1;
    }
    for (size_t i = 0; i < count; i++) {
        BOARD_I2C_ADDRESS = ((uint32_t)address << 1) | 1u;
        uint32_t control = BOARD_I2C_RUN | (i == 0 ? BOARD_I2C_START : 0u) |
                           (i + 1 == count ? BOARD_I2C_STOP : BOARD_I2C_ACK);
        if (!board_i2c_step(control, deadline)) return false;
        read[i] = (uint8_t)BOARD_I2C_DATA;
    }
    return true;
}

/* ----------------------------------------------------------- The SPI bus */

/* SSI0, as a master, on PA2 (clock), PA4 (data in) and PA5 (data out).
 * PA3, the chip's own frame line, is left alone: the select is a pin of
 * the program, so that a bus can have several devices. On the
 * evaluation board, and in QEMU, the SD card's select is pin 24 (PD0).
 *
 * The clock is the processor's over a prescale, even from 2 to 254,
 * times 1 + a rate from 0 to 255. The pair is the one nearest to what
 * was asked that is not faster; the fastest this chip makes is half the
 * processor's clock, 25 MHz, and the slowest 769 Hz. A speed asked
 * below that runs at 769 Hz.
 *
 * Each byte has a deadline of 1 ms, or of 32 bit-times when that is
 * longer. A byte not done by then gives 255, as a line nobody drives
 * does, and so does every byte after it in that transfer. */
#define ZENO_SPI_BUSES 1

#define BOARD_CLOCK_SSI BOARD_REGISTER(0x400FE104u)
#define BOARD_SSI_FORMAT BOARD_REGISTER(0x40008000u)
#define BOARD_SSI_CONTROL BOARD_REGISTER(0x40008004u)
#define BOARD_SSI_DATA BOARD_REGISTER(0x40008008u)
#define BOARD_SSI_STATUS BOARD_REGISTER(0x4000800Cu)
#define BOARD_SSI_PRESCALE BOARD_REGISTER(0x40008010u)
/* What BOARD_SSI_STATUS reads, and what is written to BOARD_SSI_CONTROL. */
#define BOARD_SSI_ROOM 0x02u
#define BOARD_SSI_RECEIVED 0x04u
#define BOARD_SSI_ON 0x02u

/* How long a byte may take, in microseconds, as the bus was opened. */
static uint64_t board_ssi_wait = 1000u;

static void zeno_board_spi_open(int bus, double hertz, int mode) {
    (void)bus;
    uint32_t bit, where = board_pin(2, &bit);
    BOARD_PIN_OTHER_USE(where) |= 0x34u;
    BOARD_PIN_DIGITAL(where) |= 0x34u;
    BOARD_CLOCK_SSI |= 1u << 4;
    /* The format is set only while the bus is off. */
    BOARD_SSI_CONTROL = 0u;
    double wanted = (double)BOARD_CLOCK_HZ / hertz;
    uint32_t prescale = 254u, rate = 255u;
    for (uint32_t p = 2u; p <= 254u; p += 2u) {
        double r = wanted / (double)p - 1.0;
        uint32_t whole = r <= 0.0 ? 0u : (uint32_t)r;
        if ((double)whole < r) whole++;
        if (whole <= 255u) {
            prescale = p;
            rate = whole;
            break;
        }
    }
    BOARD_SSI_PRESCALE = prescale;
    /* The rate, the phase (bit 7) and the polarity (bit 6) of the mode,
     * and bytes of eight bits (7). */
    BOARD_SSI_FORMAT = (rate << 8) | ((uint32_t)(mode & 1) << 7) | ((uint32_t)(mode >> 1) << 6) | 7u;
    BOARD_SSI_CONTROL = BOARD_SSI_ON;
    double made = (double)BOARD_CLOCK_HZ / ((double)prescale * (1.0 + (double)rate));
    double bits = 32.0 * 1000000.0 / made;
    board_ssi_wait = bits > 1000.0 ? (uint64_t)bits + 1u : 1000u;
}

static void zeno_board_spi_transfer(int bus, const uint8_t *send, uint8_t *back, size_t count) {
    (void)bus;
    /* A byte left from a transfer that ran out of time is let go. */
    while (BOARD_SSI_STATUS & BOARD_SSI_RECEIVED) (void)BOARD_SSI_DATA;
    bool answering = true;
    for (size_t i = 0; i < count; i++) {
        uint8_t got = 255u;
        if (answering) {
            uint64_t deadline = zeno_board_micros() + board_ssi_wait;
            while (!(BOARD_SSI_STATUS & BOARD_SSI_ROOM) && zeno_board_micros() <= deadline) {
            }
            BOARD_SSI_DATA = send != NULL ? send[i] : 255u;
            while (!(BOARD_SSI_STATUS & BOARD_SSI_RECEIVED) && zeno_board_micros() <= deadline) {
            }
            if (BOARD_SSI_STATUS & BOARD_SSI_RECEIVED) {
                got = (uint8_t)BOARD_SSI_DATA;
            } else {
                answering = false;
            }
        }
        if (back != NULL) back[i] = got;
    }
}

/* ------------------------------------------- Printing, reading, stopping */

/* What the program prints goes out of UART0 (startup.c set it up). */
static void zeno_board_print(const char *bytes, size_t count) {
    board_uart_send(board_uarts[0], bytes, count);
}

/* A warning, and the message of the error that stops the program, go
 * to the debugger. */
static void zeno_board_warn(const char *bytes, size_t count) {
    for (size_t i = 0; i < count; i++) board_says(bytes[i]);
}

/* What is typed comes in on UART0: from its ring once the program has
 * opened `serial(0, ...)`, and from the UART itself before. */
static int zeno_board_typed(void) {
    if (board_console_ring != NULL) return board_ring_next(board_console_ring);
    return board_uart_next(board_uarts[0]);
}

static void zeno_board_stop(int status) {
    board_stops(status);
}

/* ------------------------------------------------------------- The stack */

/* The stack's deepest and its floor (decision 99.5), only in a program
 * that reads its stack (`memory.stack_most()`, `memory.stack_size()`):
 * the runtime says ZENO_BOARD_READS_STACK before it reads this file. A
 * program that does not ask has none of this in its flash.
 *
 * The stack grows down from the top of the RAM towards the variables,
 * and above them whatever C's `malloc` took (startup.c's `_sbrk`, for C
 * a program brings). `zeno_board_stack_start()`, the first thing `main`
 * does, fills the room between that and the stack pointer with a
 * pattern; the deepest the stack went is the lowest word that is no
 * longer the pattern, found by a look up from the floor.
 *
 * The floor is guarded by the chip's memory protection unit (ARM's
 * ARMv7-M description, B3.5): a region of 32 bytes at the floor that
 * nothing may read or write. The push that would cross it faults at
 * once, and the fault is this file's own, by a copy of the table of
 * vectors in RAM: startup.c and the flash of every other program stay
 * as they were. The handler puts the stack pointer back at the top of
 * the RAM, says one line, and stops: a recursion that never sleeps or
 * reads the clock is stopped too, where it would write over the
 * variables in silence. When `malloc` grows into the region (C that a
 * program brings), the region moves up to the new floor and the
 * instruction goes again. */
#ifdef ZENO_BOARD_READS_STACK
#define ZENO_BOARD_STACK

void *_sbrk(ptrdiff_t more);
extern uint32_t _stack_top;

#define BOARD_STACK_FILL 0x5A5A5A5Au
#define BOARD_GUARD 32u

/* The system control block and the MPU (ARMv7-M, B3.2 and B3.5). */
#define BOARD_VTOR BOARD_REGISTER(0xE000ED08u)        /* where the vectors are */
#define BOARD_SHCSR BOARD_REGISTER(0xE000ED24u)       /* bit 16: MemManage faults go to their own vector */
#define BOARD_MMFSR (*(volatile uint8_t *)0xE000ED28u) /* what the MemManage fault was; a 1 written clears a bit */
#define BOARD_MPU_CTRL BOARD_REGISTER(0xE000ED94u)
#define BOARD_MPU_RNR BOARD_REGISTER(0xE000ED98u)
#define BOARD_MPU_RBAR BOARD_REGISTER(0xE000ED9Cu)
#define BOARD_MPU_RASR BOARD_REGISTER(0xE000EDA0u)

/* The copy of the vectors: the chip's are at most 64 (16 of the
 * processor's, 43 of its own), and VTOR asks for a table aligned to the
 * power of two at or above its size (B3.2.5): 256 bytes. */
static void (*board_vectors[64])(void) __attribute__((aligned(256)));

/* Where the guard is: the end of the variables and of what `malloc`
 * took, rounded up to 32 bytes, as a region's base must be (B3.5.8).
 * The fault handler moves it, so the compiler may not keep it in a
 * register across a call. */
static volatile uintptr_t board_guard;

static uintptr_t board_stack_floor(void) {
    return ((uintptr_t)_sbrk(0) + (BOARD_GUARD - 1u)) & ~(uintptr_t)(BOARD_GUARD - 1u);
}

/* Region 0 over the guard: RBAR its base and VALID with the region's
 * number (B3.5.9); RASR XN (no instruction from it), AP 000 (no access,
 * the program runs privileged), SIZE 4 (2^(4+1) = 32 bytes) and ENABLE
 * (B3.5.10). Barriers, so that the next access sees the new map. */
static void board_guard_at(uintptr_t at) {
    board_guard = at;
    BOARD_MPU_RNR = 0;
    BOARD_MPU_RBAR = (uint32_t)at | (1u << 4);
    BOARD_MPU_RASR = (1u << 28) | (0u << 24) | (4u << 1) | 1u;
    __asm__ volatile("dsb\n isb" ::: "memory");
}

/* The stack went past its room: what is left of it cannot be trusted,
 * so the line is said from the top of the RAM. */
__attribute__((noreturn, used)) static void board_stack_past(void) {
    char line[64] = "error: the stack went past its room: it is ";
    size_t count = 43;
    char digits[12];
    int many = 0;
    for (uint32_t room = (uint32_t)((uintptr_t)&_stack_top - board_guard - BOARD_GUARD); many == 0 || room > 0; room /= 10u) {
        digits[many++] = (char)('0' + room % 10u);
    }
    while (many > 0) line[count++] = digits[--many];
    const char *end = " bytes\n";
    while (*end) line[count++] = *end++;
    BOARD_MPU_CTRL = 0; /* the board's own words go anywhere now */
    __asm__ volatile("dsb\n isb" ::: "memory");
    zeno_board_warn(line, count);
    zeno_board_stop(1);
    for (;;) {
    }
}

/* `malloc` took memory past the guard: the guard goes to the new floor,
 * the fault's bits are cleared, and the instruction goes again. */
__attribute__((used)) static void board_guard_moves(void) {
    board_guard_at(board_stack_floor());
    BOARD_MMFSR = 0xFFu;
}

/* The hard fault as it was (startup.c's), for one that is not the
 * guard's. */
__attribute__((used)) static void (*board_hard_fault_was)(void);

/* The MemManage fault, and the hard fault: a MemManage fault that comes
 * while interrupts are held off (as when the clock is read) cannot be
 * taken, and becomes a hard fault with the same bits in MMFSR (B1.5.6).
 * A hard fault with none of them is not the guard's, and goes where it
 * went before. Its own stack frame was pushed where the stack was; if
 * the stack is at the guard, or the push itself faulted (MMFSR's
 * MSTKERR, bit 4), the stack went past its room, and the handler moves
 * to the top of the RAM before it calls anything. Else it was
 * `malloc`. */
__attribute__((naked)) static void board_memory_fault(void) {
    __asm__ volatile(
        "ldr r0, =0xE000ED28\n"
        "ldrb r0, [r0]\n"
        "cmp r0, #0\n"
        "bne 2f\n"
        "ldr r0, =board_hard_fault_was\n"
        "ldr r0, [r0]\n"
        "bx r0\n"
        "2:\n"
        "tst r0, #0x10\n"
        "bne 1f\n"
        "ldr r0, =board_guard\n"
        "ldr r0, [r0]\n"
        "add r0, r0, #256\n"
        "cmp sp, r0\n"
        "bls 1f\n"
        "b board_guard_moves\n"
        "1:\n"
        "ldr r0, =_stack_top\n"
        "mov sp, r0\n"
        "b board_stack_past\n");
}

static void zeno_board_stack_start(void) {
    uint32_t *here;
    __asm__ volatile("mov %0, sp" : "=r"(here));
    for (volatile uint32_t *at = (uint32_t *)board_stack_floor(); at < here; at++) *at = BOARD_STACK_FILL;
    /* The vectors, copied from where the processor reads them now, with
     * the MemManage fault (number 4) this file's. */
    void (*const *from)(void) = (void (*const *)(void))BOARD_VTOR;
    for (int i = 0; i < 64; i++) board_vectors[i] = from[i];
    board_hard_fault_was = board_vectors[3];
    board_vectors[3] = board_memory_fault;
    board_vectors[4] = board_memory_fault;
    __asm__ volatile("dsb" ::: "memory");
    BOARD_VTOR = (uint32_t)(uintptr_t)board_vectors;
    BOARD_SHCSR |= 1u << 16; /* MEMFAULTENA */
    board_guard_at(board_stack_floor());
    /* ENABLE, and PRIVDEFENA: the rest of the memory is as it was (B3.5.7). */
    BOARD_MPU_CTRL = (1u << 2) | 1u;
    __asm__ volatile("dsb\n isb" ::: "memory");
}

static int64_t zeno_board_stack_size(void) {
    return (int64_t)((uintptr_t)&_stack_top - board_guard - BOARD_GUARD);
}

/* A look up from above the guard, which may not be read. */
static int64_t zeno_board_stack_most(void) {
    const volatile uint32_t *at = (const volatile uint32_t *)(board_guard + BOARD_GUARD);
    while (*at == BOARD_STACK_FILL) at++;
    return (int64_t)((uintptr_t)&_stack_top - (uintptr_t)at);
}
#endif /* ZENO_BOARD_READS_STACK */

/* The watchdog (decision 88.1): the chip's Watchdog Timer 0, on the
 * processor's clock. It raises its interrupt at its first time-out and
 * resets the chip at its second, so it is loaded with half the time,
 * rounded up: one that bites late is better than one that bites a
 * program that was fed. Its count is 32 bits, so the longest is twice
 * 2^32 - 1 ticks of 50 MHz. Once on, only a reset turns it off (the
 * data sheet, at WDTCTL). Its interrupt is never turned on in the NVIC:
 * nothing runs at the first time-out. */
#define ZENO_BOARD_WATCHDOG_LONGEST 171798691u /* microseconds */
#define BOARD_CLOCK_WATCHDOG BOARD_REGISTER(0x400FE100u) /* RCGC0, bit 3 */
#define BOARD_WATCHDOG_LOAD BOARD_REGISTER(0x40000000u)
#define BOARD_WATCHDOG_CONTROL BOARD_REGISTER(0x40000008u)
#define BOARD_WATCHDOG_CLEAR BOARD_REGISTER(0x4000000Cu)

static void zeno_board_watchdog_start(uint64_t microseconds) {
    uint64_t half = (microseconds * (BOARD_CLOCK_HZ / 1000u) + 1999u) / 2000u;
    BOARD_CLOCK_WATCHDOG |= 0x08u;
    (void)BOARD_CLOCK_WATCHDOG; /* its registers answer three clocks after */
    BOARD_WATCHDOG_LOAD = (uint32_t)(half > 0u ? half : 1u); /* a write starts the count again */
    BOARD_WATCHDOG_CONTROL = 3u; /* the interrupt, and the reset at the second time-out */
}

static void zeno_board_watchdog_feed(void) {
    BOARD_WATCHDOG_CLEAR = 1u; /* any write: the count starts again */
}

/* `restart()` (decision 87.2): what was sent goes out of every UART
 * first, then the processor asks the chip for a reset, as its reset pin
 * would. The storage outlasts it (see "Storage" above). Only a UART
 * whose clock is on is asked: on the chip, a read of one whose clock is
 * off is a bus fault (the data sheet, at RCGC1), and the board would
 * stop in `stuck` and never start again. QEMU does not show that. */
#define ZENO_BOARD_RESTARTS
#define BOARD_UART_BUSY 0x08u
#define BOARD_RESET_ASKED 0x05FA0004u /* the key, and SYSRESETREQ */

static void zeno_board_restart(void) {
    for (int port = 0; port < ZENO_SERIALS; port++) {
        if ((BOARD_CLOCK_UARTS & (1u << port)) == 0u) continue;
        while (BOARD_UART_FLAGS(board_uarts[port]) & BOARD_UART_BUSY) {
        }
    }
    BOARD_REGISTER(0xE000ED0Cu) = BOARD_RESET_ASKED;
    for (;;) {
    }
}
