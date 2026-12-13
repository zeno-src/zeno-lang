/* Where the parts of a program go in the memory of the STM32U585 on
 * the Arduino UNO Q: flash from 0x08000000, where the chip starts, and
 * the 192 KB of its first RAM (SRAM1) from 0x20000000.
 *
 * The chip has 768 KB of RAM in all, in three blocks one after the
 * other. Only the first is used here: it is the one that is always on
 * after a reset, and 192 KB is more than a Zeno program for a chip has
 * asked for so far. A program that needs more says so here first.
 *
 * TrustZone is off on this board (Arduino ships it so), so these are
 * the only addresses there are.
 *
 * The names that start with an underscore are read by startup.c. */

MEMORY {
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 2048K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 192K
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
 * the end of the RAM; without, the stack less 16384 bytes. */
_heap_end = _zeno_stack_room ? ORIGIN(RAM) + LENGTH(RAM) : _stack_top - 16384;

/* The least the stack is given: what is between the variables (the
 * pool among them) and the top of the RAM must be at least this, or
 * the program is refused when it is built (docs/memory-readings.md).
 * With `--stack` the stack has its own room, and this is not asked. */
_stack_least = 8192;

SECTIONS {
    /* The table of vectors must be the first thing in flash: the
     * processor reads its first stack pointer and the address of its
     * first instruction from it. */
    .text : {
        KEEP(*(.vectors))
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

    /* What is left of the RAM, between the variables and the stack. */
    _heap_start = .;
    ASSERT(_zeno_stack_room != 0 || _heap_start <= _stack_top - _stack_least, "the program's variables and its pool leave the stack less than 8192 bytes on this board: a smaller `--pool`")
}
