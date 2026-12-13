/* Where the parts of a program go in the memory of the LM3S6965, the
 * chip of the board QEMU calls `lm3s6965evb`: 256 KB of flash from
 * address 0, and 64 KB of RAM from 0x20000000.
 *
 * The names that start with an underscore are read by startup.c (what
 * to copy and what to clear before `main`) and by system.c (where the
 * C library's own memory may grow). */

MEMORY {
    FLASH (rx)  : ORIGIN = 0x00000000, LENGTH = 256K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 64K
}

/* `zeno build --stack N` gives the linker `_zeno_stack` (decision 99.8):
 * then the stack's room is the first N bytes of the RAM, under the
 * variables, and a stack that goes past it goes past the start of the
 * RAM, where there is no memory, and faults at once. Without it the
 * stack starts at the end of the RAM and grows down towards the
 * variables, as it always did. */
_zeno_stack_room = DEFINED(_zeno_stack) ? _zeno_stack : 0;
_stack_top = _zeno_stack_room ? ORIGIN(RAM) + _zeno_stack_room : ORIGIN(RAM) + LENGTH(RAM);

/* Where C's `malloc` may grow to (startup.c's `_sbrk`): with `--stack`
 * the end of the RAM; without, the stack less 8192 bytes. */
_heap_end = _zeno_stack_room ? ORIGIN(RAM) + LENGTH(RAM) : _stack_top - 8192;

/* The least the stack is given: what is between the variables (the
 * pool among them) and the top of the RAM must be at least this, or
 * the program is refused when it is built (docs/memory-readings.md).
 * With `--stack` the stack has its own room, and this is not asked. */
_stack_least = 4096;

SECTIONS {
    /* The code and the constants stay in flash. The table of vectors
     * must be the first thing there: the processor reads its first
     * stack pointer and the address of its first instruction from it.
     * The processor's own sixteen are 0x40 bytes. */
    .vectors : {
        KEEP(*(.vectors))
    } > FLASH

    /* The chip's own interrupts, each piece of their table where the
     * processor looks for it, and only in a program that asks for it
     * (board.h): the ports A to E, UART0 and UART1, the ports F and G,
     * UART2. */
    .vectors.pins.low 0x40 : { *(.vectors.pins.low) } > FLASH
    .vectors.uarts.low 0x54 : { *(.vectors.uarts.low) } > FLASH
    .vectors.pins.high 0xB8 : { *(.vectors.pins.high) } > FLASH
    .vectors.uarts.high 0xC4 : { *(.vectors.uarts.high) } > FLASH

    /* A piece is all of its slots or none: one that had more or fewer
     * would put a handler where another interrupt looks. */
    ASSERT(SIZEOF(.vectors.pins.low) == 0 || SIZEOF(.vectors.pins.low) == 0x14, "board.h: the ports A to E are five slots")
    ASSERT(SIZEOF(.vectors.uarts.low) == 0 || SIZEOF(.vectors.uarts.low) == 0x8, "board.h: UART0 and UART1 are two slots")
    ASSERT(SIZEOF(.vectors.pins.high) == 0 || SIZEOF(.vectors.pins.high) == 0x8, "board.h: the ports F and G are two slots")
    ASSERT(SIZEOF(.vectors.uarts.high) == 0 || SIZEOF(.vectors.uarts.high) == 0x4, "board.h: UART2 is one slot")

    /* The code starts after the last piece that is there, or right
     * after the processor's sixteen when none is. */
    .text (SIZEOF(.vectors.uarts.high) ? 0xC8 : SIZEOF(.vectors.pins.high) ? 0xC0 : SIZEOF(.vectors.uarts.low) ? 0x5C : SIZEOF(.vectors.pins.low) ? 0x54 : 0x40) : {
        *(.text*)
        *(.rodata*)
        . = ALIGN(4);
    } > FLASH

    .ARM.exidx : {
        *(.ARM.exidx*)
    } > FLASH

    /* The stack's room, first in the RAM, only with `--stack`. */
    .stack (NOLOAD) : {
        . = . + _zeno_stack_room;
    } > RAM

    /* Variables that start with a value: the values are kept in flash,
     * and startup.c copies them into RAM. */
    _data_in_flash = LOADADDR(.data);
    .data : {
        _data_start = .;
        *(.data*)
        . = ALIGN(4);
        _data_end = .;
    } > RAM AT > FLASH

    /* Variables that start at zero: startup.c clears them. */
    .bss : {
        _bss_start = .;
        *(.bss*)
        *(COMMON)
        . = ALIGN(4);
        _bss_end = .;
    } > RAM

    /* What outlasts a restart: startup.c does not clear it, and QEMU's
     * loader writes nothing there (the board's storage, board.h). */
    .kept (NOLOAD) : {
        *(.kept*)
        . = ALIGN(4);
    } > RAM

    /* What is left of the RAM, between the variables and the stack. */
    _heap_start = .;
    ASSERT(_zeno_stack_room != 0 || _heap_start <= _stack_top - _stack_least, "the program's variables and its pool leave the stack less than 4096 bytes on this board: a smaller `--pool`")
}
