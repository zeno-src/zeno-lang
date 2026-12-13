/* What the STM32U585 of an Arduino UNO Q does before `main`, its
 * clock, and how a program ends.
 *
 * When the chip is switched on or reset, the processor reads two words
 * from the start of the flash: where the stack is, and where the first
 * instruction is. Everything else is done here: the float unit is
 * switched on, the variables are given their first values, the pins of
 * port G are given their power, a clock is started, and `main` is
 * called. `zeno build --board` compiles this file with the program
 * (docs/board-build.md).
 *
 * Nothing here asks the C library for anything: there is no `printf`,
 * no `exit` and no stream. What the program prints, it prints through
 * board.h. Every address and bit here is from ST's reference manual of
 * the chip (RM0456); docs/board-uno-q.md says how they were checked. */

#include <stddef.h>
#include <stdint.h>

/* The linker script (link.ld) says where these are. */
extern uint32_t _stack_top, _data_in_flash, _data_start, _data_end, _bss_start, _bss_end;
extern char _heap_start, _heap_end;

int main(int count, char **words);

#define REGISTER(address) (*(volatile uint32_t *)(address))

/* The processor's own registers, the same on every Cortex-M33. */
#define SYSTICK_CONTROL REGISTER(0xE000E010u)
#define SYSTICK_RELOAD REGISTER(0xE000E014u)
#define SYSTICK_CURRENT REGISTER(0xE000E018u)
#define INTERRUPT_STATE REGISTER(0xE000ED04u)   /* ICSR */
#define SYSTICK_WAITING (1u << 26)              /* ICSR.PENDSTSET */
#define COPROCESSOR_ACCESS REGISTER(0xE000ED88u) /* CPACR */

/* The chip's clocks and power. */
#define RCC_AHB2ENR1 REGISTER(0x46020C8Cu)
#define RCC_AHB3ENR REGISTER(0x46020C94u)
#define PWR_SVMCR REGISTER(0x46020810u)
#define PORT_H 0x42021C00u
#define PORT_MODE(port) REGISTER((port) + 0x00u)
#define PORT_SET_RESET(port) REGISTER((port) + 0x18u)

/* The processor's clock, in Hz. After a reset the STM32U585 runs on
 * its own oscillator (MSIS) at 4 MHz, and this board leaves it there:
 * no PLL, no change of voltage, no wait in reading the flash. A faster
 * clock is a change to this line, the same line of board.h, and the
 * setting of the PLL here. */
#define CLOCK_HZ 4000000u
#define TICKS_PER_MILLISECOND (CLOCK_HZ / 1000u)

/* Milliseconds since the reset: one more at each interrupt. 64 bits,
 * so that the clock does not go back to zero after 49 days. */
static volatile uint64_t milliseconds;

static void every_millisecond(void) {
    milliseconds++;
}

/* Microseconds since the reset. Interrupts are held off while the two
 * counts are read, so that they are read together; a millisecond that
 * ended while they were held off is counted here. */
uint64_t board_micros(void) {
    uint32_t held;
    __asm__ volatile("mrs %0, primask\n cpsid i" : "=r"(held)::"memory");
    uint64_t whole = milliseconds;
    uint32_t left = SYSTICK_CURRENT;
    if (INTERRUPT_STATE & SYSTICK_WAITING) {
        whole++;
        left = SYSTICK_CURRENT;
    }
    __asm__ volatile("msr primask, %0" ::"r"(held) : "memory");
    return whole * 1000u + (TICKS_PER_MILLISECOND - 1u - left) / (TICKS_PER_MILLISECOND / 1000u);
}

/* Sleep until the next interrupt: at most a millisecond. */
void board_doze(void) {
    __asm__ volatile("wfi");
}

/* The program is over. A program that ended well leaves the LEDs as
 * they are; one that ended with any other number lights the red of
 * the first RGB LED (LED3, on PH10, lit by a low pin), so that the
 * board shows it with nobody watching its serial port. Then the chip
 * sleeps; the reset button, or a new program, starts it again. */
__attribute__((noreturn)) void board_stops(int status) {
    if (status != 0) {
        RCC_AHB2ENR1 |= 1u << 7; /* port H's clock */
        PORT_SET_RESET(PORT_H) = 1u << (10 + 16); /* PH10 low */
        PORT_MODE(PORT_H) = (PORT_MODE(PORT_H) & ~(3u << 20)) | (1u << 20); /* PH10 an output */
    }
    __asm__ volatile("cpsid i");
    for (;;) {
        __asm__ volatile("wfi");
    }
}

/* Two things the C library asks of a system, for C that a program
 * brings with `import c`. Where nothing calls them the linker leaves
 * both out. The first is memory, for C that calls `malloc`: from the
 * end of the variables up to `_heap_end`, which link.ld says: the stack less what
 * the stack is given, or with `--stack` the end of the RAM. */

void *_sbrk(ptrdiff_t more) {
    static char *end = &_heap_start;
    if (end + more > &_heap_end) return (void *)-1;
    char *was = end;
    end += more;
    return was;
}

/* The second is what to do if the C library finds a fault in itself:
 * stop, rather than bring in `fprintf` to say where. */
__attribute__((noreturn)) void __assert_func(const char *file, int line, const char *function, const char *what) {
    (void)file;
    (void)line;
    (void)function;
    (void)what;
    board_stops(1);
}

static void reset(void) {
    /* The float unit first, before any code that might use it. */
    COPROCESSOR_ACCESS |= 0xFu << 20;
    __asm__ volatile("dsb\n isb" ::: "memory");

    /* The first values of the variables are in flash; the variables are in RAM. */
    uint32_t *from = &_data_in_flash;
    for (uint32_t *to = &_data_start; to < &_data_end; to++) *to = *from++;
    for (uint32_t *to = &_bss_start; to < &_bss_end; to++) *to = 0;

    /* Pins PG2 to PG15 have a supply of their own (VDDIO2), and the
     * chip keeps them cut off until it is told that the supply is
     * there. The first serial port, the one to the board's Linux side,
     * is on PG7 and PG8. */
    RCC_AHB3ENR |= 1u << 2;  /* the power controller's clock */
    (void)RCC_AHB3ENR;       /* wait for it to start */
    PWR_SVMCR |= 1u << 29;   /* IO2SV: VDDIO2 is there */

    SYSTICK_RELOAD = TICKS_PER_MILLISECOND - 1u; /* a tick a millisecond: BOARD_TICK_MICROS in board.h */
    SYSTICK_CURRENT = 0;
    SYSTICK_CONTROL = 7; /* on, with its interrupt, at the processor's speed */

    /* Nobody types words after the name of a program on a board. */
    static char name[] = "program";
    static char *words[] = {name, NULL};
    board_stops(main(1, words));
}

/* A fault, or an interrupt nothing here asked for: stop where a
 * debugger can find it. */
static void stuck(void) {
    for (;;) {
    }
}

/* The hard fault is `stuck`, unless a program built with `--stack`
 * brings its own from the board's header: a stack past its room. */
void board_hard_fault(void) __attribute__((weak, alias("stuck")));

/* The table the processor reads: the stack, the reset, the faults, and
 * the interrupts of the processor itself. SysTick is the sixteenth.
 * None of the chip's own interrupts is switched on, so the table stops
 * there. */
__attribute__((section(".vectors"), used)) static void (*const vectors[16])(void) = {
    (void (*)(void))&_stack_top,
    reset,
    stuck, /* NMI */
    board_hard_fault, /* hard fault: stuck, unless the board's header has its own (decision 99.8) */
    stuck, /* memory fault */
    stuck, /* bus fault */
    stuck, /* usage fault */
    stuck, /* secure fault */
    0,
    0,
    0,
    stuck, /* SVCall */
    stuck, /* debug monitor */
    0,
    stuck, /* PendSV */
    every_millisecond,
};
