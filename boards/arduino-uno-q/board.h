/* The Arduino UNO Q's microcontroller, an STM32U585, under a Zeno
 * program.
 *
 * `zeno build --board boards/arduino-uno-q` puts this file between the
 * program and the chip (docs/board.md has the list of functions a
 * board supplies, and what each must do). Everything here is a
 * register of the chip, from ST's reference manual (RM0456), and the
 * wiring of the board, from Arduino's and Zephyr's descriptions of it.
 *
 * The pins. The chip has nine ports of sixteen pins, A to I, and a
 * Zeno program numbers them in that order: pin 16 * port + bit.
 *
 *       0 to  15   PA0 to PA15       80 to  95   PF0 to PF15
 *      16 to  31   PB0 to PB15       96 to 111   PG0 to PG15
 *      32 to  47   PC0 to PC15      112 to 127   PH0 to PH15
 *      48 to  63   PD0 to PD15      128 to 143   PI0 to PI15
 *      64 to  79   PE0 to PE15
 *
 * The numbers printed on the board's header are Arduino's, not the
 * chip's. In Zeno's numbers:
 *
 *      D0  23 (PB7)    D5  11 (PA11)   D10 25 (PB9)    A0  4 (PA4)
 *      D1  22 (PB6)    D6  17 (PB1)    D11 31 (PB15)   A1  5 (PA5)
 *      D2  19 (PB3)    D7  18 (PB2)    D12 30 (PB14)   A2  6 (PA6)
 *      D3  16 (PB0)    D8  20 (PB4)    D13 29 (PB13)   A3  7 (PA7)
 *      D4  12 (PA12)   D9  24 (PB8)    D20 27 (PB11)   A4 33 (PC1)
 *                                      D21 26 (PB10)   A5 32 (PC0)
 *
 * The LED. To a Zeno program the LED is always pin 13. Here it is the
 * green of the first RGB LED (LED3, on PH11), and `led.on()` lights
 * it. (PA13, which the table gives that number, is one of the two pins
 * the board's Linux side programs the chip through, and a program must
 * not touch it.) The six colours of the two RGB LEDs are pins 122 to
 * 127 (PH10 to PH15: LED3 red, green, blue, LED4 red, green, blue),
 * and each of those is lit by a LOW pin: as pin numbers, `off()` lights
 * them. Pin 14 (PA14) is the other programming pin; leave it alone too.
 *
 * The serial ports.
 *   `serial(0, ...)` is LPUART1 (PG7 sends, PG8 receives), wired to
 *       the board's Linux side, where it is /dev/ttyHS1. `print` goes
 *       here too, at 115200 baud until the program opens the port at
 *       another speed.
 *   `serial(1, ...)` is USART1, on the header's D1 (sends) and D0
 *       (receives).
 *   `serial(2, ...)` is USART3, on D21 (sends) and D20 (receives).
 * Each is 8 bits, no parity, one stop bit, and holds up to 8 bytes
 * that came in before the program read them. A byte that comes in
 * when 8 are waiting is lost.
 *
 * There is no analog pin, PWM pin or interrupt here yet: a program
 * that asks for one is not built for this board. */

/* This board prints, warns, reads and stops itself (decision 52). */
#define ZENO_BOARD_PRINTS

/* startup.c */
uint64_t board_micros(void);
void board_doze(void);
__attribute__((noreturn)) void board_stops(int status);

/* The speed of the processor, as in startup.c. */
#define BOARD_CLOCK_HZ 4000000u

/* SysTick's period: startup.c sets its reload to a millisecond. A doze
 * ends at the next interrupt, so it lasts at most this long. */
#define BOARD_TICK_MICROS 1000u

#define BOARD_REGISTER(address) (*(volatile uint32_t *)(address))

/* A port or a serial port does nothing until it is given a clock. */
#define BOARD_RCC_APB1ENR1 BOARD_REGISTER(0x46020C9Cu)
#define BOARD_RCC_AHB2ENR1 BOARD_REGISTER(0x46020C8Cu)
#define BOARD_RCC_APB2ENR BOARD_REGISTER(0x46020CA4u)
#define BOARD_RCC_APB3ENR BOARD_REGISTER(0x46020CA8u)

/* ------------------------------------------------------------------ Pins */

#define ZENO_PINS 144

/* The registers of a port, from where the port begins. */
#define BOARD_PORT(index) (0x42020000u + 0x400u * (uint32_t)(index))
#define BOARD_PIN_MODE(port) BOARD_REGISTER((port) + 0x00u)
#define BOARD_PIN_PULL(port) BOARD_REGISTER((port) + 0x0Cu)
#define BOARD_PIN_LEVEL_IN(port) BOARD_REGISTER((port) + 0x10u)
#define BOARD_PIN_LEVEL_OUT(port) BOARD_REGISTER((port) + 0x14u)
#define BOARD_PIN_SET_RESET(port) BOARD_REGISTER((port) + 0x18u)
#define BOARD_PIN_OTHER_LOW(port) BOARD_REGISTER((port) + 0x20u)
#define BOARD_PIN_OTHER_HIGH(port) BOARD_REGISTER((port) + 0x24u)

/* Two bits for each pin say what it is. */
#define BOARD_MODE_INPUT 0u
#define BOARD_MODE_OUTPUT 1u
#define BOARD_MODE_OTHER 2u

/* The LED is PH11, lit by a low pin. */
#define BOARD_LED_PIN (7 * 16 + 11)

/* Where a pin is: its port, with the port's clock on, and its bit. */
static uint32_t board_pin(int pin, int *bit) {
    BOARD_RCC_AHB2ENR1 |= 1u << (pin / 16);
    (void)BOARD_RCC_AHB2ENR1; /* the clock starts before the port is touched */
    *bit = pin % 16;
    return BOARD_PORT(pin / 16);
}

static void board_pin_mode(uint32_t port, int bit, uint32_t mode) {
    BOARD_PIN_MODE(port) = (BOARD_PIN_MODE(port) & ~(3u << (2 * bit))) | (mode << (2 * bit));
}

static void board_pin_level(int pin, bool level) {
    int bit;
    uint32_t port = board_pin(pin, &bit);
    /* The level is set first, and only then is the pin made an output,
     * so that it never drives a level nobody asked for. */
    BOARD_PIN_SET_RESET(port) = level ? 1u << bit : 1u << (bit + 16);
    board_pin_mode(port, bit, BOARD_MODE_OUTPUT);
}

/* A pin handed to one of the chip's parts (a serial port): which part
 * is a number from the data sheet, four bits for each pin. */
static void board_pin_other(int pin, uint32_t which) {
    int bit;
    uint32_t port = board_pin(pin, &bit);
    if (bit < 8) {
        BOARD_PIN_OTHER_LOW(port) = (BOARD_PIN_OTHER_LOW(port) & ~(15u << (4 * bit))) | (which << (4 * bit));
    } else {
        BOARD_PIN_OTHER_HIGH(port) = (BOARD_PIN_OTHER_HIGH(port) & ~(15u << (4 * (bit - 8)))) | (which << (4 * (bit - 8)));
    }
    board_pin_mode(port, bit, BOARD_MODE_OTHER);
}

static void zeno_board_write(int pin, bool level) {
    if (pin == ZENO_LED) {
        board_pin_level(BOARD_LED_PIN, !level);
    } else {
        board_pin_level(pin, level);
    }
}

/* A pin is read where it is: the level on it. The LED is read as what
 * the program last told it, and as off until the program has told it
 * anything, so that the first `led.toggle()` lights it. (Before that
 * its pin is not driven at all, and the LED is dark.) */
static bool zeno_board_read(int pin) {
    int bit;
    if (pin == ZENO_LED) {
        uint32_t port = board_pin(BOARD_LED_PIN, &bit);
        bool driven = ((BOARD_PIN_MODE(port) >> (2 * bit)) & 3u) == BOARD_MODE_OUTPUT;
        return driven && (BOARD_PIN_LEVEL_OUT(port) & (1u << bit)) == 0u;
    }
    uint32_t port = board_pin(pin, &bit);
    return (BOARD_PIN_LEVEL_IN(port) & (1u << bit)) != 0u;
}

/* An input: nothing pulls it (0), or the chip's own pull-up (1) or
 * pull-down (2) does. */
static void zeno_board_input(int pin, int pull) {
    if (pin == ZENO_LED) pin = BOARD_LED_PIN;
    int bit;
    uint32_t port = board_pin(pin, &bit);
    BOARD_PIN_PULL(port) = (BOARD_PIN_PULL(port) & ~(3u << (2 * bit))) | ((uint32_t)pull << (2 * bit));
    board_pin_mode(port, bit, BOARD_MODE_INPUT);
}

/* ------------------------------------------------------------- The clock */

/* The clock is whole: microseconds since the reset, from SysTick
 * (startup.c). The runtime makes the clock in milliseconds from it
 * (docs/board.md), so this board gives only these two. */
#define ZENO_BOARD_MICROS

static uint64_t zeno_board_micros(void) {
    return board_micros();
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

static const uint32_t board_uarts[ZENO_SERIALS] = {0x46002400u, 0x40013800u, 0x40004800u};

#define BOARD_UART_CONTROL_1(uart) BOARD_REGISTER((uart) + 0x00u)
#define BOARD_UART_CONTROL_3(uart) BOARD_REGISTER((uart) + 0x08u)
#define BOARD_UART_SPEED(uart) BOARD_REGISTER((uart) + 0x0Cu)
#define BOARD_UART_STATE(uart) BOARD_REGISTER((uart) + 0x1Cu)
#define BOARD_UART_IN(uart) BOARD_REGISTER((uart) + 0x24u)
#define BOARD_UART_OUT(uart) BOARD_REGISTER((uart) + 0x28u)
#define BOARD_UART_SOMETHING_IN (1u << 5) /* ISR.RXFNE */
#define BOARD_UART_ROOM (1u << 7)         /* ISR.TXFNF */

/* Whether `print` has opened port 0 yet. */
static bool board_console_open;

static void board_uart_send(uint32_t uart, const char *bytes, size_t count) {
    for (size_t i = 0; i < count; i++) {
        while ((BOARD_UART_STATE(uart) & BOARD_UART_ROOM) == 0u) {
        }
        BOARD_UART_OUT(uart) = (uint32_t)(unsigned char)bytes[i];
    }
}

/* The next byte, after waiting for it: a serial port has no end. */
static int board_uart_next(uint32_t uart) {
    while ((BOARD_UART_STATE(uart) & BOARD_UART_SOMETHING_IN) == 0u) board_doze();
    return (int)(BOARD_UART_IN(uart) & 0xFFu);
}

/* The port gets its clock, its two pins, and its speed. The speed is a
 * divisor of the processor's clock: in 256ths for LPUART1, whole for
 * the other two. At 4 MHz that is 300 to 1,333,333 baud on port 0, and
 * 300 to 250,000 on ports 1 and 2. 8 bits, no parity, one stop bit;
 * the queue of 8 bytes on, and a byte that finds it full is dropped
 * without stopping the port. */
static void zeno_board_serial_open(int port, double baud) {
    uint32_t uart = board_uarts[port];
    uint32_t divisor;
    if (port == 0) {
        BOARD_RCC_APB3ENR |= 1u << 6;
        (void)BOARD_RCC_APB3ENR;
        board_pin_other(6 * 16 + 7, 8); /* PG7 sends */
        board_pin_other(6 * 16 + 8, 8); /* PG8 receives */
        /* PG6 is this port's "ready to receive" to the Linux side: held
         * low, it says always ready. */
        board_pin_level(6 * 16 + 6, false);
        divisor = (uint32_t)((double)BOARD_CLOCK_HZ * 256.0 / baud + 0.5);
        board_console_open = true;
    } else if (port == 1) {
        BOARD_RCC_APB2ENR |= 1u << 14;
        (void)BOARD_RCC_APB2ENR;
        board_pin_other(1 * 16 + 6, 7); /* PB6 sends (D1) */
        board_pin_other(1 * 16 + 7, 7); /* PB7 receives (D0) */
        divisor = (uint32_t)((double)BOARD_CLOCK_HZ / baud + 0.5);
    } else {
        BOARD_RCC_APB1ENR1 |= 1u << 18;
        (void)BOARD_RCC_APB1ENR1;
        board_pin_other(1 * 16 + 10, 7); /* PB10 sends (D21) */
        board_pin_other(1 * 16 + 11, 7); /* PB11 receives (D20) */
        divisor = (uint32_t)((double)BOARD_CLOCK_HZ / baud + 0.5);
    }
    BOARD_UART_CONTROL_1(uart) = 0;
    BOARD_UART_SPEED(uart) = divisor;
    BOARD_UART_CONTROL_3(uart) = 1u << 12;                        /* OVRDIS */
    BOARD_UART_CONTROL_1(uart) = (1u << 29) | (1u << 3) | (1u << 2) | 1u; /* FIFOEN, TE, RE, UE */
}

static void zeno_board_serial_write(int port, const uint8_t *bytes, size_t count) {
    board_uart_send(board_uarts[port], (const char *)bytes, count);
}

static bool zeno_board_serial_ready(int port) {
    return (BOARD_UART_STATE(board_uarts[port]) & BOARD_UART_SOMETHING_IN) != 0u;
}

static int zeno_board_serial_read(int port) {
    return board_uart_next(board_uarts[port]);
}

/* ------------------------------------------- Printing, reading, stopping */

static void board_console(void) {
    if (!board_console_open) zeno_board_serial_open(0, 115200.0);
}

/* What the program prints goes out of port 0, to the Linux side. */
static void zeno_board_print(const char *bytes, size_t count) {
    board_console();
    board_uart_send(board_uarts[0], bytes, count);
}

/* The board has one wire to whoever watches it: a warning, and the
 * message of the error that stops the program, go the same way. */
static void zeno_board_warn(const char *bytes, size_t count) {
    zeno_board_print(bytes, count);
}

/* What is typed comes in on port 0. */
static int zeno_board_typed(void) {
    board_console();
    return board_uart_next(board_uarts[0]);
}

/* Before it stops, the board lets the last byte leave the port. */
static void zeno_board_stop(int status) {
    if (board_console_open) {
        while ((BOARD_UART_STATE(board_uarts[0]) & (1u << 6)) == 0u) { /* ISR.TC */
        }
    }
    board_stops(status);
}

/* ------------------------------------------------------------- The stack */

/* The stack's deepest (decision 99.5), only in a program that reads its
 * stack (`memory.stack_most()`, `memory.stack_size()`): the runtime
 * says ZENO_BOARD_READS_STACK before it reads this file. And the stop of
 * a stack past its room (decision 99.8), only in a program built with
 * `--stack N`: the compiler says ZENO_STACK_ROOM. A program with
 * neither has none of this in its flash.
 *
 * Without `--stack` the stack grows down from the top of the RAM
 * towards the variables, and above them whatever C's `malloc` took
 * (startup.c's `_sbrk`, for C a program brings): the floor is
 * `_sbrk(0)`, and nothing stops a stack that goes past it. With
 * `--stack N` the stack's room is the first N bytes of the RAM, under
 * the variables (link.ld): its floor is the start of the RAM, and below
 * that there is no memory, so a stack past its room faults at the first
 * word it writes there, whatever the size of the frame. */
#if defined(ZENO_BOARD_READS_STACK) || defined(ZENO_STACK_ROOM)
extern uint32_t _stack_top;
#endif

#ifdef ZENO_BOARD_READS_STACK
#define ZENO_BOARD_STACK

void *_sbrk(ptrdiff_t more);
extern char _heap_start;

#define BOARD_STACK_FILL 0x5A5A5A5Au

/* The lowest word the stack may use. Without `--stack`, `_sbrk(0)`: the
 * end of the variables and of what `malloc` took. `_sbrk` says no, -1,
 * when the variables already end past `_heap_end`, which a large `--pool`
 * may do while it leaves the stack its least room (link.ld): then
 * `malloc` never had memory, and the floor is the end of the variables. */
static uintptr_t board_stack_floor(void) {
#ifdef ZENO_STACK_ROOM
    return (uintptr_t)&_stack_top - (uintptr_t)ZENO_STACK_ROOM;
#else
    void *end = _sbrk(0);
    uintptr_t floor = end == (void *)-1 ? (uintptr_t)&_heap_start : (uintptr_t)end;
    return (floor + 3u) & ~(uintptr_t)3u;
#endif
}

/* The first thing `main` does: the room between the floor and the
 * stack pointer is filled with a pattern, a word at a time. The words
 * are `volatile`, so that the C compiler does not make the loop a call
 * to `memset`, whose own frame would be below the stack pointer, in the
 * room it fills. */
static void zeno_board_stack_start(void) {
    uint32_t *here;
    __asm__ volatile("mov %0, sp" : "=r"(here));
    for (volatile uint32_t *at = (uint32_t *)board_stack_floor(); at < here; at++) *at = BOARD_STACK_FILL;
}

static int64_t zeno_board_stack_size(void) {
    return (int64_t)((uintptr_t)&_stack_top - board_stack_floor());
}

/* The deepest the stack went: a look up from the floor to the first
 * word that is no longer the pattern. A reading equal to the size means
 * the stack reached its floor; only `--stack` stops it there. */
static int64_t zeno_board_stack_most(void) {
    const volatile uint32_t *at = (const volatile uint32_t *)board_stack_floor();
    const volatile uint32_t *top = (const volatile uint32_t *)&_stack_top;
    while (at < top && *at == BOARD_STACK_FILL) at++;
    return (int64_t)((uintptr_t)&_stack_top - (uintptr_t)at);
}
#endif /* ZENO_BOARD_READS_STACK */

#ifdef ZENO_STACK_ROOM
/* The stack went past its room: what is left of it cannot be trusted,
 * so the handler below has put the stack pointer back at its top before
 * this is called. */
__attribute__((noreturn, used)) static void board_stack_past(void) {
    char line[64] = "error: the stack went past its room: it is ";
    size_t count = 43;
    char digits[12];
    int many = 0;
    for (uint32_t room = (uint32_t)ZENO_STACK_ROOM; many == 0 || room > 0; room /= 10u) {
        digits[many++] = (char)('0' + room % 10u);
    }
    while (many > 0) line[count++] = digits[--many];
    const char *end = " bytes\n";
    while (*end) line[count++] = *end++;
    zeno_board_warn(line, count);
    zeno_board_stop(1);
    for (;;) {
    }
}

/* ZENO_STACK_ROOM, as text in the handler's instructions. */
#define BOARD_STACK_WORD(bytes) #bytes
#define BOARD_STACK_TEXT(bytes) BOARD_STACK_WORD(bytes)

/* A fault that is not the stack's: stuck, as startup.c's own is. */
__attribute__((used)) static void board_fault_stuck(void) {
    for (;;) {
    }
}

/* The hard fault, in place of startup.c's (its table names
 * `board_hard_fault`, weak). A write below the start of the RAM is a
 * bus fault, and with bus faults not switched on in SHCSR it is taken
 * as a hard fault, with its bits in BFSR (0xE000ED29; ARMv7-M B3.2.15,
 * the same on the UNO Q's ARMv8-M). It is the stack's when STKERR (bit
 * 4) says the processor's own push of a frame faulted, or when the
 * stack pointer is within 256 bytes of the start of the RAM, or below
 * it. Not by the address in BFAR: on the chip a write may go through
 * the write buffer and fault later, with no address kept. The stack
 * pointer is put back at the top of the stack's room before anything is
 * called, for the stack pointer may be below the RAM. Anything else
 * stops where it did. */
__attribute__((naked, used)) void board_hard_fault(void) {
    __asm__ volatile(
        "ldr r0, =0xE000ED29\n"
        "ldrb r0, [r0]\n"
        "cmp r0, #0\n"
        "beq 2f\n"
        "tst r0, #0x10\n"
        "bne 1f\n"
        "ldr r0, =_stack_top - " BOARD_STACK_TEXT(ZENO_STACK_ROOM) " + 256\n"
        "cmp sp, r0\n"
        "bls 1f\n"
        "2:\n"
        "b board_fault_stuck\n"
        "1:\n"
        "ldr r0, =_stack_top\n"
        "mov sp, r0\n"
        "b board_stack_past\n");
}
#endif /* ZENO_STACK_ROOM */
