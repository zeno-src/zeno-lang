/* What an LM3S6965 does before `main`, its clock, and its debugger.
 *
 * A chip has no system under the program. When it is switched on, the
 * processor reads two words from the start of the flash: where the
 * stack is, and where the first instruction is. Everything else is done
 * here: the variables are given their first values, a clock is started,
 * the first serial port is set up, and `main` is called.
 * `zeno build --board` compiles this file with the program
 * (docs/board-build.md).
 *
 * Nothing here asks the C library for anything: there is no `printf`,
 * no `exit` and no stream. What the program prints, it prints through
 * board.h. */

#include <stddef.h>
#include <stdint.h>

/* The linker script (link.ld) says where these are. */
extern uint32_t _stack_top, _data_in_flash, _data_start, _data_end, _bss_start, _bss_end;
extern char _heap_start, _heap_end;

int main(int count, char **words);

/* The SysTick timer every Cortex-M has: it counts down from RELOAD at
 * the speed of the processor, and interrupts when it gets to zero. */
#define SYSTICK_CONTROL (*(volatile uint32_t *)0xE000E010u)
#define SYSTICK_RELOAD (*(volatile uint32_t *)0xE000E014u)
#define SYSTICK_CURRENT (*(volatile uint32_t *)0xE000E018u)

/* The processor's clock, in Hz: the evaluation board's 8 MHz crystal
 * through the PLL (200 MHz) divided by 4, as start_the_crystal() below
 * sets it. The same number is on the same line of board.h. */
#define CLOCK_HZ 50000000u

/* Milliseconds since the reset: one more at each interrupt. 64 bits, so
 * that the clock does not go back to nothing after 49.7 days. */
static volatile uint64_t milliseconds;

/* The processor's Interrupt Control and State Register: its bit 26 says
 * that SysTick's interrupt is waiting to be taken (PENDSTSET). */
#define INTERRUPT_STATE (*(volatile uint32_t *)0xE000ED04u)
#define SYSTICK_WAITING (1u << 26)

static void every_millisecond(void) {
    milliseconds++;
}

/* The time since the reset, in milliseconds and millionths of one.
 * Interrupts are held off while the two counts are read, so that they
 * are read together. A millisecond that ended while they are held off
 * has not been counted yet, and SysTick's interrupt is waiting: it is
 * counted here, and SysTick read again, surely after it began the next.
 * Interrupts are left as they were found, so that this is right when it
 * is called with them held off.
 *
 * A reading is never below the last one given: that one is kept, and
 * given again. QEMU's SysTick shows its count begun again a little
 * before its interrupt waits, and a reading in between would be a
 * millisecond back; a real chip does both at once, and there this never
 * acts (decision 95.7). */
static uint64_t last_whole;
static uint32_t last_millionths;

void board_time(uint64_t *whole, uint32_t *millionths) {
    uint32_t held;
    __asm__ volatile("mrs %0, primask\n cpsid i" : "=r"(held)::"memory");
    uint64_t counted = milliseconds;
    uint32_t left = SYSTICK_CURRENT;
    if (INTERRUPT_STATE & SYSTICK_WAITING) {
        counted++;
        left = SYSTICK_CURRENT;
    }
    uint32_t part = (uint32_t)(((uint64_t)(CLOCK_HZ / 1000u - 1u - left) * 1000000u) / (CLOCK_HZ / 1000u));
    if (counted < last_whole || (counted == last_whole && part < last_millionths)) {
        counted = last_whole;
        part = last_millionths;
    }
    last_whole = counted;
    last_millionths = part;
    __asm__ volatile("msr primask, %0" ::"r"(held) : "memory");
    *whole = counted;
    *millionths = part;
}

/* Sleep until the next interrupt: at most a millisecond. */
void board_doze(void) {
    __asm__ volatile("wfi");
}

/* Semihosting: a breakpoint with the number 0xAB is a call to the
 * debugger that holds the board, or to QEMU, which answers as one.
 * (With no debugger on its pins a real chip stops at the breakpoint
 * with a fault. A board that runs alone would send its messages out of
 * a serial port and wait in a loop: two functions to change.) */
static int debugger(int what, void *with) {
    register int r0 __asm__("r0") = what;
    register void *r1 __asm__("r1") = with;
    __asm__ volatile("bkpt 0xAB" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}

#define DEBUGGER_WRITE_CHARACTER 0x03
#define DEBUGGER_EXIT 0x20
#define THE_PROGRAM_ENDED 0x20026

/* One character for whoever watches the board: the message of an
 * error, and a warning. */
void board_says(char one) {
    debugger(DEBUGGER_WRITE_CHARACTER, &one);
}

/* The program is over. The debugger is told how it ended, and QEMU
 * ends with that number. */
__attribute__((noreturn)) void board_stops(int status) {
    int said[2] = {THE_PROGRAM_ENDED, status};
    debugger(DEBUGGER_EXIT, said);
    for (;;) {
    }
}

/* Two things the C library asks of a system. Zeno's runtime no longer
 * comes here: it makes a number with a fraction into text by itself
 * (decision 53), and of the C library a Zeno program uses `memcpy`,
 * `strlen` and their like, which ask for nothing. These are for C that
 * a program brings with `import c`. Where nothing calls them the
 * linker leaves both out.
 *
 * The first is memory, for C that calls `malloc`: from the end of the
 * variables up to `_heap_end`, which link.ld says: the stack less what
 * the stack is given, or with `--stack` the end of the RAM. */

void *_sbrk(ptrdiff_t more) {
    static char *end = &_heap_start;
    if (end + more > &_heap_end) return (void *)-1;
    char *was = end;
    end += more;
    return was;
}

/* The second is what to do if the C library finds a fault in itself.
 * Its own answer is to print the place with `fprintf` and stop, which
 * would bring every stream of the C library into the program: 20 KB of
 * flash for a message nobody is meant to see. Here it stops. */
__attribute__((noreturn)) void __assert_func(const char *file, int line, const char *function, const char *what) {
    (void)file;
    (void)line;
    (void)function;
    (void)what;
    board_stops(1);
}

/* The first serial port, UART0, is where the program prints. Its two
 * pins are PA0 and PA1. */
#define CLOCK_UARTS (*(volatile uint32_t *)0x400FE104u)
#define CLOCK_PORTS (*(volatile uint32_t *)0x400FE108u)
#define PORT_A_OTHER_USE (*(volatile uint32_t *)0x40004420u)
#define PORT_A_DIGITAL (*(volatile uint32_t *)0x4000451Cu)
#define UART0_WHOLE (*(volatile uint32_t *)0x4000C024u)
#define UART0_FRACTION (*(volatile uint32_t *)0x4000C028u)
#define UART0_LINE (*(volatile uint32_t *)0x4000C02Cu)
#define UART0_CONTROL (*(volatile uint32_t *)0x4000C030u)
#define CONSOLE_BAUD 115200u

/* The system control registers that start the clock. */
#define SYSTEM_DEVICE (*(volatile uint32_t *)0x400FE000u)     /* DID0 */
#define SYSTEM_LDO (*(volatile uint32_t *)0x400FE034u)        /* LDOPCTL */
#define SYSTEM_RAW (*(volatile uint32_t *)0x400FE050u)        /* RIS */
#define SYSTEM_CLEAR (*(volatile uint32_t *)0x400FE058u)      /* MISC */
#define SYSTEM_CLOCK (*(volatile uint32_t *)0x400FE060u)      /* RCC */
#define SYSTEM_CLOCK_TWO (*(volatile uint32_t *)0x400FE070u)  /* RCC2 */
#define CLOCK_MAIN_OFF (1u << 0)      /* MOSCDIS */
#define CLOCK_SOURCE (3u << 4)        /* OSCSRC: 0 is the main oscillator */
#define CLOCK_CRYSTAL (0xFu << 6)     /* XTAL */
#define CLOCK_CRYSTAL_8_MHZ (0xEu << 6)
#define CLOCK_BYPASS (1u << 11)       /* the PLL left out */
#define CLOCK_PLL_OUT (1u << 12)      /* OEN, cleared with PWRDN */
#define CLOCK_PLL_OFF (1u << 13)      /* PWRDN */
#define CLOCK_USE_DIVIDER (1u << 22)  /* USESYSDIV */
#define CLOCK_DIVIDER (0xFu << 23)    /* SYSDIV: the PLL's 200 MHz over this + 1 */
#define CLOCK_TWO_USED (1u << 31)     /* USERCC2: RCC2 overrides RCC */
#define PLL_LOCKED (1u << 6)          /* PLLLRIS in RIS, cleared through MISC */

/* `turns` times three cycles of the processor: a subtraction and a
 * branch taken, in assembly so that no compiler changes the count. */
static void board_cycles(uint32_t turns) {
    __asm__ volatile("1: subs %0, %0, #1\n bne 1b" : "+r"(turns)::"cc");
}

/* The clock: from the oscillator inside the chip (12 MHz, 30%
 * uncertain) to the crystal of 8 MHz through the PLL, at 50 MHz. This
 * runs only after a reset, which puts these registers back as they
 * were (the PLL off).
 *
 * The data sheet could not be read when this was written. The order
 * and the numbers are those of TI's own library for this class of
 * chip (StellarisWare's SysCtlClockSet, and its examples for this
 * board), as they are known; the pages of the data sheet (spms144i)
 * they are to be read against are named at each step. Reading the
 * flash needs nothing at 50 MHz; USECRL (p. 275) is for writing it,
 * which this board never does. It has run only on QEMU, whose model
 * takes the divider and lets everything else pass. */
static void start_the_crystal(void) {
    /* RCC2 left to RCC (p. 200). */
    SYSTEM_CLOCK_TWO &= ~CLOCK_TWO_USED;
    /* Revision A2 runs its PLL reliably only with the LDO raised to
     * 2.75 V (LDOPCTL, p. 190; TI's examples for this board, and the
     * revision's errata). DID0's major and minor numbers say A2. */
    if ((SYSTEM_DEVICE & 0xFFFFu) == 0x0002u) SYSTEM_LDO = 0x1Bu;
    /* 1. The processor runs from the raw oscillator: no PLL, no divider
     * (RCC, p. 195; "Initialization and Configuration", p. 184). */
    uint32_t clock = SYSTEM_CLOCK;
    clock |= CLOCK_BYPASS;
    clock &= ~CLOCK_USE_DIVIDER;
    SYSTEM_CLOCK = clock;
    /* 2. The main oscillator on, and the time it takes to start
     * (TI's library waits so many turns): counted on the oscillator
     * inside the chip, since nothing else is running yet, and long
     * enough at its fastest. */
    clock &= ~CLOCK_MAIN_OFF;
    SYSTEM_CLOCK = clock;
    board_cycles(524288u);
    /* 3. The crystal's frequency (8 MHz, p. 195), the main oscillator
     * as the source, and the PLL on. */
    clock = (clock & ~(CLOCK_CRYSTAL | CLOCK_SOURCE)) | CLOCK_CRYSTAL_8_MHZ;
    clock &= ~(CLOCK_PLL_OFF | CLOCK_PLL_OUT);
    SYSTEM_CLEAR = PLL_LOCKED;
    SYSTEM_CLOCK = clock;
    /* 4. The divider: 200 MHz over 4 is 50 MHz, the most the chip runs
     * at (SYSDIV, p. 181). */
    clock = (clock & ~CLOCK_DIVIDER) | (3u << 23) | CLOCK_USE_DIVIDER;
    SYSTEM_CLOCK = clock;
    /* 5. The PLL is waited for (RIS, p. 191), then used. TI's library
     * stops waiting after 32768 looks; so does this. */
    for (uint32_t looks = 32768u; looks > 0u && (SYSTEM_RAW & PLL_LOCKED) == 0u; looks--) {}
    clock &= ~CLOCK_BYPASS;
    SYSTEM_CLOCK = clock;
    board_cycles(16u);
}

#ifdef ZENO_STACK_ROOM
/* `--stack N` puts the stack first in the RAM, so a stack past its room
 * reaches under the RAM. On the chip an access there is a bus fault; on
 * QEMU's machine it is not: a write is dropped and a read gives anything,
 * and only the processor's own push of a frame faults. So the memory
 * under the RAM is forbidden by the processor's MPU (ARMv7-M B3.5), and
 * any access to it faults on both, as the hard fault (board.h). */
#define MPU_CONTROL (*(volatile uint32_t *)0xE000ED94u)   /* MPU_CTRL */
#define MPU_REGION (*(volatile uint32_t *)0xE000ED98u)    /* MPU_RNR */
#define MPU_BASE (*(volatile uint32_t *)0xE000ED9Cu)      /* MPU_RBAR */
#define MPU_ATTRIBUTES (*(volatile uint32_t *)0xE000EDA0u) /* MPU_RASR */

static void forbid_under_the_ram(void) {
    /* Region 0, at the 256 MB under the RAM: 0x10000000 to 0x1FFFFFFF.
     * Its base is a multiple of its size, as a region's must be. */
    MPU_REGION = 0;
    MPU_BASE = 0x10000000u;
    /* XN (bit 28): nothing runs from it. AP 000 (bits 26 to 24): no
     * access at all. SIZE 27 (bits 5 to 1): 2 to the power 28 bytes.
     * ENABLE (bit 0). */
    MPU_ATTRIBUTES = (1u << 28) | (27u << 1) | 1u;
    /* PRIVDEFENA (bit 2): everywhere else is as it was without the MPU.
     * ENABLE (bit 0). HFNMIENA (bit 1) stays off, so that the hard
     * fault's own handler is not held to the region. MemManage is not
     * switched on in SHCSR: its fault is taken as the hard fault. */
    MPU_CONTROL = (1u << 2) | 1u;
    __asm__ volatile("dsb\n isb" ::: "memory");
}
#endif

static void reset(void) {
#ifdef ZENO_STACK_ROOM
    forbid_under_the_ram();
#endif
    /* The first values of the variables are in flash; the variables are in RAM. */
    uint32_t *from = &_data_in_flash;
    for (uint32_t *to = &_data_start; to < &_data_end; to++) *to = *from++;
    for (uint32_t *to = &_bss_start; to < &_bss_end; to++) *to = 0;

    start_the_crystal();
    SYSTICK_RELOAD = CLOCK_HZ / 1000u - 1u; /* a tick a millisecond: BOARD_TICK_MICROS in board.h */
    SYSTICK_CURRENT = 0;
    SYSTICK_CONTROL = 7; /* on, with its interrupt, at the processor's speed */

    /* UART0 and port A get their clocks, the two pins are handed to
     * the UART, and it is set to 8 bits, no parity, one stop bit. The
     * speed is a divisor of the clock, in sixty-fourths. */
    CLOCK_UARTS |= 1u;
    CLOCK_PORTS |= 1u;
    PORT_A_OTHER_USE |= 3u;
    PORT_A_DIGITAL |= 3u;
    uint32_t divisor = (CLOCK_HZ * 4u + CONSOLE_BAUD / 2u) / CONSOLE_BAUD;
    UART0_CONTROL = 0;
    UART0_WHOLE = divisor / 64u;
    UART0_FRACTION = divisor % 64u;
    UART0_LINE = 0x60; /* 8 bits, one byte held at a time */
    UART0_CONTROL = 0x301; /* on, sending and receiving */

    /* Nobody types words after the name of a program on a board. */
    static char name[] = "program";
    static char *words[] = {name, NULL};
    board_stops(main(1, words));
}

/* A fault, or an interrupt nothing here asked for: stop where it can be found. */
static void stuck(void) {
    for (;;) {
    }
}

/* The hard fault is `stuck`, unless a program built with `--stack`
 * brings its own from the board's header: a stack past its room. */
void board_hard_fault(void) __attribute__((weak, alias("stuck")));

/* The table the processor reads: the stack, the reset, the faults, and
 * the interrupts of the processor itself. SysTick is the sixteenth. */
__attribute__((section(".vectors"), used)) static void (*const vectors[16])(void) = {
    (void (*)(void))&_stack_top,
    reset,
    stuck, /* NMI */
    board_hard_fault, /* hard fault: stuck, unless the board's header has its own (decision 99.8) */
    stuck, /* memory fault */
    stuck, /* bus fault */
    stuck, /* usage fault */
    0,
    0,
    0,
    0,
    stuck, /* SVCall */
    stuck, /* debug monitor */
    0,
    stuck, /* PendSV */
    every_millisecond,
};
