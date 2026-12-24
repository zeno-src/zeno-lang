/* ---------------------------------------------------------------- Runtime
 *
 * The small library every compiled Zeno program carries with it. It is
 * pasted in front of the program, so the result is one C file with nothing
 * else to link except the C library.
 *
 * Everything here exists to make C behave the way Zeno promises: whole
 * numbers that report overflow, division that reports a zero, floats that
 * print the way `zeno run` prints them.
 */
#ifdef ZENO_MINIMAL
/* About `ZENO_MINIMAL`, which marks parts of this file.
 *
 * `zeno build --minimal` writes the least C that runs the program
 * (docs/minimal.md, decisions chapter 30). Three things are done to this
 * file for it, by `runtime_of` in src/emit_c.rs and by src/minimal.rs:
 *
 *   1. What is between `#ifndef ZENO_MINIMAL` and its `#endif` is left
 *      out, or changed for what follows `#else`. Those parts are the
 *      checks a correct program never fails: an index out of range, an
 *      overflow, a division by zero, a key a dict does not have. With
 *      them gone such a mistake does whatever the C does, as in C.
 *   2. Nothing is told where in the Zeno source it was called from: the
 *      `int line, int col` at the end of a function's parameters, and the
 *      `line, col` at the end of a call, are taken out.
 *   3. Every function, type and variable the program does not use is
 *      left out, and so are the comments.
 *
 * And one thing is added. `print` there is C's `printf`, which shows a
 * whole number by itself but not a float the way Zeno writes one. So
 * `zeno_float_text`, which writes a float into sixty-four bytes it is
 * handed with no memory asked for, is called there by the program
 * itself, and `zeno_quantity_text` is added, which does the same for
 * the number of a quantity.
 * `zeno_radix` is in two pieces in the same way, for `{n:x}` and
 * `{reg:08b}`: `zeno_radix_text` writes into bytes it is handed.
 *
 * Every other build has these marks taken out and what is between them
 * kept, so its C is the same as before there was such a thing. A mark
 * has to be written exactly as the others are, on a line of its own:
 * the `#else` and the `#endif` name ZENO_MINIMAL in a comment after
 * them, as those of ZENO_FIRMWARE do. */
#endif /* ZENO_MINIMAL */

/* Microsoft's C library marks `fopen`, `strcpy` and their like as unsafe
 * and offers its own in their place, which no other system has. The
 * runtime checks every size itself, so the warnings are asked not to be
 * given. It has to be said before the first header is read. */
#ifdef _WIN32
#define _CRT_SECURE_NO_WARNINGS
#define _CRT_NONSTDC_NO_WARNINGS
#endif

#include <errno.h>
#include <inttypes.h>
#include <math.h>
#ifndef ZENO_FIRMWARE
#include <setjmp.h>
/* A `try` jumps with `_setjmp` and `_longjmp`, which leave the signal mask
 * alone, outside Windows. The LLVM build calls `_setjmp` (IR cannot call a
 * macro), and on macOS plain `longjmp` sets the mask from the jmp_buf,
 * where `_setjmp` stored none: after a caught error the program could be
 * left with the write-fault signal held back, and hang on the next write
 * to a guarded page (decision 22.14). One pair everywhere avoids that, and
 * saves a system call per `try` on macOS.
 *
 * On Windows `setjmp` is a macro that also hands over the frame of the
 * function, and `longjmp` then unwinds the stack to that frame as for an
 * exception of C++, which a Zeno program has no use for. Built by gcc 15
 * with `-Os`, that unwinding stopped a program with a caught error
 * (decision 32.1). MinGW says the frame itself, so there it is said to be
 * none, which asks for a plain jump as on every other system, and as the
 * LLVM build always asked. */
#ifdef _WIN32
#if defined(__MINGW32__) && defined(__x86_64__)
#define zeno_setjmp(place) _setjmp(place, NULL)
#else
#define zeno_setjmp(place) setjmp(place)
#endif
#define zeno_longjmp(place) longjmp(place, 1)
#else
#define zeno_setjmp(place) _setjmp(place)
#define zeno_longjmp(place) _longjmp(place, 1)
#endif
#endif /* ZENO_FIRMWARE */
#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* --------------------------------------------------------- The C compiler
 *
 * Nearly all of this file is C as the standard of 1999 has it, which
 * every C compiler reads. Three things are not, and are asked of GCC and
 * Clang by their own names for them:
 *
 *   - whether a sum, a difference or a product overflowed, which the
 *     processor knows in one instruction (`__builtin_add_overflow` and
 *     its like, in GCC from version 5);
 *   - two things the collector does: the lowest bit of a word that is
 *     set, and the registers of the processor put on the stack;
 *   - a word to the compiler that a function never comes back, or is
 *     to be kept a function of its own.
 *
 * Another compiler (IAR's, Keil's older one, a chip maker's own, tcc)
 * need have none of these names, so each is written here a second time
 * in plain C, and `ZENO_PLAIN_C` says which of the two is used. It is
 * decided on the next lines and nowhere else. Building with
 * `-DZENO_PLAIN_C` asks GCC and Clang for the plain C too, which is how
 * the plain C is held to the other (decision 55, docs/plain-c.md). */
#if !defined(ZENO_PLAIN_C) && !defined(__clang__) && !(defined(__GNUC__) && __GNUC__ >= 5)
#define ZENO_PLAIN_C
#endif

/* In front of a function that never comes back: it stops the program,
 * or jumps to an `except`. The compiler then leaves out the way back.
 * C has had its own word for it since 2011, and before that it is left
 * unsaid, which costs a little room and nothing else. */
#ifndef ZENO_PLAIN_C
#define ZENO_NORETURN __attribute__((noreturn))
#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
#define ZENO_NORETURN _Noreturn
#else
#define ZENO_NORETURN
#endif

/* In front of a function that is called from a quick one and is itself
 * slow, so that the quick one stays small. Only a hint: nothing goes
 * wrong where it is left unsaid. */
#ifndef ZENO_PLAIN_C
#define ZENO_NOINLINE __attribute__((noinline))
#else
#define ZENO_NOINLINE
#endif

/* `a * b + c` is two steps: multiply and round, then add and round. Some
 * processors (ARM64, and x86 where the compiler is told it may) have one
 * instruction that does both and rounds once, which is faster and now and
 * then gives another last digit: 74.3 where two steps give
 * 74.30000000000001. A C compiler is allowed to pick it without being
 * asked. `zeno run` always takes two steps, so the compiled program must
 * too, and these lines say so. The second is how C itself says it (C99,
 * 7.12.2), for every compiler. gcc alone does not read that line and
 * has one of its own. */
#if defined(__GNUC__) && !defined(__clang__)
#pragma GCC optimize("fp-contract=off")
#else
#pragma STDC FP_CONTRACT OFF
#endif

/* A 32-bit x86 processor has two sets of float instructions. The old set
 * works to more digits than a float holds and rounds at the end, which
 * gives another last digit in the same way. gcc picks the old set there
 * unless it is told otherwise. The new set (SSE2, in every x86 processor
 * since 2001) rounds after each step, as every other processor does. */
#if defined(__i386__) && defined(__GNUC__) && !defined(__clang__)
#pragma GCC target("sse2,fpmath=sse")
#endif

/* On Windows a C program that prints "\n" is given "\r\n" in its place,
 * unless it says it wants its bytes left alone. `zeno run` prints "\n" on
 * every machine, so a compiled program says so, before `main` starts. A
 * Windows terminal shows either the same way. */
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
__attribute__((constructor)) static void zeno_plain_line_ends(void) {
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    _setmode(_fileno(stderr), _O_BINARY);
}
#endif

/* ---------------------------------------------------------------- Outside
 *
 * A program reaches outside itself in four ways: it prints, it says
 * something beside what it prints (a warning, or the message of the
 * error that stops it), it reads what is typed, and it ends. On a
 * computer the C library does the four (`stdout`, `stderr`, `stdin`,
 * `exit`). A chip has none of those, and a board's header may bring
 * the four itself (`ZENO_BOARD_PRINTS`, docs/board.md). Everything in
 * this file goes through the functions declared here, and never to the
 * C library directly. They are written out below the board, where it
 * is known who supplies them. */
static void zeno_out(const char *bytes, size_t count);
static void zeno_out_now(void);
static void zeno_say(const char *bytes, size_t count);
static int zeno_typed(void);
ZENO_NORETURN static void zeno_stop(int status);

/* A message for the error stream, with `%s` (text), `%d` (an int) and
 * `%zu` (a size) filled in: all that the messages of this file ask of
 * `fprintf`, without asking the C library for it. */
static void zeno_sayf(const char *format, ...) {
    va_list values;
    va_start(values, format);
    const char *from = format;
    for (const char *at = format;; at++) {
        if (*at != '%' && *at != '\0') continue;
        if (at > from) zeno_say(from, (size_t)(at - from));
        if (*at == '\0') break;
        at++;
        if (*at == 's') {
            const char *text = va_arg(values, const char *);
            zeno_say(text, strlen(text));
        } else {
            char digits[24];
            char *end = digits + sizeof digits, *p = end;
            unsigned long long number;
            bool below_zero = false;
            if (*at == 'z') {
                at++;
                number = (unsigned long long)va_arg(values, size_t);
            } else {
                long long whole = va_arg(values, int);
                below_zero = whole < 0;
                number = (unsigned long long)(below_zero ? -whole : whole);
            }
            do {
                *--p = (char)('0' + number % 10);
                number /= 10;
            } while (number != 0);
            if (below_zero) *--p = '-';
            zeno_say(p, (size_t)(end - p));
        }
        from = at + 1;
    }
    va_end(values);
}

/* The Zeno source file, for error messages. Set at the top of main. */
static const char *zeno_file = "";

/* The other files of a program that is written in several, set at the top
 * of main as well. A line number says which file it is in: the lines of
 * the first file count from 1, those of the second from 1,000,001, those
 * of the third from 2,000,001, and so on (see `Span` in src/token.rs). */
static const char *const *zeno_modules = NULL;

/* The file a line is in, and the line as that file numbers it. */
static const char *zeno_file_of(int line) {
    return line < 1000000 ? zeno_file : zeno_modules[line / 1000000 - 1];
}

static int zeno_line_of(int line) {
    return line % 1000000;
}

/* The name a kind of error is printed by. A class of an imported file is
 * `shapes.BadShape` inside the program, and prints as `BadShape`. */
static const char *zeno_kind_shown(const char *kind) {
    const char *dot = strrchr(kind, '.');
    return dot == NULL ? kind : dot + 1;
}

/* ------------------------------------------------------------------- Memory
 *
 * Text built while the program runs, lists, objects and function values
 * all need memory, and a program that runs for a year must give it back.
 * Zeno does that with a garbage collector of the simplest kind, called
 * mark and sweep:
 *
 *   1. Every piece of memory handed out (a "block") is kept in a page that
 *      knows which of its blocks are in use.
 *   2. Now and then the collector stops the program and MARKS every block
 *      the program can still reach. It starts from the "roots", which are
 *      the variables: the C stack and the top-level variables. Whatever a
 *      root points at is reachable. So is whatever THAT points at, and so
 *      on.
 *   3. Then it SWEEPS: every block left unmarked can never be used again,
 *      and is freed.
 *
 * The compiler does not tell the collector where the pointers are. The
 * collector looks at every word of the stack and of each block and asks
 * "is this the address of one of my blocks?". If it is, the block is kept.
 * (How it answers that quickly is under "Where blocks live", below.)
 * This is called a conservative collector. A number that happens to look
 * like an address keeps a block alive for no reason, which wastes a little
 * memory and breaks nothing.
 */

#ifndef ZENO_NO_COLLECTOR

#ifdef _WIN32
#include <malloc.h> /* _aligned_malloc */
#endif

static void zeno_out_of_memory(void) {
    zeno_sayf("error: out of memory\n");
    zeno_stop(1);
}
#define ZENO_NO_ROOM() zeno_out_of_memory()

/* Where blocks live: pages.
 *
 * Memory is asked of the system 64 KB at a time, at an address that is a
 * multiple of 64 KB: a page. A page holds blocks of one size only, and
 * says at its start which size, which of its blocks are in use, and which
 * the collector has reached. A block bigger than 2 KB gets a run of pages
 * of its own, a "big block".
 *
 * Three things follow, and they are why this is fast:
 *
 *   - Handing out a block is taking the first spare one of a page that
 *     has the right size: a few instructions, with no table to grow.
 *   - Asking "is this word the address of one of my blocks?" is one look
 *     in a hash table of pages (`zeno_units`), by the word's top bits,
 *     then a division. No sorting, no searching.
 *   - A block has no header of its own. Its page keeps one bit to say it
 *     is in use and one to say it was reached, so small blocks cost
 *     nothing extra.
 *
 * This is the way most collectors that look at memory without help from
 * the compiler are built (the Boehm collector, used by many languages,
 * is one). docs/memory.md walks through it. */
#define ZENO_PAGE_BITS 16
#define ZENO_PAGE ((size_t)1 << ZENO_PAGE_BITS)
#define ZENO_CLASSES 16
#define ZENO_BIGGEST_SMALL 2048
static const uint32_t zeno_class_size[ZENO_CLASSES] = {16, 32, 48, 64, 80, 96, 128, 160, 192, 256, 384, 512, 768, 1024, 1536, 2048};

typedef struct zeno_page {
    struct zeno_page *prev, *next; /* the list of every page */
    struct zeno_page *next_room;   /* the list of pages of this size and kind with a spare block */
    char *data;                    /* the first block */
    void *spare;                   /* blocks given back, chained through their first word */
    size_t big;                    /* a big block: the bytes in it. 0 for a page of small blocks */
    size_t units;                  /* how many 64 KB units it covers */
    uint32_t size;                 /* the size of each block */
    uint32_t count;                /* how many blocks fit */
    uint32_t cut;                  /* how many have ever been handed out; the rest were never touched */
    uint32_t used;                 /* how many are in use now */
    uint8_t kind;                  /* its size class, + ZENO_CLASSES times its sort */
    bool plain;                    /* its blocks hold text or numbers, never a pointer */
    bool rows;                     /* its blocks are the items of lists (see zeno_mark) */
    bool guarded;                  /* written to by nobody since the last collection (see "Generations") */
    bool listed;                   /* it is on its list of pages with room */
    uint64_t in_use[64];           /* one bit for each block */
    uint64_t reached[64];
} zeno_page;

/* Room for the header, and blocks start lined up for any C type. */
#define ZENO_PAGE_HEAD ((sizeof(zeno_page) + 15) / 16 * 16)

static zeno_page *zeno_pages = NULL;                  /* every page */
/* The four sorts of block: with pointers, plain (text and numbers), the
 * rows of items of lists, and the rows of lists of sized numbers or
 * `bool`, which hold no pointer. Each sort has pages of its own. A page
 * of those last rows is plain: the collector neither looks inside it nor
 * guards it after a collection, so a system call such as `read` can write
 * into a list[u8] that C was given (audit memory-9). */
#define ZENO_POINTERS 0
#define ZENO_PLAIN 1
#define ZENO_ROWS 2
#define ZENO_NUMBER_ROWS 3
static zeno_page *zeno_room[4 * ZENO_CLASSES];         /* pages with a spare block, by kind */
static uint8_t zeno_class_of[ZENO_BIGGEST_SMALL / 16 + 1]; /* size / 16, rounded up, to its class */

/* How much memory the program holds (the sizes of the blocks in use),
 * and how much it may hold before the collector runs next. After each
 * run the limit is set to twice what survived, so a program that needs a
 * lot is not collected all the time. */
#ifndef ZENO_FIRST_COLLECTION
#define ZENO_FIRST_COLLECTION (4 * 1024 * 1024)
#endif
static size_t zeno_in_use = 0;
static size_t zeno_collect_at = ZENO_FIRST_COLLECTION;

/* Numbers for the report that `zeno build --memory` asks for. */
static size_t zeno_most_in_use = 0;
static size_t zeno_collections = 0;
static size_t zeno_blocks_made = 0;
static size_t zeno_bytes_made = 0;
static size_t zeno_blocks_freed_at_once = 0;
/* Blocks made by `allocate` and given back by `free`, inside `unsafe`.
 * They are not the collector's: it never looks at them or frees them. */
static size_t zeno_by_hand_made = 0;
static size_t zeno_by_hand_freed = 0;

/* Where the stack starts. `main` sets it before anything else runs. */
static void *zeno_stack_base = NULL;

/* The roots that are not on the stack: the top-level variables. The
 * compiler writes this function, at the end of the file, since only it
 * knows what they are. */
static void zeno_roots(void);

/* The lowest and highest addresses any page covers. Most words on the
 * stack are not addresses at all, and these two turn them away quickly. */
static uintptr_t zeno_lowest = UINTPTR_MAX;
static uintptr_t zeno_highest = 0;

/* ---- The table of pages: which page covers each 64 KB unit of memory.
 * Open addressing: a unit's place is worked out from its number, and if
 * that place is taken, the next free one is used. */
static uintptr_t *zeno_unit_keys = NULL; /* unit number, or 0 for an empty place */
static zeno_page **zeno_unit_pages = NULL;
static size_t zeno_unit_room = 0, zeno_unit_count = 0;
static int zeno_unit_bits = 0;

static size_t zeno_unit_place(uintptr_t key) {
    return (size_t)(((uint64_t)key * UINT64_C(11400714819323198485)) >> (64 - zeno_unit_bits));
}

static zeno_page *zeno_unit_find(uintptr_t key) {
    if (zeno_unit_room == 0) return NULL;
    for (size_t at = zeno_unit_place(key);; at = (at + 1) & (zeno_unit_room - 1)) {
        if (zeno_unit_keys[at] == key) return zeno_unit_pages[at];
        if (zeno_unit_keys[at] == 0) return NULL;
    }
}

static void zeno_unit_put(uintptr_t key, zeno_page *page);

/* Keep the table at most half full, so that a look rarely goes on past
 * the place it starts at. */
static void zeno_unit_grow(void) {
    uintptr_t *keys = zeno_unit_keys;
    zeno_page **pages = zeno_unit_pages;
    size_t room = zeno_unit_room;
    zeno_unit_bits = room == 0 ? 10 : zeno_unit_bits + 1;
    zeno_unit_room = (size_t)1 << zeno_unit_bits;
    zeno_unit_keys = calloc(zeno_unit_room, sizeof(uintptr_t));
    zeno_unit_pages = calloc(zeno_unit_room, sizeof(zeno_page *));
    if (zeno_unit_keys == NULL || zeno_unit_pages == NULL) zeno_out_of_memory();
    zeno_unit_count = 0;
    for (size_t i = 0; i < room; i++) {
        if (keys[i] != 0) zeno_unit_put(keys[i], pages[i]);
    }
    free(keys);
    free(pages);
}

static void zeno_unit_put(uintptr_t key, zeno_page *page) {
    if (2 * (zeno_unit_count + 1) > zeno_unit_room) zeno_unit_grow();
    size_t at = zeno_unit_place(key);
    while (zeno_unit_keys[at] != 0) at = (at + 1) & (zeno_unit_room - 1);
    zeno_unit_keys[at] = key;
    zeno_unit_pages[at] = page;
    zeno_unit_count++;
}

/* Take a unit out. The entries after it that were pushed along by it are
 * moved back, so that no look stops early at the hole. */
static void zeno_unit_take(uintptr_t key) {
    size_t at = zeno_unit_place(key);
    while (zeno_unit_keys[at] != key) at = (at + 1) & (zeno_unit_room - 1);
    zeno_unit_keys[at] = 0;
    zeno_unit_count--;
    for (size_t next = (at + 1) & (zeno_unit_room - 1); zeno_unit_keys[next] != 0; next = (next + 1) & (zeno_unit_room - 1)) {
        uintptr_t moved = zeno_unit_keys[next];
        size_t home = zeno_unit_place(moved);
        /* Can the entry at `next` sit at `at`? Only if its home is not
         * between `at` (exclusive) and `next` (inclusive), going round. */
        bool between = at <= next ? (home > at && home <= next) : (home > at || home <= next);
        if (!between) {
            zeno_unit_keys[at] = moved;
            zeno_unit_pages[at] = zeno_unit_pages[next];
            zeno_unit_keys[next] = 0;
            at = next;
        }
    }
}

/* ---- Pages from the system, and back. */
static zeno_page *zeno_page_new(size_t units) {
    size_t bytes = units * ZENO_PAGE;
    void *memory;
#ifdef _WIN32
    memory = _aligned_malloc(bytes, ZENO_PAGE);
#else
    if (posix_memalign(&memory, ZENO_PAGE, bytes) != 0) memory = NULL;
#endif
    if (memory == NULL) return NULL;
    zeno_page *page = memory;
    memset(page, 0, sizeof(zeno_page));
    page->units = units;
    page->data = (char *)page + ZENO_PAGE_HEAD;
    page->next = zeno_pages;
    if (zeno_pages != NULL) zeno_pages->prev = page;
    zeno_pages = page;
    uintptr_t first = (uintptr_t)page >> ZENO_PAGE_BITS;
    for (size_t u = 0; u < units; u++) zeno_unit_put(first + u, page);
    if ((uintptr_t)page < zeno_lowest) zeno_lowest = (uintptr_t)page;
    if ((uintptr_t)page + bytes > zeno_highest) zeno_highest = (uintptr_t)page + bytes;
    return page;
}

static void zeno_unguard(zeno_page *page);

static void zeno_page_free(zeno_page *page) {
    zeno_unguard(page);
    uintptr_t first = (uintptr_t)page >> ZENO_PAGE_BITS;
    for (size_t u = 0; u < page->units; u++) zeno_unit_take(first + u);
    if (page->prev != NULL) page->prev->next = page->next;
    else zeno_pages = page->next;
    if (page->next != NULL) page->next->prev = page->prev;
#ifdef _WIN32
    _aligned_free(page);
#else
    free(page);
#endif
}

/* ---- Marking. A stack of blocks that were reached but whose insides
 * have not been looked at yet. */
typedef struct {
    const char *start;
    size_t size;
} zeno_to_look;
static zeno_to_look *zeno_marking = NULL;
static size_t zeno_marking_count = 0, zeno_marking_room = 0;

static void zeno_reach(zeno_page *page, size_t i) {
    uint64_t bit = (uint64_t)1 << (i & 63);
    if (!(page->in_use[i >> 6] & bit) || (page->reached[i >> 6] & bit)) return;
    page->reached[i >> 6] |= bit;
    if (page->plain) return;
    if (zeno_marking_count == zeno_marking_room) {
        zeno_marking_room = zeno_marking_room == 0 ? 1024 : zeno_marking_room * 2;
        zeno_marking = realloc(zeno_marking, zeno_marking_room * sizeof(zeno_to_look));
        if (zeno_marking == NULL) zeno_out_of_memory();
    }
    size_t size = page->big != 0 ? page->big : page->size;
    zeno_marking[zeno_marking_count++] = (zeno_to_look){page->data + i * page->size, size};
}

/* `word` was found in a variable or inside a block. If it points at, or
 * into, a block, mark that block.
 *
 * A row of the items of a list is the one block that compiled code may
 * be left holding only the end of: a loop over a list can keep a pointer
 * just past the last item and nothing else. So in a page of rows, a word
 * that points just past the end of a block marks that block too. (In any
 * other page it would be wrong to: the same word is the start of the
 * next block, and every block reached that way would keep the one before
 * it alive, and that one the one before it.) A row's page, like every
 * page, leaves a few bytes free at its end, so that address is always in
 * the same page. */
static void zeno_mark(uintptr_t word) {
    if (word < zeno_lowest || word >= zeno_highest) return;
    zeno_page *page = zeno_unit_find(word >> ZENO_PAGE_BITS);
    if (page == NULL || word < (uintptr_t)page->data) return;
    size_t offset = (size_t)(word - (uintptr_t)page->data);
    if (page->big != 0) {
        if (offset <= page->big) zeno_reach(page, 0);
        return;
    }
    size_t i = offset / page->size;
    if (page->rows && offset % page->size == 0 && i > 0) zeno_reach(page, i - 1);
    if (i < page->cut) zeno_reach(page, i);
}

/* Treat every word from `start` on as something that might be a pointer.
 * (The attribute is for AddressSanitizer, a tool that reports reads of
 * memory nobody declared. Reading the whole stack is exactly that, and
 * here it is on purpose.) */
#ifndef ZENO_PLAIN_C
__attribute__((no_sanitize_address))
#endif
static void zeno_mark_words(const void *start, size_t size) {
    uintptr_t at = ((uintptr_t)start + sizeof(void *) - 1) / sizeof(void *) * sizeof(void *);
    uintptr_t end = (uintptr_t)start + size;
    for (; at + sizeof(void *) <= end; at += sizeof(void *)) {
        zeno_mark(*(const uintptr_t *)at);
    }
}

/* Mark from the C stack: every local variable of every function that is
 * running now lies between this function's own variable and `main`'s.
 * (Kept a function of its own, so that its variable lies below what
 * zeno_collect has put on the stack.) */
#ifndef ZENO_PLAIN_C
__attribute__((noinline))
#endif
static void zeno_mark_stack(void) {
    void *here = NULL;
    uintptr_t low = (uintptr_t)&here, high = (uintptr_t)zeno_stack_base;
    if (low > high) { /* a machine whose stack grows upward */
        uintptr_t swap = low;
        low = high;
        high = swap;
    }
    zeno_mark_words((const void *)low, high - low + sizeof(void *));
}

/* Put a page on the list of pages with room for its size, if it has room
 * and is not on it already. */
static void zeno_page_has_room(zeno_page *page) {
    if (page->listed || page->big != 0) return;
    if (page->spare == NULL && page->cut == page->count) return;
    page->listed = true;
    page->next_room = zeno_room[page->kind];
    zeno_room[page->kind] = page;
}

/* ---- Generations.
 *
 * Most blocks are garbage soon after they are made, and a block that has
 * lived through one collection usually lives through many. So most
 * collections are small: they look only at the blocks made since the
 * last one (the young), and take every block that lived through a
 * collection (the old) to be still in use. Once the old have grown to
 * twice what lived through the last full collection, the next one is
 * full again, and looks at everything.
 *
 * A block is old when its `reached` bit is still set from the collection
 * it lived through: a small collection leaves those bits as they are, and
 * stops at an old block instead of looking inside it again.
 *
 * The danger is an old block that has been given a pointer to a young one
 * since: nobody would look inside it, and the young block would be freed
 * while still in use. So after each collection, every full page of blocks
 * with pointers in them is made read-only, with the system's `mprotect`.
 * The first write to it stops the program for a moment; the handler below
 * makes the page writable again and notes that it is no longer guarded.
 * A small collection looks inside the old blocks of every page that is not
 * guarded (pages with room, which new blocks go into, and pages written
 * to), so nothing is missed: the processor itself keeps watch, and no line
 * of compiled code has to remember to say it wrote a pointer.
 *
 * Pages of text and numbers are never guarded: they hold no pointers, and
 * a file read straight into one by the system must not find it read-only.
 * On a chip (`--firmware`), or where `mprotect` is not to be had, every
 * collection is full, as it was before generations. */
#ifndef ZENO_FIRMWARE
#if !defined(ZENO_BOARD) && !defined(ZENO_ONE_GENERATION) && (defined(__linux__) || defined(__APPLE__))
#define ZENO_GENERATIONS 1
#include <signal.h>
#include <sys/mman.h>
#endif
#endif /* ZENO_FIRMWARE */

static size_t zeno_major_base = 0; /* what lived through the last full collection */
static size_t zeno_after_last = 0; /* what lived through the last collection */
static size_t zeno_small_collections = 0;

#ifdef ZENO_GENERATIONS
static bool zeno_watching = false;
static struct sigaction zeno_old_segv, zeno_old_bus;

static void zeno_unguard(zeno_page *page) {
    if (!page->guarded) return;
    mprotect(page, page->units * ZENO_PAGE, PROT_READ | PROT_WRITE);
    page->guarded = false;
}

static void zeno_guard(zeno_page *page) {
    page->guarded = true;
    if (mprotect(page, page->units * ZENO_PAGE, PROT_READ) != 0) page->guarded = false;
}

/* A write to a read-only page. If the page is one of the collector's,
 * open it and carry on with the write. If not, it is a real mistake: put
 * back what the system had, and the write fails again, as it would have. */
static void zeno_fault(int sig, siginfo_t *info, void *context) {
    (void)context;
    uintptr_t at = (uintptr_t)info->si_addr;
    zeno_page *page = at >= zeno_lowest && at < zeno_highest ? zeno_unit_find(at >> ZENO_PAGE_BITS) : NULL;
    if (page != NULL && page->guarded) {
        zeno_unguard(page);
        return;
    }
    sigaction(sig, sig == SIGSEGV ? &zeno_old_segv : &zeno_old_bus, NULL);
}

static void zeno_watch(void) {
    struct sigaction act;
    memset(&act, 0, sizeof act);
    act.sa_sigaction = zeno_fault;
    act.sa_flags = SA_SIGINFO;
    sigemptyset(&act.sa_mask);
    sigaction(SIGSEGV, &act, &zeno_old_segv);
    sigaction(SIGBUS, &act, &zeno_old_bus);
    zeno_watching = true;
}
#else
static void zeno_unguard(zeno_page *page) {
    (void)page;
}
#endif

/* Which bit of a word is its lowest one that is set, for a word that is
 * not 0. A processor has an instruction for it, and plain C halves the
 * word six times. */
static int zeno_lowest_bit(uint64_t word) {
#ifndef ZENO_PLAIN_C
    return __builtin_ctzll(word);
#else
    int at = 0;
    if ((word & 0xFFFFFFFFu) == 0) { at += 32; word >>= 32; }
    if ((word & 0xFFFFu) == 0) { at += 16; word >>= 16; }
    if ((word & 0xFFu) == 0) { at += 8; word >>= 8; }
    if ((word & 0xFu) == 0) { at += 4; word >>= 4; }
    if ((word & 0x3u) == 0) { at += 2; word >>= 2; }
    if ((word & 0x1u) == 0) at += 1;
    return at;
#endif
}

/* Look inside every old block of a page: a small collection takes what
 * they point at to be in use. */
static void zeno_mark_old(zeno_page *page) {
    if (page->big != 0) {
        if (page->reached[0] & 1) zeno_mark_words(page->data, page->big);
        return;
    }
    for (uint32_t w = 0; w * 64 < page->cut; w++) {
        uint64_t old = page->in_use[w] & page->reached[w];
        while (old != 0) {
            int b = zeno_lowest_bit(old);
            old &= old - 1;
            zeno_mark_words(page->data + ((size_t)w * 64 + (size_t)b) * page->size, page->size);
        }
    }
}

#ifdef ZENO_PLAIN_C
/* Mark from the registers and the stack, in plain C. */
static void zeno_mark_running(void) {
#ifndef ZENO_FIRMWARE
    /* `setjmp` is the one thing C has that reads the registers: it
     * copies them into what it is handed, and that is looked through
     * like any other memory. (A C library may keep one or two of them
     * back from it, decision 55.5.) Then the stack, by a call the
     * compiler cannot see through (`volatile`), so that zeno_mark_stack
     * is a function of its own below this one on any compiler, and
     * looks through everything this one put on the stack. */
    jmp_buf registers;
    void (*volatile mark_stack)(void) = zeno_mark_stack;
    (void)setjmp(registers);
    zeno_mark_words(&registers, sizeof registers);
    mark_stack();
#else /* ZENO_FIRMWARE */
    /* A firmware build has nothing of the C library's that jumps, and
     * that is what reads the registers in plain C (decision 55.5). */
#error "The collector of a firmware build reads the processor's registers in a way that only GCC and Clang have. Build with one of them, or with --no-collector or --owned, which have no collector."
#endif /* ZENO_FIRMWARE */
}
#endif

static void zeno_collect(void) {
    if (zeno_pages == NULL || zeno_stack_base == NULL) return;
    zeno_collections++;
    bool full = true;
#ifdef ZENO_GENERATIONS
    if (!zeno_watching) zeno_watch();
#ifdef ZENO_COLLECT_ALWAYS
    full = zeno_collections % 64 == 1; /* testing: mostly small ones, which are the harder */
#else
    full = zeno_major_base == 0 || zeno_after_last > 2 * zeno_major_base;
#endif
#endif
    if (full) {
        /* Everything is looked at afresh: no block is old. */
        for (zeno_page *page = zeno_pages; page != NULL; page = page->next) {
            zeno_unguard(page);
            memset(page->reached, 0, sizeof page->reached);
        }
    } else {
        zeno_small_collections++;
    }

    /* Mark. A pointer may be nowhere in memory at this moment, only in one
     * of the processor's registers. GCC and Clang have a name for copying
     * the registers onto the stack, where zeno_mark_stack will see them. */
#ifndef ZENO_PLAIN_C
    __builtin_unwind_init();
    zeno_mark_stack();
#else
    zeno_mark_running();
#endif
    zeno_roots();
    if (!full) {
        for (zeno_page *page = zeno_pages; page != NULL; page = page->next) {
            if (!page->guarded && !page->plain) zeno_mark_old(page);
        }
    }
    /* Then follow the pointers inside each marked block, which marks more
     * blocks, until none are waiting. */
    while (zeno_marking_count > 0) {
        zeno_to_look next = zeno_marking[--zeno_marking_count];
        zeno_mark_words(next.start, next.size);
    }

    /* Sweep: every block in use that was not reached goes on its page's
     * list of spare blocks. A page left with nothing in use goes back to
     * the system. Then the lists of pages with room are made afresh. The
     * `reached` bits stay: they are what makes a block old. A guarded page
     * has only old blocks, and nothing to sweep. */
    for (int k = 0; k < 4 * ZENO_CLASSES; k++) zeno_room[k] = NULL;
    zeno_page *page = zeno_pages;
    while (page != NULL) {
        zeno_page *next = page->next;
        if (page->guarded) {
            page = next;
            continue;
        }
        page->listed = false;
        if (page->big != 0) {
            if (!(page->reached[0] & 1)) {
                zeno_in_use -= page->big;
                zeno_page_free(page);
            }
            page = next;
            continue;
        }
        for (uint32_t w = 0; w * 64 < page->cut; w++) {
            uint64_t dead = page->in_use[w] & ~page->reached[w];
            if (dead == 0) continue;
            page->in_use[w] &= page->reached[w];
            while (dead != 0) {
                int b = zeno_lowest_bit(dead);
                dead &= dead - 1;
                void **block = (void **)(page->data + ((size_t)w * 64 + (size_t)b) * page->size);
                *block = page->spare;
                page->spare = block;
                page->used--;
                zeno_in_use -= page->size;
            }
        }
        if (page->used == 0) zeno_page_free(page);
        else zeno_page_has_room(page);
        page = next;
    }
#ifdef ZENO_GENERATIONS
    /* Watch the full pages of pointers for writes until the next one. */
    for (page = zeno_pages; page != NULL; page = page->next) {
        bool full_page = page->big != 0 || (page->spare == NULL && page->cut == page->count);
        if (!page->guarded && !page->plain && full_page) zeno_guard(page);
    }
#endif
    if (full) zeno_major_base = zeno_in_use;
    zeno_after_last = zeno_in_use;
    zeno_collect_at = zeno_in_use * 2 > ZENO_FIRST_COLLECTION ? zeno_in_use * 2 : ZENO_FIRST_COLLECTION;
}

static void zeno_counted(size_t size) {
    zeno_blocks_made++;
    zeno_bytes_made += size;
    if (zeno_in_use > zeno_most_in_use) zeno_most_in_use = zeno_in_use;
}

/* A block bigger than any size class: a run of pages of its own. There
 * is always at least one byte to spare at its end (see zeno_mark). */
static char *zeno_new_big(size_t size, int sort) {
    bool plain = sort == ZENO_PLAIN || sort == ZENO_NUMBER_ROWS;
    size_t units = (ZENO_PAGE_HEAD + size + 1 + ZENO_PAGE - 1) / ZENO_PAGE;
    zeno_page *page = zeno_page_new(units);
    if (page == NULL) {
        zeno_collect();
        page = zeno_page_new(units);
        if (page == NULL) zeno_out_of_memory();
    }
    page->big = size;
    page->size = 0;
    page->count = page->cut = page->used = 1;
    page->plain = plain;
    page->in_use[0] = 1;
    zeno_in_use += size;
    zeno_counted(size);
    if (!plain) memset(page->data, 0, size);
    return page->data;
}

static char *zeno_new_block(size_t size, int sort) {
    bool plain = sort == ZENO_PLAIN || sort == ZENO_NUMBER_ROWS;
#ifdef ZENO_COLLECT_ALWAYS
    zeno_collect(); /* for testing the collector: as hard on it as can be */
#else
    if (zeno_in_use + size > zeno_collect_at) zeno_collect();
#endif
    if (size == 0) size = 1;
    if (size > ZENO_BIGGEST_SMALL) return zeno_new_big(size, sort);
    static bool classes_known = false;
    if (!classes_known) {
        for (size_t s = 0, k = 0; s <= ZENO_BIGGEST_SMALL / 16; s++) {
            while (zeno_class_size[k] < s * 16) k++;
            zeno_class_of[s] = (uint8_t)k;
        }
        classes_known = true;
    }
    int cls = zeno_class_of[(size + 15) / 16];
    int kind = cls + sort * ZENO_CLASSES;
    zeno_page *page = zeno_room[kind];
    while (page != NULL && page->spare == NULL && page->cut == page->count) {
        page->listed = false; /* full: off the list until something in it is freed */
        page = zeno_room[kind] = page->next_room;
    }
    if (page == NULL) {
        page = zeno_page_new(1);
        if (page == NULL) {
            zeno_collect();
            page = zeno_page_new(1);
            if (page == NULL) zeno_out_of_memory();
        }
        page->size = zeno_class_size[cls];
        /* One byte less than fits, so that the end of the last block is
         * still inside the page. */
        page->count = (uint32_t)((ZENO_PAGE - ZENO_PAGE_HEAD - 1) / page->size);
        page->kind = (uint8_t)kind;
        page->plain = plain;
        page->rows = sort == ZENO_ROWS || sort == ZENO_NUMBER_ROWS;
        zeno_page_has_room(page);
    }
    char *block;
    size_t i;
    if (page->spare != NULL) {
        block = page->spare;
        page->spare = *(void **)block;
        i = (size_t)(block - page->data) / page->size;
    } else {
        i = page->cut++;
        block = page->data + i * page->size;
    }
    page->in_use[i >> 6] |= (uint64_t)1 << (i & 63);
    page->reached[i >> 6] &= ~((uint64_t)1 << (i & 63)); /* young */
    page->used++;
    zeno_in_use += page->size;
    zeno_counted(size);
    /* A block that can hold pointers starts as all zeros, so that what an
     * earlier owner left behind is not taken for a pointer. */
    if (!plain) memset(block, 0, page->size);
    return block;
}

/* Memory for a list, an object or a function value: things with pointers
 * to other things inside. */
static char *zeno_alloc(size_t size) {
    return zeno_new_block(size, ZENO_POINTERS);
}

/* Memory for the items of a list. */
static char *zeno_alloc_rows(size_t size) {
    return zeno_new_block(size, ZENO_ROWS);
}

/* Memory for text, or for one number. The collector need not look inside. */
static char *zeno_alloc_text(size_t size) {
    return zeno_new_block(size, ZENO_PLAIN);
}

/* Memory for the items of a list of sized numbers or `bool`. Cleared, as
 * the other rows are. */
static char *zeno_alloc_number_rows(size_t size) {
    char *rows = zeno_new_block(size, ZENO_NUMBER_ROWS);
    memset(rows, 0, size);
    return rows;
}

/* Give one block back at once, without waiting for the collector. This is
 * what the end of an owner's block does to an owned value (see
 * docs/ownership.md): the checker has made sure nothing else can still use
 * it. `memory` is what zeno_alloc returned, or NULL, which does nothing.
 *
 * Its page is found from its address alone: the block starts in the first
 * 64 KB of its page, so cutting the address down to a multiple of 64 KB
 * gives the page. If a block is never freed this way (an error jumped
 * past the end of its owner's block, say), nothing is lost: the collector
 * frees it when it finds nothing pointing at it, like any other block. */
static void zeno_free(void *memory) {
    if (memory == NULL) return;
    zeno_page *page = (zeno_page *)((uintptr_t)memory & ~(uintptr_t)(ZENO_PAGE - 1));
    zeno_blocks_freed_at_once++;
    if (page->big != 0) {
        zeno_in_use -= page->big;
        zeno_page_free(page);
        return;
    }
    size_t i = (size_t)((char *)memory - page->data) / page->size;
    page->in_use[i >> 6] &= ~((uint64_t)1 << (i & 63));
    page->reached[i >> 6] &= ~((uint64_t)1 << (i & 63));
    *(void **)memory = page->spare;
    page->spare = memory;
    page->used--;
    zeno_in_use -= page->size;
    zeno_page_has_room(page);
}

/* What a program built with `zeno build --memory` prints as it ends. */
#ifdef ZENO_MEMORY_REPORT
static void zeno_memory_report(void) {
    /* "1 block", "2 blocks": the report is read by people. */
    zeno_sayf("memory: %zu block%s made (%zu byte%s), at most %zu byte%s in use at once, %zu collection%s",
              zeno_blocks_made, zeno_blocks_made == 1 ? "" : "s", zeno_bytes_made, zeno_bytes_made == 1 ? "" : "s",
              zeno_most_in_use, zeno_most_in_use == 1 ? "" : "s", zeno_collections, zeno_collections == 1 ? "" : "s");
    if (zeno_blocks_freed_at_once > 0) {
        zeno_sayf(", %zu block%s freed without the collector", zeno_blocks_freed_at_once,
                  zeno_blocks_freed_at_once == 1 ? "" : "s");
    }
    zeno_sayf("\n");
    if (zeno_by_hand_made > 0) {
        zeno_sayf("by hand: %zu block%s from `allocate`, %zu never freed\n", zeno_by_hand_made,
                  zeno_by_hand_made == 1 ? "" : "s", zeno_by_hand_made - zeno_by_hand_freed);
    }
}
#endif

#else /* ZENO_NO_COLLECTOR */

/* A build with no collector: `zeno build --no-collector`, and
 * docs/no-collector.md.
 *
 * Nothing here looks for memory that is no longer used, because the
 * compiler has made sure there is none to find. Memory comes from two
 * places, and each gives it back at a line that can be pointed to:
 *
 *   1. A list or an object has one owner. The line that ends its owner's
 *      block hands it back. Both come from the pool below: one array of a
 *      fixed size. The C library's heap is not used at all.
 *   2. Text built while the program runs lasts until the statement that
 *      built it is over. It is written into one array of a fixed size, the
 *      text room, and giving it back is setting one number.
 */

/* Numbers for the report that `zeno build --memory` asks for. */
#ifdef ZENO_MEMORY_REPORT
static size_t zeno_in_use = 0;
static size_t zeno_most_in_use = 0;
static size_t zeno_blocks_made = 0;
static size_t zeno_bytes_made = 0;
static size_t zeno_blocks_held = 0;
static size_t zeno_most_text = 0;
#endif
#ifdef ZENO_MEMORY_READINGS
/* The most of the room for text in use at once, kept for a program that
 * reads it with `memory.text_most()` (decision 99.2). */
static size_t zeno_text_most_read = 0;
#endif /* ZENO_MEMORY_READINGS */

/* The pool: where lists, objects and errors live.
 *
 * It is one array, ZENO_POOL bytes long, that is part of the program
 * from the start. So how much memory the program can ever use is known
 * when it is built, and no line of it can fail to get memory from the
 * system, because it never asks.
 *
 * Blocks come in fixed sizes, each twice the one before: 16 bytes, 32,
 * 64 and so on. A request gets the smallest size it fits in.
 *
 *     taking    Is there a spare block of that size? Take it. If not,
 *               cut a new one from the part of the array never used yet
 *               (everything above `zeno_pool_top`).
 *     giving    The block goes on the list of spare blocks of its size.
 *
 * Both are a few instructions, however full the pool is. A block is never
 * cut in two and two blocks are never joined, so the pool cannot break up
 * into pieces too small to use: a size the program has given back can
 * always be taken again. What that costs is that memory cut for one size
 * is never used for another. docs/pool.md goes through all of it.
 *
 * In front of each block are eight bytes that say which size it is and
 * how much of it was asked for. */
#ifndef ZENO_POOL
#ifdef ZENO_HEAP
#define ZENO_POOL (1024 * 1024) /* the first piece; each next one is twice as big */
#else /* ZENO_HEAP */
#define ZENO_POOL 32768
#endif /* ZENO_HEAP */
#endif

/* How many sizes there are. The largest holds 16 << 23 bytes, which is
 * more than a pool is likely to be. */
#ifndef ZENO_POOL_STEPS
#ifdef ZENO_HEAP
#define ZENO_POOL_STEPS 40
#else /* ZENO_HEAP */
#define ZENO_POOL_STEPS 24
#endif /* ZENO_HEAP */
#endif

typedef struct {
    uint32_t step;  /* the block holds 16 << step bytes */
    uint32_t asked; /* how many of them are in use; 0 while the block is spare */
} zeno_head;

/* A spare block. Its first bytes say where the next spare one of its size
 * is. (The smallest block is 16 bytes so that this always fits.) */
typedef struct zeno_spare {
    zeno_head head;
    struct zeno_spare *next;
} zeno_spare;

#ifdef ZENO_HEAP
/* A program built for a computer rather than a chip (`memory owned` in
 * `zeno.package`, or `zeno build --owned`) cannot know in advance how much
 * it will need. Its pool grows: when the piece it is cutting from runs
 * out, it asks the system for another, twice as big as the last, so a
 * program that needs a lot asks only a few dozen times in all. Blocks,
 * sizes and spare lists work exactly as in the fixed pool. */
#define ZENO_PIECES 48
static struct { char *bytes; size_t size; } zeno_pieces[ZENO_PIECES];
static int zeno_piece_count = 0;
static size_t zeno_pool_top = 0;      /* how much of the newest piece is cut */
static size_t zeno_pool_taken = 0;    /* bytes asked of the system, in all */
static zeno_spare *zeno_pool_spare[ZENO_POOL_STEPS];

static void zeno_pool_full(void) {
    zeno_sayf("error: out of memory\n");
    zeno_stop(1);
}
#define ZENO_NO_ROOM() zeno_pool_full()

/* Room for `whole` more bytes, from the newest piece or a new one. What
 * was left at the end of the old piece is not used again: at most half
 * of a piece, and usually far less. */
static char *zeno_pool_cut(size_t whole) {
    if (zeno_piece_count == 0 || whole > zeno_pieces[zeno_piece_count - 1].size - zeno_pool_top) {
        if (zeno_piece_count == ZENO_PIECES) zeno_pool_full();
        size_t size = zeno_piece_count == 0 ? (size_t)ZENO_POOL : zeno_pieces[zeno_piece_count - 1].size * 2;
        while (size < whole) size *= 2;
        char *bytes = malloc(size);
        if (bytes == NULL) zeno_pool_full();
        zeno_pieces[zeno_piece_count].bytes = bytes;
        zeno_pieces[zeno_piece_count].size = size;
        zeno_piece_count++;
        zeno_pool_top = 0;
        zeno_pool_taken += size;
    }
    char *at = zeno_pieces[zeno_piece_count - 1].bytes + zeno_pool_top;
    zeno_pool_top += whole;
    return at;
}

/* Memory for a list, an object, an error or kept text, as it was left.
 * zeno_alloc, below, clears it. */
static char *zeno_alloc_raw(size_t size) {
    if (size == 0) size = 1;
    uint32_t step = 0;
    size_t room = 16;
    while (room < size) {
        room *= 2;
        step++;
        if (step == ZENO_POOL_STEPS) zeno_pool_full();
    }
    zeno_spare *block = zeno_pool_spare[step];
    if (block != NULL) {
        zeno_pool_spare[step] = block->next;
    } else {
        block = (zeno_spare *)zeno_pool_cut(sizeof(zeno_head) + room);
        block->head.step = step;
    }
    block->head.asked = (uint32_t)size;
    char *memory = (char *)block + sizeof(zeno_head);
#ifdef ZENO_MEMORY_REPORT
    zeno_blocks_made++;
    zeno_blocks_held++;
    zeno_bytes_made += size;
    zeno_in_use += size;
    if (zeno_in_use > zeno_most_in_use) zeno_most_in_use = zeno_in_use;
#endif
    return memory;
}
#else /* ZENO_HEAP */
/* The array. The second member is never used: it is there so that the C
 * compiler lines the array up for an int or a float. */
static union {
    char bytes[ZENO_POOL];
    uint64_t lined_up;
} zeno_pool;
static size_t zeno_pool_top = 0;
static zeno_spare *zeno_pool_spare[ZENO_POOL_STEPS];

static void zeno_pool_full(void) {
    zeno_sayf("error: the memory pool is full: it is %d bytes, and --pool gives it more\n", (int)ZENO_POOL);
    zeno_stop(1);
}
#define ZENO_NO_ROOM() zeno_pool_full()

/* Memory for a list, an object, an error or kept text, as it was left.
 * zeno_alloc, below, clears it. */
static char *zeno_alloc_raw(size_t size) {
    if (size == 0) size = 1;
    uint32_t step = 0;
    size_t room = 16;
    while (room < size) {
        room *= 2;
        step++;
        if (step == ZENO_POOL_STEPS) zeno_pool_full();
    }
    zeno_spare *block = zeno_pool_spare[step];
    if (block != NULL) {
        zeno_pool_spare[step] = block->next;
    } else {
        size_t whole = sizeof(zeno_head) + room;
        if (whole > (size_t)ZENO_POOL - zeno_pool_top) zeno_pool_full();
        block = (zeno_spare *)(zeno_pool.bytes + zeno_pool_top);
        zeno_pool_top += whole;
        block->head.step = step;
    }
    block->head.asked = (uint32_t)size;
    char *memory = (char *)block + sizeof(zeno_head);
#ifdef ZENO_MEMORY_REPORT
    zeno_blocks_made++;
    zeno_blocks_held++;
    zeno_bytes_made += size;
    zeno_in_use += size;
    if (zeno_in_use > zeno_most_in_use) zeno_most_in_use = zeno_in_use;
#endif
    return memory;
}

#endif /* ZENO_HEAP */

/* Memory for a list, an object or an error. It starts as all zeros. */
static char *zeno_alloc(size_t size) {
    char *memory = zeno_alloc_raw(size);
    memset(memory, 0, (size_t)16 << ((zeno_head *)memory - 1)->step); /* the whole block */
    return memory;
}

#ifdef ZENO_HEAP
/* The rows of a big list come from the system, not the pool, so that
 * `realloc` can grow them where they lie, or move them without copying,
 * as C's own growing arrays do (decision 23.3). In front of the rows is
 * their size, then a head like a pool block's, whose step says where
 * they came from. */
#define ZENO_FROM_SYSTEM UINT32_MAX
#define ZENO_BIG_ROWS ((size_t)1 << 16)

static void zeno_rows_free(zeno_spare *block) {
    size_t *start = (size_t *)block - 1;
#ifdef ZENO_MEMORY_REPORT
    zeno_in_use -= start[0];
    zeno_blocks_held--;
#endif
    block->head.asked = 0;
    free(start);
}
#endif /* ZENO_HEAP */

/* Give a block back. `memory` is what zeno_alloc returned, or NULL, which
 * does nothing. The compiler writes one of these for each block, at the
 * line where its owner ends. If a block ever came here twice, the list of
 * spare blocks would hand it to two owners, so that is looked for. */
static void zeno_free(void *memory) {
    if (memory == NULL) return;
    zeno_spare *block = (zeno_spare *)((char *)memory - sizeof(zeno_head));
#ifndef ZENO_MINIMAL
    if (block->head.asked == 0) {
        zeno_sayf("error: a block of memory was given back twice\n");
        zeno_stop(1);
    }
#endif /* ZENO_MINIMAL */
#ifdef ZENO_HEAP
    if (block->head.step == ZENO_FROM_SYSTEM) {
        zeno_rows_free(block);
        return;
    }
#endif /* ZENO_HEAP */
#ifdef ZENO_MEMORY_REPORT
    zeno_in_use -= block->head.asked;
    zeno_blocks_held--;
#endif
    block->head.asked = 0;
    block->next = zeno_pool_spare[block->head.step];
    zeno_pool_spare[block->head.step] = block;
}

/* The text room. Text is written at `zeno_text_top`, which then moves up.
 * The compiled program notes where the top was before a statement that
 * builds text, and puts it back there when the statement is over:
 *
 *     size_t m1 = zeno_text_top;
 *     zeno_print(1, zeno_join(2, "count: ", zeno_str_int(z_count)));
 *     zeno_text_top = m1;
 *
 * A function called in the middle does the same with its own statements,
 * above this one's text, so the room is used like a stack. Its size is the
 * most text that may be in the making at one moment. */
#ifdef ZENO_HEAP
/* With a growing pool the text room grows too. It is a chain of rooms,
 * each twice as big as the one before, and `zeno_text_top` counts bytes
 * as if they stood end to end: room 0 holds 0 up to its size, room 1 the
 * next bytes, and so on. The compiled program only ever saves the top and
 * puts it back, so it cannot tell one room from many. A text never spans
 * two rooms: one that does not fit at the end of a room starts the next. */
#ifndef ZENO_TEXT_ROOM
#define ZENO_TEXT_ROOM (64 * 1024) /* the first room */
#endif
#define ZENO_ROOMS 40
static struct { char *bytes; size_t start, size; } zeno_rooms[ZENO_ROOMS];
static int zeno_room_count = 0;
static size_t zeno_text_top = 0;

/* The room `top` is in, or the one it is the end of. */
static int zeno_room_of(size_t top) {
    for (int k = 0; k < zeno_room_count; k++) {
        if (top < zeno_rooms[k].start + zeno_rooms[k].size) return k;
    }
    return zeno_room_count - 1;
}

static char *zeno_alloc_text(size_t size) {
    int k = zeno_room_count == 0 ? -1 : zeno_room_of(zeno_text_top);
    while (k < 0 || zeno_text_top + size > zeno_rooms[k].start + zeno_rooms[k].size) {
        k++;
        if (k == zeno_room_count) {
            if (k == ZENO_ROOMS) zeno_pool_full();
            size_t room = k == 0 ? (size_t)ZENO_TEXT_ROOM : zeno_rooms[k - 1].size * 2;
            while (room < size) room *= 2;
            zeno_rooms[k].bytes = malloc(room);
            if (zeno_rooms[k].bytes == NULL) zeno_pool_full();
            zeno_rooms[k].start = k == 0 ? 0 : zeno_rooms[k - 1].start + zeno_rooms[k - 1].size;
            zeno_rooms[k].size = room;
            zeno_room_count++;
        }
        zeno_text_top = zeno_rooms[k].start;
    }
    char *text = zeno_rooms[k].bytes + (zeno_text_top - zeno_rooms[k].start);
    zeno_text_top += size;
#ifdef ZENO_MEMORY_REPORT
    if (zeno_text_top > zeno_most_text) zeno_most_text = zeno_text_top;
#endif
#ifdef ZENO_MEMORY_READINGS
    if (zeno_text_top > zeno_text_most_read) zeno_text_most_read = zeno_text_top;
#endif /* ZENO_MEMORY_READINGS */
    return text;
}

/* Where in the chain `text` is, counted as `zeno_text_top` counts. */
static size_t zeno_text_place(const char *text) {
    for (int k = 0; k < zeno_room_count; k++) {
        if ((uintptr_t)text - (uintptr_t)zeno_rooms[k].bytes < (uintptr_t)zeno_rooms[k].size) {
            return zeno_rooms[k].start + (size_t)(text - zeno_rooms[k].bytes);
        }
    }
    return 0;
}
#else /* ZENO_HEAP */
#ifndef ZENO_TEXT_ROOM
#define ZENO_TEXT_ROOM 1024
#endif
static char zeno_text_room[ZENO_TEXT_ROOM];
static size_t zeno_text_top = 0;

static char *zeno_alloc_text(size_t size) {
    if (size > (size_t)ZENO_TEXT_ROOM - zeno_text_top) {
        zeno_sayf("error: a statement built more text than there is room for: the room is %d bytes, and --text-room gives it more\n",
                  (int)ZENO_TEXT_ROOM);
        zeno_stop(1);
    }
    char *text = zeno_text_room + zeno_text_top;
    zeno_text_top += size;
#ifdef ZENO_MEMORY_REPORT
    if (zeno_text_top > zeno_most_text) zeno_most_text = zeno_text_top;
#endif
#ifdef ZENO_MEMORY_READINGS
    if (zeno_text_top > zeno_text_most_read) zeno_text_most_read = zeno_text_top;
#endif /* ZENO_MEMORY_READINGS */
    return text;
}

/* Where in the room `text` is, counted as `zeno_text_top` counts. */
static size_t zeno_text_place(const char *text) {
    return (size_t)(text - zeno_text_room);
}
#endif /* ZENO_HEAP */

/* Text that is kept.
 *
 * Text can be in three places, and its address says which:
 *
 *     written in the program    in neither array. It is there for ever.
 *     the text room             built by the statement now running, or a
 *                               function's answer. Gone when that
 *                               statement is over.
 *     the pool                  kept: a variable, a field or a list holds
 *                               it, and frees it when it is done with it.
 *
 * So a str is never given away and never shared. Whatever keeps text has
 * its own copy, and text is never changed once made, so nobody can tell
 * a copy from the original. docs/text.md goes through it. */
#ifdef ZENO_HEAP
static bool zeno_in_pool(const char *text) {
    for (int k = zeno_piece_count - 1; k >= 0; k--) {
        if ((uintptr_t)text - (uintptr_t)zeno_pieces[k].bytes < (uintptr_t)zeno_pieces[k].size) return true;
    }
    return false;
}

static bool zeno_in_room(const char *text) {
    for (int k = zeno_room_count - 1; k >= 0; k--) {
        if ((uintptr_t)text - (uintptr_t)zeno_rooms[k].bytes < (uintptr_t)zeno_rooms[k].size) return true;
    }
    return false;
}
#else /* ZENO_HEAP */
static bool zeno_in_pool(const char *text) {
    return (uintptr_t)text - (uintptr_t)zeno_pool.bytes < (uintptr_t)ZENO_POOL;
}

static bool zeno_in_room(const char *text) {
    return (uintptr_t)text - (uintptr_t)zeno_text_room < (uintptr_t)ZENO_TEXT_ROOM;
}
#endif /* ZENO_HEAP */

/* `text` is about to be kept in a variable, a field or a list. Text
 * written in the program can be kept as it is. Anything else will not
 * last, or is somebody else's, so the keeper gets a copy of its own. */
static const char *zeno_text_keep(const char *text) {
    if (text == NULL || !(zeno_in_pool(text) || zeno_in_room(text))) return text;
    size_t size = strlen(text) + 1;
    char *kept = zeno_alloc_raw(size); /* every byte is written next */
    memcpy(kept, text, size);
    return kept;
}

/* Whatever kept `text` is done with it. Only a copy made by zeno_text_keep
 * is in the pool; for text written in the program there is nothing to do. */
static void zeno_text_drop(const char *text) {
    if (text != NULL && zeno_in_pool(text)) zeno_free((void *)text);
}

/* `text` was read from a place that a function may change: a variable at
 * the top of the file, a field, an item of a list. If it is a kept copy,
 * the statement gets a copy of its own in the text room. Then a function
 * called later in the statement can give the place new text, which frees
 * the old, and the statement is still holding good text. */
static const char *zeno_text_lend(const char *text) {
    if (text == NULL || !zeno_in_pool(text)) return text;
    size_t size = strlen(text) + 1;
    char *copy = zeno_alloc_text(size);
    memcpy(copy, text, size);
    return copy;
}

/* The same, for text that is leaving the place that kept it for good
 * (`names.pop()`): the statement gets it, and the kept copy is freed. */
static const char *zeno_text_take(const char *text) {
    const char *lent = zeno_text_lend(text);
    zeno_text_drop(text);
    return lent;
}

/* `return text`. `mark` is where the top of the text room was when the
 * `return` began. A function's answer travels in the text room: it is
 * moved down to `mark`, and the top is left just above it, so that the
 * statement that called the function finds it there and gives it back
 * with the rest of its text. Text that will outlast the call anyway
 * (written in the program, or the caller's own, lower in the room) is
 * given back as it is. */
static const char *zeno_text_return(size_t mark, const char *text) {
    bool above = text != NULL && zeno_in_room(text) && zeno_text_place(text) >= mark;
    if (text == NULL || !(above || zeno_in_pool(text))) {
        zeno_text_top = mark;
        return text;
    }
    size_t size = strlen(text) + 1;
    zeno_text_top = mark;
    char *answer = zeno_alloc_text(size);
    memmove(answer, text, size);
    return answer;
}

/* What a program built with `zeno build --memory` prints as it ends. A
 * program that ran to its last line should have no blocks left. */
#ifdef ZENO_MEMORY_REPORT
static void zeno_memory_report(void) {
    /* "1 block", "2 blocks": the report is read by people. */
    zeno_sayf("memory: %zu block%s made (%zu byte%s), at most %zu byte%s in use at once, no collector, %zu block%s left at the end\n",
              zeno_blocks_made, zeno_blocks_made == 1 ? "" : "s", zeno_bytes_made, zeno_bytes_made == 1 ? "" : "s",
              zeno_most_in_use, zeno_most_in_use == 1 ? "" : "s", zeno_blocks_held, zeno_blocks_held == 1 ? "" : "s");
#ifdef ZENO_HEAP
    zeno_sayf("pool: %zu byte%s taken from the system, in %d piece%s\n", zeno_pool_taken, zeno_pool_taken == 1 ? "" : "s",
              zeno_piece_count, zeno_piece_count == 1 ? "" : "s");
    zeno_sayf("text: at most %zu byte%s in use at once, in %d room%s\n", zeno_most_text,
              zeno_most_text == 1 ? "" : "s", zeno_room_count, zeno_room_count == 1 ? "" : "s");
#else /* ZENO_HEAP */
    zeno_sayf("pool: %zu byte%s taken, in a pool of %d\n", zeno_pool_top, zeno_pool_top == 1 ? "" : "s", (int)ZENO_POOL);
    zeno_sayf("text: at most %zu byte%s in use at once, in a room of %d\n", zeno_most_text,
              zeno_most_text == 1 ? "" : "s", (int)ZENO_TEXT_ROOM);
#endif /* ZENO_HEAP */
}
#endif

#ifdef ZENO_HEAP
/* The items of a small list come from the pool like anything else, and
 * those of a big one from the system (see zeno_rows_free). */
static void zeno_rows_made(size_t size, size_t was) {
#ifdef ZENO_MEMORY_REPORT
    zeno_blocks_made++;
    zeno_bytes_made += size;
    zeno_in_use += size - was;
    if (zeno_in_use > zeno_most_in_use) zeno_most_in_use = zeno_in_use;
#else
    (void)size;
    (void)was;
#endif
}

static char *zeno_alloc_rows(size_t size) {
    if (size < ZENO_BIG_ROWS) return zeno_alloc(size);
    size_t *start = calloc(1, 2 * sizeof(size_t) + size);
    if (start == NULL) zeno_pool_full();
    start[0] = size;
    zeno_head *head = (zeno_head *)(start + 2) - 1;
    head->step = ZENO_FROM_SYSTEM;
    head->asked = 1;
#ifdef ZENO_MEMORY_REPORT
    zeno_blocks_held++;
#endif
    zeno_rows_made(size, 0);
    return (char *)(start + 2);
}

/* Rows that came from the system, grown with `realloc`. */
static char *zeno_rows_regrow(char *rows, size_t size) {
    if (rows == NULL || size < ZENO_BIG_ROWS || ((zeno_head *)rows - 1)->step != ZENO_FROM_SYSTEM) return NULL;
    size_t *start = (size_t *)rows - 2;
    size_t was = start[0];
    start = realloc(start, 2 * sizeof(size_t) + size);
    if (start == NULL) zeno_pool_full();
    start[0] = size;
    zeno_rows_made(size, was);
    return (char *)(start + 2);
}
#else /* ZENO_HEAP */
/* The items of a list come from the pool like anything else. */
static char *zeno_alloc_rows(size_t size) {
    return zeno_alloc(size);
}
#endif /* ZENO_HEAP */

#endif /* ZENO_NO_COLLECTOR */

#ifdef ZENO_NO_COLLECTOR
/* With no collector nothing guards a page: the rows of numbers are rows. */
static char *zeno_alloc_number_rows(size_t size) {
    return zeno_alloc_rows(size);
}
#endif /* ZENO_NO_COLLECTOR */

/* The items of a list, given room for `size` bytes, of which the first
 * `used` are kept: rows of anything, or (`numbers`) of sized numbers. */
static char *zeno_any_rows_grow(char *rows, size_t used, size_t size, bool numbers) {
#ifdef ZENO_HEAP
    char *grown = zeno_rows_regrow(rows, size);
    if (grown != NULL) return grown;
#endif /* ZENO_HEAP */
    char *moved = numbers ? zeno_alloc_number_rows(size) : zeno_alloc_rows(size);
    if (used > 0) memcpy(moved, rows, used);
    zeno_free(rows);
    return moved;
}

static char *zeno_rows_grow(char *rows, size_t used, size_t size) {
    return zeno_any_rows_grow(rows, used, size, false);
}

static char *zeno_number_rows_grow(char *rows, size_t used, size_t size) {
    return zeno_any_rows_grow(rows, used, size, true);
}

/* ------------------------------------------------------------------- Errors
 *
 * An error value is what `ValueError("bad")` makes, what `raise` sends and
 * what `except ValueError as err` receives.
 */
typedef struct {
    const char *kind;    /* "ValueError", or the name of a class */
    const char *message; /* what `print(err)` shows */
    void *object;        /* the object itself, when an object was raised */
#ifdef ZENO_NO_COLLECTOR
    void (*drop)(void *); /* what frees `object`, when it is one */
#endif /* ZENO_NO_COLLECTOR */
} zeno_error;

#ifndef ZENO_NO_COLLECTOR

static zeno_error *zeno_error_new(const char *kind, const char *message, void *object) {
    zeno_error *error = (zeno_error *)zeno_alloc(sizeof(zeno_error));
    error->kind = kind;
    error->message = message;
    error->object = object;
    return error;
}

#else /* ZENO_NO_COLLECTOR */

/* With no collector, an error is one block that is freed when the `except`
 * that caught it ends. The message is often text that was built for it,
 * which will not last that long, so the error keeps a copy of its own,
 * in the same block. */
static zeno_error *zeno_error_new(const char *kind, const char *message, void *object) {
    size_t length = strlen(message) + 1;
    zeno_error *error = (zeno_error *)zeno_alloc(sizeof(zeno_error) + length);
    char *kept = (char *)(error + 1);
    memcpy(kept, message, length);
    error->kind = kind;
    error->message = kept;
    error->object = object;
    return error;
}

/* `raise Overload(channel, name)`: an object travelling as an error.
 * `drop` is the function the compiler wrote to free such an object, with
 * whatever text it keeps. */
static zeno_error *zeno_error_of(const char *kind, const char *message, void *object, void (*drop)(void *)) {
    zeno_error *error = zeno_error_new(kind, message, object);
    error->drop = drop;
    return error;
}

/* The `except` block that caught `error` is over: free the error, and the
 * object that was raised, if there was one. */
static void zeno_error_drop(zeno_error *error) {
    if (error == NULL) return;
    if (error->drop != NULL) {
        error->drop(error->object);
    } else {
        zeno_free(error->object);
    }
    zeno_free(error);
}

#endif /* ZENO_NO_COLLECTOR */

static bool zeno_error_same(zeno_error *a, zeno_error *b) {
    return strcmp(a->kind, b->kind) == 0 && strcmp(a->message, b->message) == 0;
}

/* The error on its way to an `except`, and where it was raised. */
static zeno_error *zeno_raised = NULL;
#ifndef ZENO_MINIMAL
static int zeno_raised_line = 0;
static int zeno_raised_col = 0;
#endif /* ZENO_MINIMAL */

/* Nobody caught it: print what `zeno run` prints, and stop. */
ZENO_NORETURN static void zeno_uncaught(void) {
#ifndef ZENO_MINIMAL
    zeno_sayf("error: uncaught %s: %s\n --> %s:%d:%d\n", zeno_kind_shown(zeno_raised->kind), zeno_raised->message,
              zeno_file_of(zeno_raised_line), zeno_line_of(zeno_raised_line), zeno_raised_col);
#else /* ZENO_MINIMAL */
    zeno_sayf("error: uncaught %s: %s\n", zeno_kind_shown(zeno_raised->kind), zeno_raised->message);
#endif /* ZENO_MINIMAL */
    zeno_stop(1);
}

#ifndef ZENO_FIRMWARE

/* How an error travels in an ordinary build: it jumps.
 *
 * One of these exists for each `try` that is running: the place to come
 * back to if something inside it raises. They form a chain, innermost
 * first, so a `try` inside a `try` is found before the one around it.
 *
 * `setjmp` remembers a place in the program and `longjmp` goes back to it,
 * out of however many function calls lie in between. A `try` that raises
 * nothing costs one `setjmp`, and code outside any `try` costs nothing. */
typedef struct zeno_try {
    jmp_buf place;
    struct zeno_try *outer;
} zeno_try;

static zeno_try *zeno_trying = NULL;

/* `raise`. Inside a `try`, go to its `except` blocks. Outside every `try`,
 * nobody can catch it. */
ZENO_NORETURN static void zeno_raise(zeno_error *error, int line, int col) {
    zeno_raised = error;
#ifndef ZENO_MINIMAL
    zeno_raised_line = line;
    zeno_raised_col = col;
#endif /* ZENO_MINIMAL */
    if (zeno_trying == NULL) zeno_uncaught();
    zeno_try *handler = zeno_trying;
    zeno_trying = handler->outer; /* that `try` is over, whatever happens next */
    zeno_longjmp(handler->place);
}

/* No `except` of this `try` wanted the error: pass it outward unchanged. */
ZENO_NORETURN static void zeno_raise_again(void) {
#ifndef ZENO_MINIMAL
    zeno_raise(zeno_raised, zeno_raised_line, zeno_raised_col);
#else /* ZENO_MINIMAL */
    zeno_raise(zeno_raised);
#endif /* ZENO_MINIMAL */
}

/* Does `except Kind` catch the error on its way? */
static bool zeno_caught(const char *kind) {
    return strcmp(zeno_raised->kind, kind) == 0;
}

/* An error the runtime itself finds, such as a division by zero. */
ZENO_NORETURN static void zeno_fail(const char *kind, const char *message, int line, int col) {
    zeno_raise(zeno_error_new(kind, message, NULL), line, col);
}

#else /* ZENO_FIRMWARE */

/* How an error travels in a firmware build (`zeno build --firmware`): as
 * a value. Nothing jumps out of a function, which is what coding
 * standards for firmware ask for.
 *
 * A function that can raise returns `true` when all went well and `false`
 * when it did not, and gives its answer through a pointer. `raise` notes
 * the error here and returns `false`. Each caller tests what came back,
 * and either goes to its own `except` or returns `false` in its turn. */
static void zeno_note(zeno_error *error, int line, int col) {
    zeno_raised = error;
#ifndef ZENO_MINIMAL
    zeno_raised_line = line;
    zeno_raised_col = col;
#endif /* ZENO_MINIMAL */
}

/* Does `except Kind` catch this error? */
static bool zeno_is(const zeno_error *error, const char *kind) {
    return strcmp(error->kind, kind) == 0;
}

/* An error the runtime itself finds, such as a division by zero or an
 * index past the end. In a firmware build these are faults: they stop the
 * program, and no `except` sees them. (Making them catchable would put a
 * test after nearly every line of every function. On a real board this is
 * where the fault handler would be called.) */
ZENO_NORETURN static void zeno_fail(const char *kind, const char *message, int line, int col) {
    zeno_note(zeno_error_new(kind, message, NULL), line, col);
    zeno_uncaught();
}

#endif /* ZENO_FIRMWARE */

/* A mistake in the program itself, which `try` does not catch (see
 * decisions.md 4.1). The checker finds nearly all of these before the
 * program is built, so there is very little left to report here. */
#ifndef ZENO_MINIMAL
ZENO_NORETURN static void zeno_bug(const char *message, int line, int col) {
    zeno_sayf("error: %s\n --> %s:%d:%d\n", message, zeno_file_of(line), zeno_line_of(line), col);
    zeno_stop(1);
}
#endif /* ZENO_MINIMAL */

static void zeno_overflow(int line, int col) {
    zeno_fail("OverflowError", "the result is too big for an int", line, col);
}

static void zeno_by_zero(int line, int col) {
    zeno_fail("ZeroDivisionError", "division by zero", line, col);
}

/* ------------------------------------------------------------ Whole numbers
 *
 * In C, a signed overflow is undefined: the compiler may do anything. Zeno
 * says it is an OverflowError, so every operation is checked.
 *
 * The four functions that follow say whether a sum, a difference or a
 * product is too big, and hand it over when it is not. Each is written
 * twice. The __builtin_ functions are how GCC and Clang expose the
 * processor's own overflow flag: one instruction after the sum. The
 * plain C is for every other compiler (`ZENO_PLAIN_C`, at the top of
 * this file), and never works out a number that does not fit, since
 * that is the thing C leaves undefined.
 */

/* a + b. Added as numbers with no sign, which C lets wrap round, the sum
 * overflowed when a and b have one sign and it has the other. */
static bool zeno_add_overflows(int64_t a, int64_t b, int64_t *sum) {
#ifndef ZENO_PLAIN_C
    return __builtin_add_overflow(a, b, sum);
#else
    uint64_t wrapped = (uint64_t)a + (uint64_t)b;
    if ((((uint64_t)a ^ wrapped) & ((uint64_t)b ^ wrapped)) >> 63 != 0) return true;
    *sum = a + b;
    return false;
#endif
}

/* a - b overflowed when a and b have different signs, and the difference
 * has not the sign of a. */
static bool zeno_sub_overflows(int64_t a, int64_t b, int64_t *difference) {
#ifndef ZENO_PLAIN_C
    return __builtin_sub_overflow(a, b, difference);
#else
    uint64_t wrapped = (uint64_t)a - (uint64_t)b;
    if ((((uint64_t)a ^ (uint64_t)b) & ((uint64_t)a ^ wrapped)) >> 63 != 0) return true;
    *difference = a - b;
    return false;
#endif
}

/* a * b for two numbers with no sign. Each is taken as two halves of 32
 * bits, a = a1 * 2^32 + a0, so that every product of two halves fits in
 * 64 bits:
 *
 *     a * b = a1 * b1 * 2^64 + (a1 * b0 + a0 * b1) * 2^32 + a0 * b0
 *
 * The first part fits only when it is 0: a1 or b1 is 0, which leaves
 * one of the two products in the middle. That one is moved up 32 bits,
 * so it must itself fit in 32 bits. And adding the last part must not
 * carry out of the top. */
static bool zeno_mul_overflows_u64(uint64_t a, uint64_t b, uint64_t *product) {
#ifndef ZENO_PLAIN_C
    return __builtin_mul_overflow(a, b, product);
#else
    uint32_t a1 = (uint32_t)(a >> 32), a0 = (uint32_t)a, b1 = (uint32_t)(b >> 32), b0 = (uint32_t)b;
    if (a1 != 0 && b1 != 0) return true;
    uint64_t middle = (uint64_t)a1 * b0 + (uint64_t)a0 * b1;
    if (middle >> 32 != 0) return true;
    uint64_t low = (uint64_t)a0 * b0;
    uint64_t all = (middle << 32) + low;
    if (all < low) return true;
    *product = all;
    return false;
#endif
}

/* a * b. The two are multiplied with their signs taken off, and the
 * product has to fit with its sign put back: below zero there is room
 * for one more, since the smallest int is -2^63 and the biggest is
 * 2^63 - 1. */
static bool zeno_mul_overflows(int64_t a, int64_t b, int64_t *product) {
#ifndef ZENO_PLAIN_C
    return __builtin_mul_overflow(a, b, product);
#else
    uint64_t size;
    uint64_t size_a = a < 0 ? 0 - (uint64_t)a : (uint64_t)a, size_b = b < 0 ? 0 - (uint64_t)b : (uint64_t)b;
    if (zeno_mul_overflows_u64(size_a, size_b, &size)) return true;
    if (size > (uint64_t)INT64_MAX + ((a < 0) != (b < 0) ? 1 : 0)) return true;
    *product = a * b;
    return false;
#endif
}

static int64_t zeno_add(int64_t a, int64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    int64_t result;
    if (zeno_add_overflows(a, b, &result)) zeno_overflow(line, col);
    return result;
#else /* ZENO_MINIMAL */
    return a + b;
#endif /* ZENO_MINIMAL */
}

static int64_t zeno_sub(int64_t a, int64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    int64_t result;
    if (zeno_sub_overflows(a, b, &result)) zeno_overflow(line, col);
    return result;
#else /* ZENO_MINIMAL */
    return a - b;
#endif /* ZENO_MINIMAL */
}

static int64_t zeno_mul(int64_t a, int64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    int64_t result;
    if (zeno_mul_overflows(a, b, &result)) zeno_overflow(line, col);
    return result;
#else /* ZENO_MINIMAL */
    return a * b;
#endif /* ZENO_MINIMAL */
}

static int64_t zeno_neg(int64_t a, int line, int col) {
#ifndef ZENO_MINIMAL
    return zeno_sub(0, a, line, col);
#else /* ZENO_MINIMAL */
    return -a;
#endif /* ZENO_MINIMAL */
}

static int64_t zeno_abs(int64_t a, int line, int col) {
#ifndef ZENO_MINIMAL
    return a < 0 ? zeno_neg(a, line, col) : a;
#else /* ZENO_MINIMAL */
    return a < 0 ? -a : a;
#endif /* ZENO_MINIMAL */
}

/* `//` rounds down. C rounds toward zero, so step down once more when the
 * signs differ and the division was not exact. */
static int64_t zeno_floordiv(int64_t a, int64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    if (b == 0) zeno_by_zero(line, col);
    if (a == INT64_MIN && b == -1) zeno_overflow(line, col);
#endif /* ZENO_MINIMAL */
    int64_t q = a / b;
    if ((a ^ b) < 0 && a % b != 0) q -= 1;
    return q;
}

/* `a // 2`, `a // 4` and so on: `a` with its bits moved `by` places
 * down, which rounds down for a number below zero too. C leaves the
 * shift of a number below zero to the compiler, so it is done on the
 * number turned over; a C compiler makes one instruction of it. */
static int64_t zeno_halved(int64_t a, int by) {
    return a < 0 ? ~(~a >> by) : a >> by;
}

/* `%` takes the sign of the right side, to pair with `//`. */
static int64_t zeno_mod(int64_t a, int64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    if (b == 0) zeno_by_zero(line, col);
    if (b == -1) return 0; /* also avoids INT64_MIN % -1, which C leaves undefined */
#else /* ZENO_MINIMAL */
    if (b == -1) return 0; /* INT64_MIN % -1 is one C leaves undefined */
#endif /* ZENO_MINIMAL */
    int64_t r = a % b;
    /* Signs first: a branch on them is almost always guessed right,
       while one on `r != 0` is not (decision 23.5). */
    if ((r ^ b) < 0 && r != 0) r += b;
    return r;
}

static int64_t zeno_pow(int64_t base, int64_t power, int line, int col) {
#ifndef ZENO_MINIMAL
    if (power < 0) {
        zeno_fail("ValueError",
                  "a whole number cannot be raised to a negative power. Use a float, as in `2.0 ** -1`",
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    /* These never overflow, however big the power, so answer them directly
     * instead of looping. */
    if (base == 1 || power == 0) return 1;
    if (base == 0) return 0;
    if (base == -1) return power % 2 == 0 ? 1 : -1;
    int64_t result = 1;
#ifndef ZENO_MINIMAL
    for (int64_t i = 0; i < power; i++) result = zeno_mul(result, base, line, col);
#else /* ZENO_MINIMAL */
    for (int64_t i = 0; i < power; i++) result *= base;
#endif /* ZENO_MINIMAL */
    return result;
}

/* How many numbers `range(start, stop, step)` holds. */
static int64_t zeno_range_count(int64_t start, int64_t stop, int64_t step, int line, int col) {
#ifndef ZENO_MINIMAL
    if (step == 0) zeno_fail("ValueError", "the step of a range cannot be 0", line, col);
#endif /* ZENO_MINIMAL */
    if (step > 0 && start < stop) {
        return (int64_t)(((uint64_t)stop - (uint64_t)start - 1) / (uint64_t)step) + 1;
    }
    if (step < 0 && start > stop) {
        return (int64_t)(((uint64_t)start - (uint64_t)stop - 1) / (0 - (uint64_t)step)) + 1;
    }
    return 0;
}

/* ------------------------------------------------------------------- Floats */

/* `ZENO_UNCHECKED` is `zeno build --fast` (decision 23.1): the checks a
 * correct program never fails are left out, as C and Rust leave them out.
 * A float divided by zero is then infinity, the square root of a number
 * below zero is NaN, and a list read out of range reads whatever memory
 * is there. A whole number divided by zero is still caught: C would stop
 * the program with a signal, or worse. */
static double zeno_div(double a, double b, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (b == 0.0) zeno_by_zero(line, col);
#else
    (void)line;
    (void)col;
#endif
    return a / b;
}

static double zeno_floordiv_float(double a, double b, int line, int col) {
#ifndef ZENO_MINIMAL
    return floor(zeno_div(a, b, line, col));
#else /* ZENO_MINIMAL */
    return floor(a / b);
#endif /* ZENO_MINIMAL */
}

static double zeno_mod_float(double a, double b, int line, int col) {
#ifndef ZENO_MINIMAL
    if (b == 0.0) zeno_by_zero(line, col);
#endif /* ZENO_MINIMAL */
    /* Past 2**49 the quotient has no fraction left and the plain way
     * goes wrong, so there, and for an endless b, fmod is exact
     * (audit ENGINES-9). */
    if (isinf(b) || fabs(a / b) >= 562949953421312.0) {
        double r = fmod(a, b);
        if (r != 0.0 && (r < 0.0) != (b < 0.0)) r += b;
        return r;
    }
    return a - b * floor(a / b);
}

/* A float to a whole number, dropping the fraction. Too big a float gives
 * the biggest int, as it does in `zeno run`. */
static int64_t zeno_whole(double x) {
    if (x != x) return 0;
    if (x >= 9223372036854775807.0) return INT64_MAX;
    if (x <= -9223372036854775808.0) return INT64_MIN;
    return (int64_t)x;
}

/* `min` and `max` keep the earlier value when two are equal. */
static int64_t zeno_min(int64_t a, int64_t b) { return b < a ? b : a; }
static int64_t zeno_max(int64_t a, int64_t b) { return b > a ? b : a; }
static double zeno_min_float(double a, double b) { return b < a ? b : a; }
static double zeno_max_float(double a, double b) { return b > a ? b : a; }

/* ------------------------------------------------------------------ Strings
 *
 * A Zeno str is a C string: bytes of UTF-8 ending in a zero byte.
 */

static const char *zeno_copy(const char *text, size_t length) {
    char *copy = zeno_alloc_text(length + 1);
    memcpy(copy, text, length);
    copy[length] = '\0';
    return copy;
}

/* A piece of text that a new list is about to hold: one word of
 * `text.split()`, one character of `for c in text`. With a collector it
 * is text like any other. With none, a list keeps its own copies of its
 * items (docs/text.md), so the piece is made in the pool to begin with
 * and never passes through the text room. */
/* Every text of one ASCII character, made once. `for ch in text` and
 * `text.split("")` hand these out instead of making a block for each
 * character: a block costs a trip to the allocator (and, with a collector,
 * a place in its table), where this costs nothing. They are written into
 * the program like a literal, so with no collector nothing frees them,
 * which is right: only text in the pool is ever given back. */
static const char zeno_ascii[128][2] = {
#define ZENO_A(n) {(char)(n), 0}, {(char)(n + 1), 0}, {(char)(n + 2), 0}, {(char)(n + 3), 0}
#define ZENO_B(n) ZENO_A(n), ZENO_A(n + 4), ZENO_A(n + 8), ZENO_A(n + 12)
    ZENO_B(0), ZENO_B(16), ZENO_B(32), ZENO_B(48), ZENO_B(64), ZENO_B(80), ZENO_B(96), ZENO_B(112)
#undef ZENO_B
#undef ZENO_A
};

static const char *zeno_piece(const char *text, size_t length) {
    if (length == 1 && (unsigned char)text[0] < 128 && text[0] != '\0') return zeno_ascii[(unsigned char)text[0]];
#ifdef ZENO_NO_COLLECTOR
    char *piece = zeno_alloc(length + 1); /* wiped, so it ends in a zero */
    memcpy(piece, text, length);
    return piece;
#else /* ZENO_NO_COLLECTOR */
    return zeno_copy(text, length);
#endif /* ZENO_NO_COLLECTOR */
}

/* Join `count` strings into a new one. This is what an f-string becomes. */
static const char *zeno_join(int count, ...) {
    va_list parts;
    size_t length = 0;
    va_start(parts, count);
    for (int i = 0; i < count; i++) length += strlen(va_arg(parts, const char *));
    va_end(parts);

    char *joined = zeno_alloc_text(length + 1);
    char *end = joined;
    va_start(parts, count);
    for (int i = 0; i < count; i++) {
        const char *part = va_arg(parts, const char *);
        size_t n = strlen(part);
        memcpy(end, part, n);
        end += n;
    }
    va_end(parts);
    *end = '\0';
    return joined;
}

/* `len` counts characters, not bytes. In UTF-8 every character has exactly
 * one byte that does not look like 10xxxxxx, so count those. */
static int64_t zeno_len(const char *text) {
    int64_t count = 0;
    for (; *text != '\0'; text++) {
        if (((unsigned char)*text & 0xC0) != 0x80) count++;
    }
    return count;
}

/* Digits written from the right, two at a time from a table: snprintf
 * reads a format first, and on a program that turns millions of numbers
 * into text that was most of its time (decision 23.2). */
static const char zeno_digit_pairs[] =
    "00010203040506070809101112131415161718192021222324252627282930313233343536373839"
    "40414243444546474849505152535455565758596061626364656667686970717273747576777879"
    "8081828384858687888990919293949596979899";

static const char *zeno_str_int(int64_t n) {
    char buffer[24];
    char *end = buffer + sizeof buffer, *p = end;
    uint64_t u = n < 0 ? 0 - (uint64_t)n : (uint64_t)n;
    while (u >= 100) {
        unsigned pair = (unsigned)(u % 100) * 2;
        u /= 100;
        *--p = zeno_digit_pairs[pair + 1];
        *--p = zeno_digit_pairs[pair];
    }
    if (u >= 10) {
        *--p = zeno_digit_pairs[u * 2 + 1];
        *--p = zeno_digit_pairs[u * 2];
    } else {
        *--p = (char)('0' + u);
    }
    if (n < 0) *--p = '-';
    return zeno_copy(p, (size_t)(end - p));
}

/* A u64 as text (decision 42): the same digits, with no sign. */
static const char *zeno_str_u64(uint64_t u) {
    char buffer[24];
    char *end = buffer + sizeof buffer, *p = end;
    do {
        *--p = (char)('0' + u % 10);
        u /= 10;
    } while (u != 0);
    return zeno_copy(p, (size_t)(end - p));
}

static const char *zeno_str_bool(bool b) {
    return b ? "true" : "false";
}

/* ------------------------------------------------ A float and its digits
 *
 * Three things are done here with whole numbers, and with no help
 * from the C library: a float is made into the fewest digits that name
 * it, a float is written with a fixed number of decimals, and text is
 * read as the nearest float (decision 53). Each is exact. `snprintf`
 * and `strtod` do the same on a computer. A chip has to carry them,
 * 28 KB of flash on an ARM Cortex-M3, and they do not answer alike on
 * every C library.
 *
 * A float is a whole number times a power of two: 0.1 is
 * 3602879701896397 / 2^55. Working out its digits in base ten exactly
 * can take whole numbers of more than a thousand bits, so the sums are
 * done on numbers kept as a row of 32-bit words, the lowest word first,
 * with their length beside them. Each function gives the new length. */

/* How many words hold the numbers a float's digits are worked out with
 * (they stay under 1,200 bits), and the numbers text is read with (under
 * 3,800 bits). No more than ZENO_READ_DIGITS digits of a text are kept:
 * a text that lies exactly between two floats never has more than 767,
 * so with these and a note of whether anything but 0 followed, the
 * nearest float is still the right one. */
#define ZENO_DIGIT_WORDS 40
#define ZENO_READ_WORDS 120
#define ZENO_READ_DIGITS 770

static int zeno_big_set(uint32_t *a, uint64_t value) {
    a[0] = (uint32_t)value;
    a[1] = (uint32_t)(value >> 32);
    return a[1] != 0 ? 2 : a[0] != 0 ? 1 : 0;
}

/* How many bits a has: 0 for 0, 3 for 5. */
static int zeno_big_bits(const uint32_t *a, int n) {
    if (n == 0) return 0;
    int bits = (n - 1) * 32;
    for (uint32_t top = a[n - 1]; top != 0; top >>= 1) bits++;
    return bits;
}

/* a = a * by */
static int zeno_big_times(uint32_t *a, int n, uint32_t by) {
    uint64_t carry = 0;
    for (int i = 0; i < n; i++) {
        carry += (uint64_t)a[i] * by;
        a[i] = (uint32_t)carry;
        carry >>= 32;
    }
    if (carry != 0) a[n++] = (uint32_t)carry;
    return n;
}

/* a = a * 10^power */
static int zeno_big_times_ten_to(uint32_t *a, int n, int power) {
    static const uint32_t tens[] = {1, 10, 100, 1000, 10000, 100000, 1000000, 10000000, 100000000};
    for (; power >= 9; power -= 9) n = zeno_big_times(a, n, 1000000000u);
    return power > 0 ? zeno_big_times(a, n, tens[power]) : n;
}

/* a = a + more, for a small number */
static int zeno_big_plus(uint32_t *a, int n, uint32_t more) {
    for (int i = 0; more != 0; i++) {
        if (i == n) {
            a[n++] = more;
            break;
        }
        uint64_t sum = (uint64_t)a[i] + more;
        a[i] = (uint32_t)sum;
        more = (uint32_t)(sum >> 32);
    }
    return n;
}

/* a = a * 2^bits */
static int zeno_big_shift(uint32_t *a, int n, int bits) {
    if (n == 0) return 0;
    int words = bits / 32, rest = bits % 32;
    uint32_t spill = rest == 0 ? 0 : a[n - 1] >> (32 - rest);
    for (int i = n - 1; i >= 0; i--) {
        uint32_t low = i > 0 && rest != 0 ? a[i - 1] >> (32 - rest) : 0;
        a[i + words] = (a[i] << rest) | low;
    }
    for (int i = 0; i < words; i++) a[i] = 0;
    n += words;
    if (spill != 0) a[n++] = spill;
    return n;
}

/* a = a / 2, with what does not divide dropped */
static int zeno_big_halve(uint32_t *a, int n) {
    for (int i = 0; i < n; i++) a[i] = (a[i] >> 1) | (i + 1 < n ? a[i + 1] << 31 : 0);
    return n > 0 && a[n - 1] == 0 ? n - 1 : n;
}

/* -1, 0 or 1, as a is below b, the same, or above it. */
static int zeno_big_compare(const uint32_t *a, int an, const uint32_t *b, int bn) {
    if (an != bn) return an < bn ? -1 : 1;
    for (int i = an - 1; i >= 0; i--) {
        if (a[i] != b[i]) return a[i] < b[i] ? -1 : 1;
    }
    return 0;
}

/* a = a + b */
static int zeno_big_add(uint32_t *a, int an, const uint32_t *b, int bn) {
    uint64_t carry = 0;
    int n = an > bn ? an : bn;
    for (int i = 0; i < n; i++) {
        carry += (uint64_t)(i < an ? a[i] : 0) + (i < bn ? b[i] : 0);
        a[i] = (uint32_t)carry;
        carry >>= 32;
    }
    if (carry != 0) a[n++] = (uint32_t)carry;
    return n;
}

/* a = a - b, for an a that is not below b */
static int zeno_big_subtract(uint32_t *a, int an, const uint32_t *b, int bn) {
    uint64_t borrow = 0;
    for (int i = 0; i < an; i++) {
        uint64_t take = (uint64_t)(i < bn ? b[i] : 0) + borrow;
        borrow = (uint64_t)a[i] < take;
        a[i] = (uint32_t)((uint64_t)a[i] - take);
    }
    while (an > 0 && a[an - 1] == 0) an--;
    return an;
}

/* a = a / by, and what is left over is given back */
static uint32_t zeno_big_divide(uint32_t *a, int *n, uint32_t by) {
    uint64_t left = 0;
    for (int i = *n - 1; i >= 0; i--) {
        left = (left << 32) | a[i];
        a[i] = (uint32_t)(left / by);
        left %= by;
    }
    while (*n > 0 && a[*n - 1] == 0) (*n)--;
    return (uint32_t)left;
}

/* What a has from 2^under up, a small number, which is taken out of a. */
static uint32_t zeno_big_take(uint32_t *a, int *n, int under) {
    int word = under / 32, bit = under % 32;
    if (word >= *n) return 0;
    uint32_t taken = a[word] >> bit;
    if (bit != 0 && word + 1 < *n) taken |= a[word + 1] << (32 - bit);
    a[word] &= (UINT32_C(1) << bit) - 1;
    *n = word + 1;
    while (*n > 0 && a[*n - 1] == 0) (*n)--;
    return taken;
}

/* The digits of mantissa * 2^exponent, a number above zero. They are
 * written to `digits`, and how many there are is given back. The number
 * is 0.d1d2d3... times 10^*point.
 *
 * Each float owns a stretch of the number line: every number nearer to
 * it than to the float on either side. Any digits inside that stretch
 * read back as this float. The float below is as far away as the one
 * above, unless this float is the first of its power of two (`narrow`),
 * when the one below is half as far. The two ends of the stretch belong
 * to the float whose mantissa is even, which is where a reader that
 * rounds to even sends them.
 *
 * The method is Steele and White's, as Burger and Dybvig wrote it down
 * ("Printing Floating-Point Numbers Quickly and Accurately", 1996).
 * `r / s` is the part of the number not yet written, and `above / s`
 * and `below / s` are how far the stretch still reaches each way. A
 * digit is taken off the front of r, and then: is what has been written
 * so far, or that with its last digit one higher, inside the stretch?
 *
 * A float stops at the first length where either is (the fewest digits
 * that name it), and takes the nearer of the two, or the even one when
 * they are as near (decision 24.21). An f32 (`rounded`) is rounded from
 * its exact value at each length in turn, and stops at the first length
 * where that reads back (decision 41.8). */
static int zeno_float_digits(uint64_t mantissa, int exponent, bool narrow, bool rounded, char *digits, int *point) {
    uint32_t r[ZENO_DIGIT_WORDS], s[ZENO_DIGIT_WORDS], above[ZENO_DIGIT_WORDS], below[ZENO_DIGIT_WORDS], sum[ZENO_DIGIT_WORDS];
    bool even = (mantissa & 1) == 0;
    int twos = narrow ? 2 : 1;
    int rn = zeno_big_set(r, mantissa), sn = zeno_big_set(s, 1);
    int an = zeno_big_set(above, 1), bn = zeno_big_set(below, 1);
    if (exponent >= 0) {
        rn = zeno_big_shift(r, rn, exponent + twos);
        sn = zeno_big_shift(s, sn, twos);
        an = zeno_big_shift(above, an, exponent + twos - 1);
        bn = zeno_big_shift(below, bn, exponent);
    } else {
        rn = zeno_big_shift(r, rn, twos);
        sn = zeno_big_shift(s, sn, twos - exponent);
        an = zeno_big_shift(above, an, twos - 1);
    }

    /* Which power of ten the number is under. The number is from 2^two
     * to twice that, so it is over 10^floor(two * log10(2)); and
     * 78913 / 2^18 is near enough to log10(2) for every float. The
     * guess is right or one too low, and is then put right. */
    int two = exponent - 1;
    for (uint64_t left = mantissa; left != 0; left >>= 1) two++;
    int power = two >= 0 ? (two * 78913 >> 18) + 1 : 1 - ((-two * 78913 + 262143) >> 18);
    if (power >= 0) {
        sn = zeno_big_times_ten_to(s, sn, power);
    } else {
        rn = zeno_big_times_ten_to(r, rn, -power);
        an = zeno_big_times_ten_to(above, an, -power);
        bn = zeno_big_times_ten_to(below, bn, -power);
    }
    memcpy(sum, r, (size_t)rn * sizeof *r);
    int reach = zeno_big_compare(sum, zeno_big_add(sum, rn, above, an), s, sn);
    if (even ? reach >= 0 : reach > 0) {
        power++;
    } else {
        rn = zeno_big_times(r, rn, 10);
        an = zeno_big_times(above, an, 10);
        bn = zeno_big_times(below, bn, 10);
    }
    *point = power;

    int count = 0;
    for (;;) {
        int digit = 0;
        while (zeno_big_compare(r, rn, s, sn) >= 0) {
            rn = zeno_big_subtract(r, rn, s, sn);
            digit++;
        }
        /* Written so far, is it inside the stretch? And with one more? */
        int low = zeno_big_compare(r, rn, below, bn);
        bool as_it_is = even ? low <= 0 : low < 0;
        memcpy(sum, r, (size_t)rn * sizeof *r);
        int high = zeno_big_compare(sum, zeno_big_add(sum, rn, above, an), s, sn);
        bool one_more = even ? high >= 0 : high > 0;
        /* Which of the two is nearer to the number itself? */
        memcpy(sum, r, (size_t)rn * sizeof *r);
        int half = zeno_big_compare(sum, zeno_big_shift(sum, rn, 1), s, sn);
        bool up = half > 0 || (half == 0 && (digit & 1) != 0);
        bool done = rounded ? (up ? one_more : as_it_is) : (as_it_is || one_more);
        if (done || count == 17) {
            if (!rounded && as_it_is != one_more) up = one_more;
            digits[count++] = (char)('0' + digit + (up ? 1 : 0));
            return count;
        }
        digits[count++] = (char)('0' + digit);
        rn = zeno_big_times(r, rn, 10);
        an = zeno_big_times(above, an, 10);
        bn = zeno_big_times(below, bn, 10);
    }
}

/* Digits as Zeno shows a float: always with a `.0` or an exponent, so
 * that it cannot be taken for an int, and with an exponent below 0.0001
 * and from 1e16. Gives where the text ends. */
static char *zeno_float_layout(char *o, bool negative, const char *digits, int count, int point) {
    while (count > 1 && digits[count - 1] == '0') count--; /* 1.50 is 1.5 */
    int exponent = point - 1;
    if (negative) *o++ = '-';
    if (exponent < -4 || exponent >= 16) {
        /* Very small or very big: 1.5e-7 */
        *o++ = digits[0];
        if (count > 1) {
            *o++ = '.';
            for (int i = 1; i < count; i++) *o++ = digits[i];
        }
        *o++ = 'e';
        if (exponent < 0) *o++ = '-';
        int size = exponent < 0 ? -exponent : exponent;
        if (size >= 100) *o++ = (char)('0' + size / 100);
        if (size >= 10) *o++ = (char)('0' + size / 10 % 10);
        *o++ = (char)('0' + size % 10);
    } else if (exponent < 0) {
        /* 0.00123 */
        *o++ = '0';
        *o++ = '.';
        for (int i = 0; i < -exponent - 1; i++) *o++ = '0';
        for (int i = 0; i < count; i++) *o++ = digits[i];
    } else {
        /* 123.45, or 1200.0 */
        for (int i = 0; i <= exponent; i++) *o++ = i < count ? digits[i] : '0';
        *o++ = '.';
        if (count <= exponent + 1) *o++ = '0';
        for (int i = exponent + 1; i < count; i++) *o++ = digits[i];
    }
    *o = '\0';
    return o;
}

/* A float as text: the fewest digits that read back as the same float, and
 * always with a `.0` or an exponent so it cannot be mistaken for an int.
 * 0.1 + 0.2 prints as 0.30000000000000004, and 3.0 as 3.0. The text is
 * written to `out`, unless it is one of the three that are always the
 * same. */
static const char *zeno_float_text(double x, char out[64]) {
    if (x != x) return "NaN";
    if (x == INFINITY) return "inf";
    if (x == -INFINITY) return "-inf";
    uint64_t bits;
    memcpy(&bits, &x, sizeof bits);
    uint64_t fraction = bits & ((UINT64_C(1) << 52) - 1);
    int field = (int)(bits >> 52) & 0x7FF;
    char digits[20] = "0";
    int count = 1, point = 1;
    if (field != 0) {
        count = zeno_float_digits(fraction | (UINT64_C(1) << 52), field - 1075, fraction == 0 && field > 1, false, digits, &point);
    } else if (fraction != 0) {
        count = zeno_float_digits(fraction, -1074, false, false, digits, &point);
    }
    zeno_float_layout(out, (bits >> 63) != 0, digits, count, point);
    return out;
}

static const char *zeno_str_float(double x) {
    char out[64];
    const char *text = zeno_float_text(x, out);
    return text == out ? zeno_copy(out, strlen(out)) : text;
}

#ifdef ZENO_MINIMAL
static const char *zeno_quantity_text(double x, char out[64]) {
    if (x == floor(x) && fabs(x) < 1e15) {
        int64_t whole = (int64_t)x;
        uint64_t size = whole < 0 ? 0 - (uint64_t)whole : (uint64_t)whole;
        char *p = out + 63;
        *p = '\0';
        do {
            *--p = (char)('0' + size % 10);
            size /= 10;
        } while (size != 0);
        if (whole < 0) *--p = '-';
        return p;
    }
    return zeno_float_text(x, out);
}
#endif /* ZENO_MINIMAL */

/* An f32 (decision 41.8): the fewest digits that read back as the same
 * f32, written as a float with those digits is. So f32(0.1) prints as
 * 0.1, though as a float it is 0.10000000149011612. */
static const char *zeno_f32_text(float x, char out[64]) {
    if (x != x) return "NaN";
    if (x == INFINITY) return "inf";
    if (x == -INFINITY) return "-inf";
    uint32_t bits;
    memcpy(&bits, &x, sizeof bits);
    uint32_t fraction = bits & 0x7FFFFFu;
    int field = (int)(bits >> 23) & 0xFF;
    char digits[20] = "0";
    int count = 1, point = 1;
    if (field != 0) {
        count = zeno_float_digits(fraction | 0x800000u, field - 150, fraction == 0 && field > 1, true, digits, &point);
    } else if (fraction != 0) {
        count = zeno_float_digits(fraction, -149, false, true, digits, &point);
    }
    zeno_float_layout(out, (bits >> 31) != 0, digits, count, point);
    return out;
}

static const char *zeno_str_f32(float x) {
    char out[64];
    const char *text = zeno_f32_text(x, out);
    return text == out ? zeno_copy(out, strlen(out)) : text;
}

/* `a / b` on two f32s, which C does in 32 bits. */
static float zeno_div_f32(float a, float b, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (b == 0.0f) zeno_by_zero(line, col);
#else
    (void)line;
    (void)col;
#endif
    return a / b;
}

/* `f32(x)`: the nearest f32. A float too big for one is an OverflowError,
 * as 300 is for `u8( )`; infinity and NaN stay what they are. */
static float zeno_f32(double x, int line, int col) {
    float near = (float)x;
#ifndef ZENO_UNCHECKED
    if ((near == INFINITY || near == -INFINITY) && x == x && x != INFINITY && x != -INFINITY) {
        zeno_fail("OverflowError", zeno_join(2, zeno_str_float(x), " does not fit in an f32, whose largest is about 3.4e38"), line, col);
    }
#else
    (void)line;
    (void)col;
#endif
    return near;
}

/* `500 ms`. A whole quantity prints without a decimal point. */
static const char *zeno_str_quantity(double x, const char *unit) {
    if (x == floor(x) && fabs(x) < 1e15) {
        return zeno_join(3, zeno_str_int((int64_t)x), " ", unit);
    }
    return zeno_join(3, zeno_str_float(x), " ", unit);
}

/* ---------------------------------------------------- f-string formats
 *
 * `{x:.2f}`, `{n:5}`, `{reg:08b}`. The format is read when the program is
 * compiled; these functions do what it asked for.
 */

/* `{x:.2f}`: a fixed number of decimals. They are rounded from the
 * float's exact value, and a float exactly between two goes to the even
 * digit: 0.125 is `0.12` and 0.375 is `0.38`. */
static const char *zeno_fixed(double x, int decimals) {
    if (x != x) return "NaN";
    if (x == INFINITY) return "inf";
    if (x == -INFINITY) return "-inf";
    uint64_t bits;
    memcpy(&bits, &x, sizeof bits);
    uint64_t mantissa = bits & ((UINT64_C(1) << 52) - 1);
    int field = (int)(bits >> 52) & 0x7FF;
    int exponent = field == 0 ? -1074 : field - 1075;
    if (field != 0) mantissa |= UINT64_C(1) << 52;

    /* The float is mantissa * 2^exponent: a whole number, and after it
     * `part / 2^under`, which is below 1. */
    uint32_t whole[ZENO_DIGIT_WORDS], part[ZENO_DIGIT_WORDS];
    int wn, pn = 0, under = 0;
    if (exponent >= 0) {
        wn = zeno_big_shift(whole, zeno_big_set(whole, mantissa), exponent);
    } else {
        under = -exponent;
        wn = zeno_big_set(whole, under < 64 ? mantissa >> under : 0);
        pn = zeno_big_set(part, under < 64 ? mantissa & ((UINT64_C(1) << under) - 1) : mantissa);
    }

    /* The digits of the whole number, from the right, nine at a time. */
    char lead[320];
    char *first = lead + sizeof lead;
    do {
        uint32_t nine = zeno_big_divide(whole, &wn, 1000000000u);
        for (int i = 0; i < 9 && (i == 0 || wn > 0 || nine != 0); i++) {
            *--first = (char)('0' + nine % 10);
            nine /= 10;
        }
    } while (wn > 0);
    size_t leading = (size_t)(lead + sizeof lead - first);

    /* Two bytes are left free in front: for a `-`, and for one digit
     * more if the rounding goes all the way up, as 9.99 to `10.0`. */
    char *text = zeno_alloc_text(leading + (size_t)decimals + 4);
    char *start = text + 2, *o = start;
    memcpy(o, first, leading);
    o += leading;
    if (decimals > 0) *o++ = '.';
    for (int i = 0; i < decimals; i++) {
        /* Ten times what is left: its whole part is the next digit. */
        pn = zeno_big_times(part, pn, 10);
        *o++ = (char)('0' + zeno_big_take(part, &pn, under));
    }
    *o = '\0';

    /* What is left now says which way the last digit goes: up when it
     * is over half, and to the even digit when it is exactly half. */
    bool up = false;
    if (pn > 0 && zeno_big_bits(part, pn) == under) {
        bool half = part[pn - 1] == UINT32_C(1) << ((under - 1) % 32);
        for (int i = 0; half && i < pn - 1; i++) half = part[i] == 0;
        up = !half || ((o[-1] - '0') & 1) != 0;
    }
    if (up) {
        char *p = o - 1;
        for (; p >= start; p--) {
            if (*p == '.') continue;
            if (*p != '9') {
                (*p)++;
                break;
            }
            *p = '0';
        }
        if (p < start) *--start = '1';
    }
    if ((bits >> 63) != 0) *--start = '-';
    memmove(text, start, (size_t)(o - start) + 1);
    return text;
}

/* `{angle:.1f}`: a quantity with a fixed number of decimals, and its
 * unit after it as always: `30.5 deg`. */
static const char *zeno_fixed_quantity(double x, int decimals, const char *unit) {
    return zeno_join(3, zeno_fixed(x, decimals), " ", unit);
}

/* `{n:x}`, `{n:X}`, `{n:b}`: hexadecimal or binary. */
#ifndef ZENO_MINIMAL
static const char *zeno_radix(int64_t n, char kind) {
    char buffer[72];
    char *end = buffer + sizeof buffer;
#else /* ZENO_MINIMAL */
static const char *zeno_radix_text(int64_t n, char kind, int zeros, char buffer[72]) {
    char *end = buffer + 71;
    *end = '\0';
#endif /* ZENO_MINIMAL */
    char *p = end;
    uint64_t size = n < 0 ? 0 - (uint64_t)n : (uint64_t)n;
    unsigned base = kind == 'b' ? 2 : 16;
    const char *symbols = kind == 'X' ? "0123456789ABCDEF" : "0123456789abcdef";
    do {
        *--p = symbols[size % base];
        size /= base;
    } while (size != 0);
#ifndef ZENO_MINIMAL
    if (n < 0) *--p = '-';
    return zeno_copy(p, (size_t)(end - p));
}
#else /* ZENO_MINIMAL */
    while (end - p < zeros - (n < 0)) *--p = '0';
    if (n < 0) *--p = '-';
    return p;
}

static const char *zeno_radix(int64_t n, char kind) {
    char buffer[72];
    const char *text = zeno_radix_text(n, kind, 0, buffer);
    return zeno_copy(text, strlen(text));
}
#endif /* ZENO_MINIMAL */

/* `{x:x}` of a u64, which has no sign. */
static const char *zeno_radix_u64(uint64_t n, char kind) {
    char buffer[72];
    char *end = buffer + 71, *p = end;
    *end = '\0';
    unsigned base = kind == 'b' ? 2 : 16;
    const char *symbols = kind == 'X' ? "0123456789ABCDEF" : "0123456789abcdef";
    do {
        *--p = symbols[n % base];
        n /= base;
    } while (n != 0);
    return zeno_copy(p, (size_t)(end - p));
}

/* Pad `body` out to `width` characters. `align` is '<', '>' or '^'.
 * With `zeros`, the padding is zeros between the sign and the digits. */
static const char *zeno_pad(const char *body, int width, char align, bool zeros) {
    int padding = width - (int)zeno_len(body);
    if (padding <= 0) return body;

    size_t length = strlen(body);
    char *out = zeno_alloc_text(length + (size_t)padding + 1);
    char *o = out;
    int left = align == '>' ? padding : align == '^' ? padding / 2 : 0;
    if (zeros) {
        if (*body == '-') {
            *o++ = *body++;
            length--;
        }
        left = padding;
    }
    for (int i = 0; i < left; i++) *o++ = zeros ? '0' : ' ';
    memcpy(o, body, length);
    o += length;
    for (int i = left; i < padding; i++) *o++ = ' ';
    *o = '\0';
    return out;
}
#ifdef ZENO_EXPONENT

/* `{x:.5e}`: one digit, the point, `precision` digits, then `e` (or `E`),
 * the power's sign and at least two digits of it: 1.25000e+01. The
 * digits are rounded from the float's exact value, worked out as
 * `zeno_fixed` works it out, and a float exactly between two goes to the
 * even digit: 2.5 is `2e+00`. inf, -inf and NaN are as `zeno_fixed`
 * writes them. */
static const char *zeno_exponent(double x, int precision, char letter) {
    if (x != x) return "NaN";
    if (x == INFINITY) return "inf";
    if (x == -INFINITY) return "-inf";
    uint64_t bits;
    memcpy(&bits, &x, sizeof bits);
    uint64_t mantissa = bits & ((UINT64_C(1) << 52) - 1);
    int field = (int)(bits >> 52) & 0x7FF;
    int exponent = field == 0 ? -1074 : field - 1075;
    if (field != 0) mantissa |= UINT64_C(1) << 52;

    /* The float is mantissa * 2^exponent: a whole number, and after it
     * `part / 2^under`, which is below 1. */
    uint32_t whole[ZENO_DIGIT_WORDS], part[ZENO_DIGIT_WORDS];
    int wn, pn = 0, under = 0;
    if (exponent >= 0) {
        wn = zeno_big_shift(whole, zeno_big_set(whole, mantissa), exponent);
    } else {
        under = -exponent;
        wn = zeno_big_set(whole, under < 64 ? mantissa >> under : 0);
        pn = zeno_big_set(part, under < 64 ? mantissa & ((UINT64_C(1) << under) - 1) : mantissa);
    }

    /* The digits of the whole number, from the right, nine at a time. */
    char lead[320];
    char *first = lead + sizeof lead;
    while (wn > 0) {
        uint32_t nine = zeno_big_divide(whole, &wn, 1000000000u);
        for (int i = 0; i < 9 && (wn > 0 || nine != 0); i++) {
            *--first = (char)('0' + nine % 10);
            nine /= 10;
        }
    }
    int leading = (int)(lead + sizeof lead - first), at = 0;

    /* Below 1, each 0 after the point makes the power one less, and the
     * first digit that is not 0 begins the number. 0 is 0e+00. */
    int power = leading - 1, digit = 0;
    if (leading == 0 && pn == 0) power = 0;
    while (leading == 0 && pn != 0 && digit == 0) {
        pn = zeno_big_times(part, pn, 10);
        digit = (int)zeno_big_take(part, &pn, under);
        if (digit == 0) power--;
    }

    /* precision + 1 digits, and one more that says which way they go. */
    char *text = zeno_alloc_text((size_t)precision + 10);
    char *o = text + 2;
    for (int i = 0; i <= precision + 1; i++) {
        if (at < leading) {
            digit = first[at++] - '0';
        } else if (i > 0 || leading > 0) {
            /* Ten times what is left: its whole part is the next digit. */
            pn = zeno_big_times(part, pn, 10);
            digit = (int)zeno_big_take(part, &pn, under);
        }
        *o++ = (char)('0' + digit);
    }
    int next = *--o - '0';

    /* Up when what follows is over half, and to the even digit when it is
     * exactly half: the digit after is 5 and nothing but 0 comes after it. */
    bool more = pn != 0;
    for (; !more && at < leading; at++) more = first[at] != '0';
    if (next > 5 || (next == 5 && (more || ((o[-1] - '0') & 1) != 0))) {
        char *p = o - 1;
        for (; p >= text + 2 && *p == '9'; p--) *p = '0';
        if (p >= text + 2) {
            (*p)++;
        } else {
            /* 9.99 went up to 10.0: it is 1.00, and the power one more. */
            text[2] = '1';
            power++;
        }
    }

    /* The first digit moves one to the left, and the point takes its
     * place; with no digits after it there is no point. */
    char *start = text + 1;
    start[0] = start[1];
    start[1] = '.';
    if (precision == 0) o--;
    *o++ = letter;
    *o++ = power < 0 ? '-' : '+';
    int size = power < 0 ? -power : power;
    if (size >= 100) *o++ = (char)('0' + size / 100);
    *o++ = (char)('0' + size / 10 % 10);
    *o++ = (char)('0' + size % 10);
    *o = '\0';
    if ((bits >> 63) != 0) *--start = '-';
    return start;
}
#endif /* ZENO_EXPONENT */
#ifdef ZENO_PLUS

/* `{x:+.2f}`, `{n:+05d}`: a `+` in front of a number that is not
 * negative, then padded as `zeno_pad` pads. A NaN has no sign, and
 * zeros go between the sign and the digits: +0042. */
static const char *zeno_plus(const char *body, int width, char align, bool zeros) {
    if (*body == '-' || *body == 'N') return zeno_pad(body, width, align, zeros);
    if (zeros) return zeno_join(2, "+", zeno_pad(body, width - 1, align, true));
    return zeno_pad(zeno_join(2, "+", body), width, align, false);
}
#endif /* ZENO_PLUS */
#ifdef ZENO_ISQRT

/* `math.isqrt(n)`: the largest int whose square is not above `n`, bit by
 * bit: no float and no division, so it is the same on a chip with no
 * float unit. Below 0 a ValueError, as `math.sqrt`'s (decision 104.2). */
static int64_t zeno_isqrt(int64_t n, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (n < 0) zeno_fail("ValueError", zeno_join(2, "cannot take the whole square root of ", zeno_str_int(n)), line, col);
#else
    (void)line;
    (void)col;
#endif
    uint64_t left = (uint64_t)n, root = 0, bit = UINT64_C(1) << 62;
    while (bit > left) bit >>= 2;
    while (bit != 0) {
        if (left >= root + bit) {
            left -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    return (int64_t)root;
}
#endif /* ZENO_ISQRT */

/* ----------------------------------------------------------------- Built-ins */

/* `print(a, b, c)`: the values, already turned into text, with a space
 * between them and a line break after. */
static void zeno_print(int count, ...) {
    va_list values;
    va_start(values, count);
    for (int i = 0; i < count; i++) {
        if (i > 0) zeno_out(" ", 1);
        const char *text = va_arg(values, const char *);
        zeno_out(text, strlen(text));
    }
    va_end(values);
    zeno_out("\n", 1);
}

/* `a << n` and `a >> n`. An int has 64 bits, so `n` is 0 to 63. */
static void zeno_shift_count(int64_t n, int line, int col) {
#ifndef ZENO_MINIMAL
    if (n < 0 || n > 63) {
        zeno_fail("ValueError",
                  zeno_join(3, "cannot shift by ", zeno_str_int(n), ". An int has 64 bits, so a shift is 0 to 63"),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
}

/* `a << n` is `a` times two, `n` times, and like `*` it must fit. The
 * shift is done on the unsigned number, where C says what happens to the
 * bits that leave. Shifting back gives `a` again unless some did. */
static int64_t zeno_shl(int64_t a, int64_t n, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_shift_count(n, line, col);
    int64_t shifted = (int64_t)((uint64_t)a << n);
    if ((shifted < 0 ? ~(~shifted >> n) : shifted >> n) != a) zeno_overflow(line, col);
    return shifted;
#else /* ZENO_MINIMAL */
    return (int64_t)((uint64_t)a << n);
#endif /* ZENO_MINIMAL */
}

/* `a >> n` halves `a`, `n` times, rounding down as `//` does. C leaves
 * `>>` on a negative number to the compiler, so that case is done on the
 * number with every bit turned over, which is not negative. */
static int64_t zeno_shr(int64_t a, int64_t n, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_shift_count(n, line, col);
#endif /* ZENO_MINIMAL */
    return a < 0 ? ~(~a >> n) : a >> n;
}

/* ------------------------------------------------------------- u64
 *
 * A whole number of 64 bits with no sign (decision 42). C's own
 * `uint64_t` wraps round where Zeno says OverflowError, so a checked
 * build goes through these, as an int goes through zeno_add. */

static void zeno_too_big_u64(int line, int col) {
    zeno_fail("OverflowError", "the result is too big for a u64", line, col);
}

static uint64_t zeno_add_u64(uint64_t a, uint64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    uint64_t result = a + b; /* with no sign C wraps round, to less than it began with */
    if (result < a) zeno_too_big_u64(line, col);
    return result;
#else /* ZENO_MINIMAL */
    return a + b;
#endif /* ZENO_MINIMAL */
}

static uint64_t zeno_sub_u64(uint64_t a, uint64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    if (b > a) zeno_fail("OverflowError", "the result is below 0, and a u64 never is", line, col);
#endif /* ZENO_MINIMAL */
    return a - b;
}

static uint64_t zeno_mul_u64(uint64_t a, uint64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    uint64_t result;
    if (zeno_mul_overflows_u64(a, b, &result)) zeno_too_big_u64(line, col);
    return result;
#else /* ZENO_MINIMAL */
    return a * b;
#endif /* ZENO_MINIMAL */
}

/* `//` and `%`: with no sign there is nothing to mend, only zero to
 * look out for. */
static uint64_t zeno_floordiv_u64(uint64_t a, uint64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    if (b == 0) zeno_by_zero(line, col);
#endif /* ZENO_MINIMAL */
    return a / b;
}

static uint64_t zeno_mod_u64(uint64_t a, uint64_t b, int line, int col) {
#ifndef ZENO_MINIMAL
    if (b == 0) zeno_by_zero(line, col);
#endif /* ZENO_MINIMAL */
    return a % b;
}

static uint64_t zeno_pow_u64(uint64_t base, uint64_t power, int line, int col) {
    if (power == 0) return 1;
    if (base < 2) return base;
    uint64_t result = 1;
#ifndef ZENO_MINIMAL
    for (uint64_t i = 0; i < power; i++) result = zeno_mul_u64(result, base, line, col);
#else /* ZENO_MINIMAL */
    for (uint64_t i = 0; i < power; i++) result *= base;
#endif /* ZENO_MINIMAL */
    return result;
}

/* `a << n` and `a >> n` on a u64. The count is an int or a u64; `count`
 * holds its bits, and `is_int` says which, for the message. */
static void zeno_shift_count_u64(uint64_t count, bool is_int, int line, int col) {
#ifndef ZENO_MINIMAL
    if (count > 63) {
        const char *shown = is_int ? zeno_str_int((int64_t)count) : zeno_str_u64(count);
        zeno_fail("ValueError", zeno_join(3, "cannot shift by ", shown, ". A u64 has 64 bits, so a shift is 0 to 63"),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)count;
    (void)is_int;
#endif /* ZENO_MINIMAL */
}

static uint64_t zeno_shl_u64(uint64_t a, uint64_t count, bool is_int, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_shift_count_u64(count, is_int, line, col);
    if (((a << count) >> count) != a) zeno_too_big_u64(line, col);
#else /* ZENO_MINIMAL */
    (void)is_int;
#endif /* ZENO_MINIMAL */
    return a << count;
}

static uint64_t zeno_shr_u64(uint64_t a, uint64_t count, bool is_int, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_shift_count_u64(count, is_int, line, col);
#else /* ZENO_MINIMAL */
    (void)is_int;
#endif /* ZENO_MINIMAL */
    return a >> count;
}

/* `u64.wrap(a << n)`: the bits that leave are let go. */
static uint64_t zeno_shl_wrap_u64(uint64_t a, uint64_t count, bool is_int, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_shift_count_u64(count, is_int, line, col);
#else /* ZENO_MINIMAL */
    (void)is_int;
#endif /* ZENO_MINIMAL */
    return a << count;
}

/* `u64(n)` of an int: `n` itself unless it is below 0. */
static uint64_t zeno_u64(int64_t n, int line, int col) {
#ifndef ZENO_MINIMAL
    if (n < 0) {
        zeno_fail("OverflowError", zeno_join(2, zeno_str_int(n), " does not fit in a u64 (0 to 18446744073709551615)"),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    return (uint64_t)n;
}

/* `int(x)` of a u64: `x` itself unless it is past the largest int. */
static int64_t zeno_int_u64(uint64_t x, int line, int col) {
#ifndef ZENO_MINIMAL
    if (x > (uint64_t)INT64_MAX) {
        zeno_fail("OverflowError",
                  zeno_join(2, zeno_str_u64(x), " does not fit in an int (-9223372036854775808 to 9223372036854775807)"),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    return (int64_t)x;
}

static uint64_t zeno_min_u64(uint64_t a, uint64_t b) { return b < a ? b : a; }
static uint64_t zeno_max_u64(uint64_t a, uint64_t b) { return b > a ? b : a; }

/* `u8(n)`: `n` itself if the size can hold it. `size` is the size in
 * words, "a u8", for the message. A sized whole number is an ordinary
 * int64_t that has been through here, or through zeno_wrap. */
static int64_t zeno_fit(int64_t n, int64_t min, int64_t max, const char *size, int line, int col) {
#ifndef ZENO_MINIMAL
    if (n < min || n > max) {
        zeno_fail("OverflowError",
                  zeno_join(8, zeno_str_int(n), " does not fit in ", size, " (", zeno_str_int(min), " to ",
                            zeno_str_int(max), ")"),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    return n;
}

/* `u8.wrap(n)`: the low `bits` bits of `n`. In a signed size the top one
 * of them counts as minus, so `i8.wrap(200)` is -56. Done on the unsigned
 * number, where C says exactly what happens. */
static int64_t zeno_wrap(int64_t n, int bits, bool is_signed) {
    uint64_t low = (uint64_t)n & ((UINT64_C(1) << bits) - 1);
    if (is_signed && (low >> (bits - 1)) != 0) return (int64_t)low - (INT64_C(1) << bits);
    return (int64_t)low;
}

static double zeno_sqrt(double x, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (x < 0.0) {
        zeno_fail("ValueError", zeno_join(2, "cannot take the square root of ", zeno_str_float(x)), line, col);
    }
#else
    (void)line;
    (void)col;
#endif
    return sqrt(x);
}
#ifdef ZENO_SQRTF

/* `f32(math.sqrt(x))` of an f32: the root in 32 bits, which is the
 * double root rounded once, bit for bit, and on a chip with no float unit
 * far less work. Below 0 `math.sqrt`'s own ValueError (decision 104.3). */
static float zeno_sqrtf(float x, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (x < 0.0f) {
        zeno_fail("ValueError", zeno_join(2, "cannot take the square root of ", zeno_str_float(x)), line, col);
    }
#else
    (void)line;
    (void)col;
#endif
    return sqrtf(x);
}
#endif /* ZENO_SQRTF */

/* A logarithm is of a number above zero. `base` is 2 or 10, or 0 for
 * the natural one. */
static double zeno_log(double x, int base, int line, int col) {
#ifndef ZENO_MINIMAL
    if (x <= 0.0) {
        zeno_fail("ValueError", zeno_join(2, "cannot take the logarithm of ", zeno_str_float(x)), line, col);
    }
#endif /* ZENO_MINIMAL */
    return base == 2 ? log2(x) : base == 10 ? log10(x) : log(x);
}

/* `asin` and `acos` are given the sine or cosine of some angle, which
 * lies from -1 to 1. */
static void zeno_ratio(const char *name, double x, int line, int col) {
#ifndef ZENO_MINIMAL
    if (x < -1.0 || x > 1.0) {
        zeno_fail("ValueError",
                  zeno_join(4, "`", name, "` needs a number from -1 to 1, and this is ", zeno_str_float(x)), line, col);
    }
#endif /* ZENO_MINIMAL */
}

static double zeno_asin(double x, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_ratio("asin", x, line, col);
#endif /* ZENO_MINIMAL */
    return asin(x);
}

static double zeno_acos(double x, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_ratio("acos", x, line, col);
#endif /* ZENO_MINIMAL */
    return acos(x);
}

/* ---------------------------------------------------------------- The board
 *
 * `from board import led` and `from time import sleep` end up here. A
 * Zeno program touches the world outside it through four functions, and
 * only these four:
 *
 *   zeno_board_write(pin, level)   drive a pin high or low
 *   zeno_board_read(pin)           is the pin high?
 *   zeno_board_sleep(seconds)      wait
 *   zeno_board_now()               a clock that only goes forward, in ms
 *
 * together with ZENO_PINS, the number of pins. A program that reads a
 * pin (`input_pin(2, pull_up)`) needs a fifth:
 *
 *   zeno_board_input(pin, pull)    make the pin an input: 0 nothing pulls
 *                                  it, 1 a pull-up, 2 a pull-down
 *
 * and reads it with zeno_board_read. Only such a program calls it, so a
 * board header written before there were inputs still builds every
 * program that has none (decision 45.4). A program with a serial port
 * (`serial(1, 115200 baud)`) needs three more, and ZENO_SERIALS, the
 * number of ports, by the same rule (decision 46.5):
 *
 *   zeno_board_serial_open(port, baud)          set the port's speed
 *   zeno_board_serial_write(port, bytes, count) send these bytes
 *   zeno_board_serial_ready(port)               has a byte come that has
 *                                               not been read? No waiting
 *   zeno_board_serial_read(port)                the next byte, waiting
 *                                               for it, or -1 when no
 *                                               more can ever come
 *
 * And a program that reads a voltage (`analog_pin(0)`) needs two, with
 * ZENO_ANALOG_BITS, how many bits the converter counts with, and
 * ZENO_ANALOG_REFERENCE, the volts its largest count stands for
 * (decision 47.3):
 *
 *   zeno_board_analog(pin)        make the pin one the converter reads.
 *                                 False if this pin cannot be
 *   zeno_board_analog_read(pin)   what the converter counts on it now
 *
 * And a program with a PWM pin (`pwm_pin(9, 1 kHz)`) needs one
 * (decision 48.4):
 *
 *   zeno_board_pwm(pin, hertz, duty)   switch the pin on and off so many
 *                                      times a second, on for this share
 *                                      of the time, 0.0 to 1.0. False if
 *                                      this pin cannot
 *
 * And a program that counts the edges of a pin
 * (`button.interrupt(falling)`) needs three (decision 50.4):
 *
 *   zeno_board_interrupt(pin, edge)   count the pin's edges from now on,
 *                                     starting from none: 1 rising, 2
 *                                     falling, 3 either. False if this
 *                                     pin cannot
 *   zeno_board_edges(pin)             how many were counted since this
 *                                     was last asked, and start again
 *                                     from none. No waiting
 *   zeno_board_edges_wait(pin)        the same, after waiting until at
 *                                     least one has come. 0 only if none
 *                                     ever can
 *
 * A ticker (`ticker(10 ms)`) needs nothing more than the clock and the
 * sleep (decision 49.4).
 *
 * Below is a simulated board, for a program that runs on a computer: it keeps the level of
 * each pin in an array, and prints a line when a level changes, as a
 * logic analyser on the pin would show it.
 *
 * To build for a real board, write the four functions for it in a
 * header, and compile with -DZENO_BOARD='"my_board.h"'. Nothing else in
 * this file knows what a pin is made of. See docs/board.md. */

/* The pin the LED is on, as a Zeno program numbers it. A real board is
 * free to wire that number to whichever pin its LED is really on. */
#define ZENO_LED ((int64_t)13)

#ifdef ZENO_BOARD
#ifdef ZENO_ENCODER_PIECE
/* Said to the board's header before it is read: this program makes an
 * encoder, so the header builds the following of one into what it has
 * (decision 91). A program with none reads the header as before. */
#define ZENO_BOARD_FOLLOWS_ENCODERS 1
#endif /* ZENO_ENCODER_PIECE */
#ifdef ZENO_STACK_PIECE
/* Said to the board's header before it is read: this program reads its
 * stack (`memory.stack_most()`, `memory.stack_size()`), so a header that
 * can fills the stack's room at the start and looks at its floor
 * (decision 99.5). A program that does not ask reads the header as
 * before. */
#define ZENO_BOARD_READS_STACK 1
#endif /* ZENO_STACK_PIECE */
#include ZENO_BOARD
#ifdef ZENO_BOARD_CLOCK
/* A board may give its clock whole (decision 73): `ZENO_BOARD_MICROS`,
 * with `zeno_board_micros()`, the microseconds since the reset as a
 * number that only goes forward, and `zeno_board_sleep_micros(us)`, a
 * sleep of at least that long. Such a board gives only that pair, and
 * the pair above is made from it here: written twice, it would be two
 * definitions of one function. */
#ifdef ZENO_BOARD_MICROS
static double zeno_board_now(void) {
    return (double)zeno_board_micros() / 1000.0;
}

/* The time asked, rounded up to a whole microsecond, and one more
 * (decision 95.5): the clock drops what is below its tick, and the two
 * readings a program subtracts are each divided by 1000, so a sleep
 * that ended at the very microsecond could look a little short. */
static void zeno_board_sleep(double seconds) {
    double asked = seconds * 1e6;
    uint64_t us = (uint64_t)asked;
    if ((double)us < asked) us++;
    zeno_board_sleep_micros(us + 1u);
}
#endif
#endif /* ZENO_BOARD_CLOCK */
#else

#include <time.h>

#define ZENO_PINS 64

static bool zeno_levels[ZENO_PINS];
#ifdef ZENO_BENCH_RISES
/* How many times the program drove each pin from low to high: the bench
 * asks, to know that a device's select was raised (decision 82.3). */
static int64_t zeno_bench_rises_of[ZENO_PINS];
#endif /* ZENO_BENCH_RISES */
#ifdef ZENO_WATCHDOG_PIECE
/* The simulated board's watchdog (decision 88): its time, 0 until the
 * program starts it, and the moment it bites if it is not fed before,
 * in whole microseconds of the clock. */
static int64_t zeno_watchdog_time = 0;
static int64_t zeno_watchdog_due = 0;
#ifdef ZENO_BENCH
static int64_t zeno_watchdog_bitten = 0; /* with the bench: the bites not yet taken */
#endif /* ZENO_BENCH */
static double zeno_board_now(void);
#endif /* ZENO_WATCHDOG_PIECE */
#ifdef ZENO_BENCH

/* The bench (decision 78): a program that imports `bench` is tried
 * against an outside it sets itself. Its clock is the bench's, in whole
 * microseconds from 0, and moves only when the program sleeps or waits,
 * which return at once having moved it, and by `bench.advance`. Each
 * analog pin reads the count the bench set, kept here one higher, so
 * that 0 means none: the pin reads by its level. */
static int64_t zeno_bench_micros = 0;
static int zeno_bench_counts[ZENO_PINS];

/* The clock moves on by `us`, and never past the largest int. */
static void zeno_bench_advance(int64_t us) {
    if (us <= 0) return;
    zeno_bench_micros = us > INT64_MAX - zeno_bench_micros ? INT64_MAX : zeno_bench_micros + us;
#ifdef ZENO_WATCHDOG_PIECE
    /* A watchdog that is not fed bites once for each of its times that
     * the clock passes, and begins its time again at the last (88.3). */
    if (zeno_watchdog_time > 0 && zeno_bench_micros >= zeno_watchdog_due) {
        int64_t bites = (zeno_bench_micros - zeno_watchdog_due) / zeno_watchdog_time + 1;
        zeno_watchdog_bitten += bites;
        zeno_watchdog_due = bites > (INT64_MAX - zeno_watchdog_due) / zeno_watchdog_time ? INT64_MAX
                                                                                     : zeno_watchdog_due + bites * zeno_watchdog_time;
    }
#endif /* ZENO_WATCHDOG_PIECE */
}

/* A time in seconds as the whole microseconds the clock moves by:
 * rounded up, so that nothing is short, after a millionth of a
 * microsecond is taken off, so that `3 us`, a hair over three once in
 * seconds, is three. Not past 2^62. */
static int64_t zeno_bench_whole(double seconds) {
    double us = ceil(seconds * 1e6 - 1e-6);
    if (!(us > 0.0)) return 0;
    return us < 4611686018427387904.0 ? (int64_t)us : (int64_t)4611686018427387904;
}
#endif /* ZENO_BENCH */
#ifdef ZENO_WATCHDOG_PIECE

/* The clock the simulated board's watchdog counts on: the bench's, or
 * the computer's, in whole microseconds. */
static int64_t zeno_watchdog_now(void) {
#ifdef ZENO_BENCH
    return zeno_bench_micros;
#endif /* ZENO_BENCH */
    return (int64_t)(zeno_board_now() * 1000.0);
}

/* The time begins again from now. */
static void zeno_watchdog_begin(void) {
    int64_t now = zeno_watchdog_now();
    zeno_watchdog_due = zeno_watchdog_time > INT64_MAX - now ? INT64_MAX : now + zeno_watchdog_time;
}

/* The board looks at its watchdog when the program sleeps, waits or
 * feeds it (decision 88.2). Is it late: has its time passed with no
 * feed? Never with the bench, which counts the bites instead. */
static bool zeno_watchdog_late(void) {
#ifdef ZENO_BENCH
    return false;
#endif /* ZENO_BENCH */
    return zeno_watchdog_time > 0 && zeno_watchdog_now() >= zeno_watchdog_due;
}

/* It bites. The board would start again; it has one life, so it says
 * so, and the program ends with 1. */
ZENO_NORETURN static void zeno_watchdog_bite(void) {
    const char *line = zeno_join(3, "watchdog: not fed for ", zeno_str_quantity((double)zeno_watchdog_time / 1000.0, "ms"),
                                 ", so the board would start again. The simulated board has one life, so the program ends here\n");
    zeno_out(line, strlen(line));
    zeno_out_now();
    zeno_stop(1);
}

/* A sleep of `*us`: if the watchdog bites in it, it is cut to that
 * moment, and the answer is true. Late already, it bites now. */
static bool zeno_watchdog_cut(int64_t *us) {
    if (zeno_watchdog_late()) zeno_watchdog_bite();
#ifdef ZENO_BENCH
    return false;
#endif /* ZENO_BENCH */
    if (zeno_watchdog_time == 0) return false;
    int64_t left = zeno_watchdog_due - zeno_watchdog_now();
    if (left > *us) return false;
    *us = left;
    return true;
}
#ifdef ZENO_BENCH

/* `bench.watchdog_bites()`: the times it bit since this was last
 * asked, taken. */
static int64_t zeno_bench_watchdog_bites(void) {
    int64_t bitten = zeno_watchdog_bitten;
    zeno_watchdog_bitten = 0;
    return bitten;
}
#endif /* ZENO_BENCH */
#endif /* ZENO_WATCHDOG_PIECE */

static bool zeno_board_read(int pin) {
    return zeno_levels[pin];
}

#ifdef ZENO_INPUT_PINS
/* An input is not driven, so what it reads is what holds it: a pull-up
 * reads high, a pull-down low, and a pin nothing pulls keeps the level
 * it had. Nothing is printed: the lines are what the program drives,
 * and a pull is not driven (decision 45.5). */
static int zeno_pulls[ZENO_PINS]; /* what pulls each input, for `bench.reset()` */

static void zeno_board_input(int pin, int pull) {
    zeno_pulls[pin] = pull;
    if (pull == 1) zeno_levels[pin] = true;
    if (pull == 2) zeno_levels[pin] = false;
}
#endif /* ZENO_INPUT_PINS */

#ifdef ZENO_ANALOG_PINS
/* Nothing is wired to the simulated board, so a pin that is high reads
 * the whole reference and one that is low reads nothing. Every pin can
 * be read (decision 47.4). */
#define ZENO_ANALOG_BITS 12
#define ZENO_ANALOG_REFERENCE 3.3

static bool zeno_board_analog(int pin) {
    (void)pin;
    return true;
}

static int zeno_board_analog_read(int pin) {
#ifdef ZENO_BENCH
    if (zeno_bench_counts[pin] > 0) return zeno_bench_counts[pin] - 1;
#endif /* ZENO_BENCH */
    return zeno_levels[pin] ? (1 << ZENO_ANALOG_BITS) - 1 : 0;
}
#endif /* ZENO_ANALOG_PINS */

#ifdef ZENO_SERIAL_PORTS
/* On a computer every serial port is the terminal, as a serial monitor
 * is: what is sent is written out as it is, with no line of its own,
 * and what is read is what is typed, a byte at a time. The end of what
 * was typed is the end of the port: no byte (-1), and none ready.
 * Asking whether a byte has come does not wait, as on a board (decision
 * 75.2): the system is asked whether a read would wait. For that answer
 * to be the whole answer, the C library may keep nothing back, so the
 * keyboard is read a byte at a time, with no buffer, from before its
 * first read; and a byte that `has_byte` read to be sure of it is put
 * back, and noted. A console of Windows hands over a line only after
 * Enter, and keeps the rest of it where no call shows it, so there
 * `has_byte` waits for the line (decision 75.4). */
#define ZENO_SERIALS 4

#ifdef _WIN32
__declspec(dllimport) unsigned long __stdcall GetFileType(void *handle);
__declspec(dllimport) int __stdcall PeekNamedPipe(void *handle, void *buffer, unsigned long size, unsigned long *read,
                                                  unsigned long *available, unsigned long *left);
#elif defined(__unix__) || defined(__APPLE__)
#include <poll.h>
#endif

static bool zeno_keyboard_started = false;
static bool zeno_keyboard_put_back = false;

static void zeno_keyboard_start(void) {
    if (zeno_keyboard_started) return;
    zeno_keyboard_started = true;
    setvbuf(stdin, NULL, _IONBF, 0);
}

/* Would a read of the keyboard give at once, bytes or the end? */
static bool zeno_keyboard_would_not_wait(void) {
#ifdef _WIN32
    void *handle = (void *)_get_osfhandle(_fileno(stdin));
    if (GetFileType(handle) != 3) return true; /* a file never waits; a console waits for its line */
    unsigned long available = 0;
    /* A pipe whose writer has gone answers with an error: the read then finds the end. */
    return PeekNamedPipe(handle, NULL, 0, NULL, &available, NULL) == 0 || available > 0;
#elif defined(__unix__) || defined(__APPLE__)
    struct pollfd keyboard = {0, POLLIN, 0};
    /* Any answer (bytes, the other end closed, an error) means a read gives at once. */
    return poll(&keyboard, 1, 0) > 0;
#else
    return true;
#endif
}

static void zeno_board_serial_open(int port, double baud) {
    (void)port;
    (void)baud;
}

static void zeno_board_serial_write(int port, const uint8_t *bytes, size_t count) {
    (void)port;
    fwrite(bytes, 1, count, stdout);
}

static bool zeno_board_serial_ready(int port) {
    (void)port;
    fflush(stdout);
    zeno_keyboard_start();
    if (zeno_keyboard_put_back) return true;
    if (!zeno_keyboard_would_not_wait()) return false;
    int byte = getchar();
    if (byte == EOF) return false;
    ungetc(byte, stdin);
    zeno_keyboard_put_back = true;
    return true;
}

static int zeno_board_serial_read(int port) {
    (void)port;
    fflush(stdout);
    zeno_keyboard_start();
    zeno_keyboard_put_back = false;
    int byte = getchar();
#ifdef ZENO_WATCHDOG_PIECE
    if (zeno_watchdog_late()) zeno_watchdog_bite(); /* a read that waited is looked at when it returns */
#endif /* ZENO_WATCHDOG_PIECE */
    return byte == EOF ? -1 : byte;
}
#endif /* ZENO_SERIAL_PORTS */

#ifdef ZENO_STORAGE_PIECE
/* The storage of the simulated board (decision 80): 65,536 bytes, all
 * 255 at the start, as erased flash and a new EEPROM read, kept for the
 * run. To keep them from one run to the next, name a file in the
 * environment as ZENO_STORAGE: the bytes are then that file's, raw, from
 * position 0, and 255 past its end, and each write goes to the file at
 * once, at its place, so that a program that is stopped has kept what a
 * chip would have kept. A file that is not there is made at the first
 * write. A minimal build keeps the bytes for the run only. A chip with
 * no header of its own that has less memory than that names fewer, as
 * `-DZENO_STORAGE_BYTES=1024`. */
#ifndef ZENO_STORAGE_BYTES
#define ZENO_STORAGE_BYTES 65536
#endif

static uint8_t zeno_storage_kept[ZENO_STORAGE_BYTES];
static bool zeno_storage_begun = false;
#ifndef ZENO_MINIMAL
static const char *zeno_program_environment(const char *name);
/* The name of the file, copied out of the environment, or nothing. */
static char zeno_storage_path[4096];
/* What went wrong with the file at the last write, or NULL. */
static const char *zeno_storage_wrong = NULL;
#endif /* ZENO_MINIMAL */

/* The bytes as they are at the start. NULL, or what is wrong with the
 * file named. */
static const char *zeno_storage_begin(void) {
    if (zeno_storage_begun) return NULL;
    zeno_storage_begun = true;
    memset(zeno_storage_kept, 255, sizeof zeno_storage_kept);
#ifndef ZENO_MINIMAL
    const char *path = zeno_program_environment("ZENO_STORAGE");
    if (path == NULL || path[0] == '\0') return NULL;
    if (strlen(path) >= sizeof zeno_storage_path) return "the name of the file in ZENO_STORAGE is too long";
    strcpy(zeno_storage_path, path);
    errno = 0;
    FILE *file = fopen(zeno_storage_path, "rb");
    if (file == NULL) {
        if (errno == ENOENT) return NULL; /* made at the first write */
        return zeno_join(3, "cannot read `", zeno_storage_path, "`, the file named in ZENO_STORAGE");
    }
    size_t got = fread(zeno_storage_kept, 1, ZENO_STORAGE_BYTES, file);
    bool failed = got < ZENO_STORAGE_BYTES && ferror(file) != 0;
    (void)fclose(file);
    if (failed) return zeno_join(3, "cannot read `", zeno_storage_path, "`, the file named in ZENO_STORAGE");
#endif /* ZENO_MINIMAL */
    return NULL;
}

static void zeno_board_storage_read(size_t at, uint8_t *bytes, size_t count) {
    memcpy(bytes, zeno_storage_kept + at, count);
}

/* In binary, so that no byte is turned into another. A file shorter than
 * `at` is first made longer with 255, which is what it reads there. */
static void zeno_board_storage_write(size_t at, const uint8_t *bytes, size_t count) {
    memcpy(zeno_storage_kept + at, bytes, count);
#ifndef ZENO_MINIMAL
    if (zeno_storage_path[0] == '\0') return;
    errno = 0;
    FILE *file = fopen(zeno_storage_path, "r+b");
    if (file == NULL && errno == ENOENT) file = fopen(zeno_storage_path, "w+b");
    bool done = file != NULL && fseek(file, 0, SEEK_END) == 0;
    long end = done ? ftell(file) : -1;
    done = done && end >= 0;
    for (; done && (size_t)end < at; end++) done = fputc(255, file) != EOF;
    done = done && fseek(file, (long)at, SEEK_SET) == 0 && fwrite(bytes, 1, count, file) == count;
    if (file != NULL && fclose(file) != 0) done = false;
    if (!done) zeno_storage_wrong = zeno_join(3, "cannot write `", zeno_storage_path, "`, the file named in ZENO_STORAGE");
#endif /* ZENO_MINIMAL */
}

/* A line for each run of bytes a write changed, from the first of them,
 * as a logic analyser on the chip's bus would show them, and one for an
 * erase. None with a bench, which reads the board itself (78.3). */
static void zeno_storage_show(size_t at, const uint8_t *bytes, size_t count) {
#ifdef ZENO_BENCH
    return;
#endif /* ZENO_BENCH */
    printf("storage %lu =", (unsigned long)at);
    for (size_t i = 0; i < count; i++) printf(" %02x", bytes[i]);
    printf("\n");
}

static void zeno_storage_show_erase(int64_t size) {
#ifdef ZENO_BENCH
    return;
#endif /* ZENO_BENCH */
    printf("storage 0 to %ld erased\n", (long)(size - 1));
}

#endif /* ZENO_STORAGE_PIECE */
#ifdef ZENO_I2C_PIECE
/* The I2C buses of the simulated board (decision 81.2): four, and nothing
 * is on them, so no device ever answers. A program that wants a device
 * there puts one on with the bench (`bench.i2c_device`), which is then
 * the whole bus. What each call sent and asked is a line, printed by the
 * runtime's own functions, which know which call it was. */
#define ZENO_I2C_BUSES 4

static void zeno_board_i2c_open(int bus, double hertz) {
    (void)bus;
    (void)hertz;
}

static bool zeno_board_i2c_transfer(int bus, int address, const uint8_t *send, size_t sent, uint8_t *read,
                                    size_t count) {
    (void)bus;
    (void)address;
    (void)send;
    (void)sent;
    (void)read;
    (void)count;
    return false;
}

#endif /* ZENO_I2C_PIECE */
#ifdef ZENO_SPI_PIECE
/* The SPI buses of the simulated board (decision 82.2): four, and nothing
 * is on them, so every byte that comes back is 255, as a line pulled high
 * reads. A program that wants a device there puts one on with the bench
 * (`bench.spi_function`), which is then the whole bus. What each call
 * sent and what came back is a line, printed by the runtime's own
 * functions. */
#define ZENO_SPI_BUSES 4

static void zeno_board_spi_open(int bus, double hertz, int mode) {
    (void)bus;
    (void)hertz;
    (void)mode;
}

static void zeno_board_spi_transfer(int bus, const uint8_t *send, uint8_t *back, size_t count) {
    (void)bus;
    (void)send;
    if (back != NULL) {
        for (size_t i = 0; i < count; i++) back[i] = 255;
    }
}

#endif /* ZENO_SPI_PIECE */
#ifdef ZENO_INTERRUPTS
/* Nothing is wired to the simulated board, so the only edges an
 * interrupt can count are the ones the program drives itself, on a pin
 * it also reads, as if a wire joined them. And nothing can drive a pin
 * while the program waits, so a wait with no edge counted answers 0:
 * none ever can come (decision 50.5). */
static int zeno_watched[ZENO_PINS];
static int zeno_edges[ZENO_PINS];

static bool zeno_board_interrupt(int pin, int edge) {
    zeno_watched[pin] = edge;
    zeno_edges[pin] = 0;
    return true;
}

static int zeno_board_edges(int pin) {
    int edges = zeno_edges[pin];
    zeno_edges[pin] = 0;
    return edges;
}

static int zeno_board_edges_wait(int pin) {
    return zeno_board_edges(pin);
}
#endif /* ZENO_INTERRUPTS */
#ifdef ZENO_ENCODER_PIECE
/* The simulated board follows each encoder's two pins as it counts
 * edges: at each change the program drives, or the bench holds, the
 * place of the two is read and the step taken (decision 91). */
#define ZENO_ENCODERS 4
static int zeno_followed[ZENO_ENCODERS][2];
static int zeno_followed_place[ZENO_ENCODERS];
static int zeno_followed_steps[ZENO_ENCODERS];
static int zeno_followed_count = 0;

/* Where the two pins are, in the order of a turn to the right: both
 * high, A low, both low, B low. */
static int zeno_encoder_place(bool a, bool b) {
    return a ? (b ? 0 : 3) : (b ? 1 : 2);
}

/* One place on is a step to the right, one back a step to the left;
 * two places (both pins changed) and none are no step. */
static int zeno_encoder_step(int before, int now) {
    int moved = (now - before + 4) % 4;
    return moved == 1 ? 1 : moved == 3 ? -1 : 0;
}

static bool zeno_board_encoder(int which, int a, int b) {
    if (which < 0 || which >= ZENO_ENCODERS) return false;
    zeno_followed[which][0] = a;
    zeno_followed[which][1] = b;
    zeno_followed_place[which] = zeno_encoder_place(zeno_levels[a], zeno_levels[b]);
    zeno_followed_steps[which] = 0;
    if (which >= zeno_followed_count) zeno_followed_count = which + 1;
    return true;
}

static int zeno_board_encoder_steps(int which) {
    int steps = zeno_followed_steps[which];
    zeno_followed_steps[which] = 0;
    return steps;
}

/* A pin changed: each encoder it is one of takes its step. */
static void zeno_encoders_see(int pin) {
    for (int which = 0; which < zeno_followed_count; which++) {
        if (zeno_followed[which][0] != pin && zeno_followed[which][1] != pin) continue;
        int now = zeno_encoder_place(zeno_levels[zeno_followed[which][0]], zeno_levels[zeno_followed[which][1]]);
        zeno_followed_steps[which] += zeno_encoder_step(zeno_followed_place[which], now);
        zeno_followed_place[which] = now;
    }
}
#endif /* ZENO_ENCODER_PIECE */

static void zeno_board_write(int pin, bool level) {
    /* A pin that is already there does not move, and shows nothing. */
    if (zeno_levels[pin] == level) return;
    zeno_levels[pin] = level;
#ifdef ZENO_BENCH_RISES
    if (level) zeno_bench_rises_of[pin]++;
#endif /* ZENO_BENCH_RISES */
#ifdef ZENO_INTERRUPTS
    if (zeno_watched[pin] & (level ? 1 : 2)) zeno_edges[pin]++;
#endif /* ZENO_INTERRUPTS */
#ifdef ZENO_ENCODER_PIECE
    zeno_encoders_see(pin);
#endif /* ZENO_ENCODER_PIECE */
#ifdef ZENO_BENCH
    return; /* the bench reads the pins: nothing is printed */
#endif /* ZENO_BENCH */
    if (pin == ZENO_LED) {
        printf("led %s\n", level ? "on" : "off");
    } else {
        printf("pin %d %s\n", pin, level ? "on" : "off");
    }
}

#ifdef ZENO_PWM_PINS
/* A line when the signal changes, as an oscilloscope on the pin would
 * show it: `pin 9 pwm 0.25 at 1000 Hz`. A pin that was driven high goes
 * low first, since the timer has it now. A signal that is off all the
 * time is the same at every frequency (decision 48.5). */
static double zeno_pwm_rates[ZENO_PINS];
static double zeno_pwm_duties[ZENO_PINS];

static bool zeno_board_pwm(int pin, double hertz, double duty) {
    zeno_board_write(pin, false);
    bool changed = duty != zeno_pwm_duties[pin] || (duty > 0.0 && hertz != zeno_pwm_rates[pin]);
    zeno_pwm_rates[pin] = hertz;
    zeno_pwm_duties[pin] = duty;
#ifdef ZENO_BENCH
    return true; /* the bench reads the pins: nothing is printed */
#endif /* ZENO_BENCH */
    if (changed) {
        if (pin == ZENO_LED) {
            printf("led pwm %s at %s\n", zeno_str_float(duty), zeno_str_quantity(hertz, "Hz"));
        } else {
            printf("pin %d pwm %s at %s\n", pin, zeno_str_float(duty), zeno_str_quantity(hertz, "Hz"));
        }
    }
    return true;
}
#endif /* ZENO_PWM_PINS */

/* Waiting and reading the clock are the two things here that the C
 * language leaves to the system, and there are two families of system.
 *
 * Windows has `Sleep`, in milliseconds, and a counter that goes up
 * steadily, with a second call that says how many counts make a second.
 * They are declared here by hand instead of through <windows.h>, which
 * is very large and defines thousands of names of its own, `min` and
 * `max` among them. The three lines are exactly what that header says.
 *
 * Everything else (Linux, macOS, the BSDs) has `nanosleep` and
 * `clock_gettime`. MinGW on Windows has those too, but Microsoft's own
 * C library does not, so on Windows the Windows calls are used whichever
 * compiler it is. */
#ifdef _WIN32

__declspec(dllimport) void __stdcall Sleep(unsigned long milliseconds);
__declspec(dllimport) int __stdcall QueryPerformanceCounter(int64_t *count);
__declspec(dllimport) int __stdcall QueryPerformanceFrequency(int64_t *counts_a_second);

static void zeno_board_sleep(double seconds) {
#ifdef ZENO_BENCH
    zeno_bench_advance(zeno_bench_whole(seconds));
    return;
#endif /* ZENO_BENCH */
    /* What has been printed so far should be seen before the wait, also
     * when the output goes to a file or another program. */
#ifdef ZENO_WATCHDOG_PIECE
    int64_t until = (int64_t)(seconds * 1e6);
    bool bites = zeno_watchdog_cut(&until);
    if (bites) seconds = (double)until / 1e6;
#endif /* ZENO_WATCHDOG_PIECE */
    fflush(stdout);
    Sleep((unsigned long)(seconds * 1000.0 + 0.5));
#ifdef ZENO_WATCHDOG_PIECE
    if (bites) zeno_watchdog_bite();
#endif /* ZENO_WATCHDOG_PIECE */
}

static double zeno_board_now(void) {
#ifdef ZENO_BENCH
    return (double)zeno_bench_micros / 1000.0;
#endif /* ZENO_BENCH */
    int64_t count, counts_a_second;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&counts_a_second);
    return (double)count * 1000.0 / (double)counts_a_second;
}

#else

static void zeno_board_sleep(double seconds) {
#ifdef ZENO_BENCH
    zeno_bench_advance(zeno_bench_whole(seconds));
    return;
#endif /* ZENO_BENCH */
    /* What has been printed so far should be seen before the wait, also
     * when the output goes to a file or another program. */
#ifdef ZENO_WATCHDOG_PIECE
    int64_t until = (int64_t)(seconds * 1e6);
    bool bites = zeno_watchdog_cut(&until);
    if (bites) seconds = (double)until / 1e6;
#endif /* ZENO_WATCHDOG_PIECE */
    fflush(stdout);
    struct timespec wait;
    wait.tv_sec = (time_t)seconds;
    wait.tv_nsec = (long)((seconds - (double)wait.tv_sec) * 1e9);
    nanosleep(&wait, NULL);
#ifdef ZENO_WATCHDOG_PIECE
    if (bites) zeno_watchdog_bite();
#endif /* ZENO_WATCHDOG_PIECE */
}

static double zeno_board_now(void) {
#ifdef ZENO_BENCH
    return (double)zeno_bench_micros / 1000.0;
#endif /* ZENO_BENCH */
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (double)now.tv_sec * 1000.0 + (double)now.tv_nsec / 1e6;
}

#endif /* _WIN32 */

#endif /* ZENO_BOARD */

/* The outside (declared at the top of this file). A board header that
 * says `#define ZENO_BOARD_PRINTS` brings four functions of its own for
 * it (decision 52):
 *
 *   zeno_board_print(bytes, count)   what the program prints
 *   zeno_board_warn(bytes, count)    what it says beside that: a
 *                                    warning, and the message of the
 *                                    error that stops it
 *   zeno_board_typed()               the next byte that was typed,
 *                                    after waiting for it, or -1 if
 *                                    none can ever come
 *   zeno_board_stop(status)          the program is over: 0, or 1 after
 *                                    an error, or the number it ended
 *                                    itself with
 *
 * Then nothing here writes, reads or stops through the C library.
 * Without that line, and on a computer, the C library does the four. */
#ifdef ZENO_BOARD_PRINTS

static void zeno_out(const char *bytes, size_t count) {
    zeno_board_print(bytes, count);
}

/* A board sends each byte as it is given it. */
static void zeno_out_now(void) {
}

static void zeno_say(const char *bytes, size_t count) {
    zeno_board_warn(bytes, count);
}

static int zeno_typed(void) {
    return zeno_board_typed();
}

/* The status `main` ends with. A board's output has no end to look at. */
static int zeno_end(int status) {
    return status;
}

ZENO_NORETURN static void zeno_stop(int status) {
    zeno_board_stop(status);
    /* A board that comes back from that has nowhere to go. */
    for (;;) {
    }
}

#ifdef ZENO_MEMORY_REPORT
/* The report of `--memory` is written as the C library ends the
 * program, and a board that stops itself does not end that way. */
#error "`--memory` does not go with a board that prints and stops itself (ZENO_BOARD_PRINTS) yet: decision 52.8"
#endif /* ZENO_MEMORY_REPORT */

#else /* ZENO_BOARD_PRINTS */

static void zeno_out(const char *bytes, size_t count) {
    fwrite(bytes, 1, count, stdout);
}

static void zeno_out_now(void) {
    fflush(stdout);
}

/* What was printed so far goes first, so that the two streams keep
 * their order on a screen. */
static void zeno_say(const char *bytes, size_t count) {
    fflush(stdout);
    fwrite(bytes, 1, count, stderr);
}

static int zeno_typed(void) {
#ifdef ZENO_SERIAL_PORTS
#ifndef ZENO_BOARD
    /* The ports of the simulated board read the keyboard too. */
    zeno_keyboard_start();
    zeno_keyboard_put_back = false;
#endif
#endif /* ZENO_SERIAL_PORTS */
    int byte = fgetc(stdin);
#ifdef ZENO_WATCHDOG_PIECE
#ifndef ZENO_BOARD
    if (zeno_watchdog_late()) zeno_watchdog_bite(); /* a read that waited is looked at when it returns */
#endif
#endif /* ZENO_WATCHDOG_PIECE */
    return byte == EOF ? -1 : byte;
}

ZENO_NORETURN static void zeno_stop(int status) {
    exit(status);
}

/* The status `main` ends with. Output that could not all be written,
 * to a full disk or a closed pipe, is a failure and not 0 (audit
 * TOOLS-27): 141 for a pipe nobody reads any longer, as a shell gives
 * for a program a closed pipe ended, and 1 with a message otherwise. */
static int zeno_end(int status) {
    if (fflush(stdout) == 0 && !ferror(stdout)) return status;
    if (errno == EPIPE) return 141;
    fputs("error: what the program printed could not all be written\n", stderr);
    return status == 0 ? 1 : status;
}

#endif /* ZENO_BOARD_PRINTS */

/* Registers: `register(u32, 0x40020014)`, then `.read()` and `.write(v)`
 * inside `unsafe { }`.
 *
 * On a real board a register is a place in memory at a fixed address,
 * and reading or writing it is one `volatile` access: the compiler may
 * not skip it, repeat it or move it, because the hardware is watching.
 * A board header can supply its own two functions and define
 * ZENO_BOARD_REGISTERS, for a board that reaches its registers some
 * other way.
 *
 * The simulated board has no such memory, and writing to address
 * 0x40020014 of a computer would stop the program. So it remembers
 * what was last written to each address, and prints a line for every
 * write. A register nobody has written to reads as 0. */
#ifdef ZENO_BOARD
#ifndef ZENO_BOARD_REGISTERS

static int64_t zeno_register_read(int64_t address, int bits) {
    switch (bits) {
    case 8: return *(volatile uint8_t *)(uintptr_t)address;
    case 16: return *(volatile uint16_t *)(uintptr_t)address;
    default: return *(volatile uint32_t *)(uintptr_t)address;
    }
}

static void zeno_register_write(int64_t address, int bits, int64_t value) {
    switch (bits) {
    case 8: *(volatile uint8_t *)(uintptr_t)address = (uint8_t)value; break;
    case 16: *(volatile uint16_t *)(uintptr_t)address = (uint16_t)value; break;
    default: *(volatile uint32_t *)(uintptr_t)address = (uint32_t)value; break;
    }
}

#endif /* ZENO_BOARD_REGISTERS */
#else /* ZENO_BOARD */

#define ZENO_REGISTERS 256

static int64_t zeno_register_at[ZENO_REGISTERS];
static int64_t zeno_register_holds[ZENO_REGISTERS];
static int zeno_register_count = 0;

static int64_t zeno_register_read(int64_t address, int bits) {
    (void)bits;
    for (int i = 0; i < zeno_register_count; i++) {
        if (zeno_register_at[i] == address) return zeno_register_holds[i];
    }
    return 0;
}

static void zeno_register_write(int64_t address, int bits, int64_t value) {
    int i = 0;
    while (i < zeno_register_count && zeno_register_at[i] != address) i++;
    if (i == zeno_register_count) {
        if (i == ZENO_REGISTERS) {
            zeno_sayf("error: the simulated board remembers %d registers, and this is one more\n", ZENO_REGISTERS);
            zeno_stop(1);
        }
        zeno_register_at[i] = address;
        zeno_register_count++;
    }
    zeno_register_holds[i] = value;
    /* Every write is printed, also one that changes nothing: on real
     * hardware a write is an event, whatever was there before. */
    printf("register 0x%08llx = 0x%0*llx\n", (unsigned long long)address, bits / 4, (unsigned long long)value);
}

#endif /* ZENO_BOARD */

/* A register as `print` shows it. */
static const char *zeno_str_register(int64_t address) {
    /* Eight digits of hexadecimal, or more when the address needs them. */
    char buffer[40] = "Register(0x";
    char *o = buffer + 11;
    uint64_t at = (uint64_t)address;
    int digits = 8;
    while (digits < 16 && (at >> (digits * 4)) != 0) digits++;
    for (int i = digits - 1; i >= 0; i--) *o++ = "0123456789abcdef"[(at >> (i * 4)) & 15];
    *o++ = ')';
    return zeno_copy(buffer, (size_t)(o - buffer));
}

/* ------------------------------------------------------------ Manual memory
 *
 * `allocate` and `free`, for the lines inside `unsafe { }`. See
 * docs/unsafe.md.
 *
 * `allocate(u8, 16)` gives sixteen bytes, all zero. They come from the
 * heap, and the collector never looks at them: the program said it would
 * free them itself. Where there is no collector there is no heap either,
 * so they come from the pool, like everything else.
 *
 * Nothing here checks how the memory is used. A pointer in a compiled
 * program is an address and nothing more, as in C. `zeno run` is where a
 * read past the end or a use after `free` is caught. */
static void *zeno_allocate(int64_t count, size_t size, int line, int col) {
#ifndef ZENO_MINIMAL
    if (count < 1) {
        zeno_bug(zeno_join(2, "`allocate` needs at least one item, and this asks for ", zeno_str_int(count)), line, col);
    }
#endif /* ZENO_MINIMAL */
#ifdef ZENO_NO_COLLECTOR
    /* A count whose bytes pass what a size_t holds wraps to a small
     * block, which the writes run past (audit memory-7). */
    if ((uint64_t)count > (uint64_t)(SIZE_MAX / (size ? size : 1))) ZENO_NO_ROOM();
    return zeno_alloc((size_t)count * size);
#else /* ZENO_NO_COLLECTOR */
    void *memory = calloc((size_t)count, size);
#ifndef ZENO_MINIMAL
    if (memory == NULL) zeno_bug("there is no memory left for this `allocate`", line, col);
#else /* ZENO_MINIMAL */
    if (memory == NULL) zeno_out_of_memory();
#endif /* ZENO_MINIMAL */
    zeno_by_hand_made++;
    return memory;
#endif /* ZENO_NO_COLLECTOR */
}

/* The other half: `free` gives the memory back, to the heap or the pool. */
static void zeno_release(void *memory) {
#ifdef ZENO_NO_COLLECTOR
    zeno_free(memory);
#else /* ZENO_NO_COLLECTOR */
    if (memory != NULL) zeno_by_hand_freed++;
    free(memory);
#endif /* ZENO_NO_COLLECTOR */
}

/* `pin(7)`: the pin with that number, if the board has one. */
static int64_t zeno_pin(int64_t number, int line, int col) {
#ifndef ZENO_MINIMAL
    if (number < 0 || number >= ZENO_PINS) {
        zeno_fail("ValueError",
                  zeno_join(4, "this board has no pin ", zeno_str_int(number), ". Its pins are 0 to ",
                            zeno_str_int(ZENO_PINS - 1)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    return number;
}

static void zeno_pin_on(int64_t pin) { zeno_board_write((int)pin, true); }
static void zeno_pin_off(int64_t pin) { zeno_board_write((int)pin, false); }
static void zeno_pin_toggle(int64_t pin) { zeno_board_write((int)pin, !zeno_board_read((int)pin)); }
static bool zeno_pin_is_on(int64_t pin) { return zeno_board_read((int)pin); }

/* A pin as `print` shows it. */
static const char *zeno_str_pin(int64_t pin) {
    return zeno_join(3, "Pin(", zeno_str_int(pin), ")");
}

#ifdef ZENO_INPUT_PINS
/* `input_pin(2, pull_up)`: the pin with that number, made an input. The
 * pull comes as the program holds it, the str of its name, or NULL when
 * nothing pulls the pin. */
static int64_t zeno_input_pin(int64_t number, const char *pull, int line, int col) {
    int64_t pin = zeno_pin(number, line, col);
    zeno_board_input((int)pin, pull == NULL ? 0 : strcmp(pull, "pull_up") == 0 ? 1 : 2);
    return pin;
}
#endif /* ZENO_INPUT_PINS */

#ifdef ZENO_ENCODER_PIECE
/* ------------------------------------------------------------ An encoder
 *
 * `encoder(a, b)`: the board follows the two input pins as a knob from
 * now on, starting from no step, and `knob.steps()` takes the steps
 * since the last look: above 0 when A changed first (to the right),
 * below when B did; four steps are one whole turn of the two signals
 * (decision 91). A board's header gives it with the line
 * `#define ZENO_ENCODERS n`, how many it follows, and
 * zeno_board_encoder(which, a, b), false if these pins cannot be one,
 * and zeno_board_encoder_steps(which). The simulated board follows 4.
 * This piece is written only into a program that makes one. */
#ifdef ZENO_BOARD
#ifndef ZENO_ENCODERS
#error "this program follows a knob with `encoder`, and the board's header does not say how: #define ZENO_ENCODERS and write zeno_board_encoder and zeno_board_encoder_steps (docs/board.md)"
#define ZENO_ENCODERS 1 /* the one error, and none after it */
#define zeno_board_encoder(which, a, b) ((void)(which), (void)(a), (void)(b), true)
#define zeno_board_encoder_steps(which) ((void)(which), 0)
#endif /* ZENO_ENCODERS */
#endif /* ZENO_BOARD */
/* The two pins of each encoder made, A then B, and how many were made. */
static int64_t zeno_encoder_pins[ZENO_ENCODERS][2];
static int64_t zeno_encoders_made = 0;
#ifdef ZENO_INTERRUPTS
/* The pins that count their edges: such a pin cannot be an encoder's. */
static bool zeno_counting[ZENO_PINS];
#endif /* ZENO_INTERRUPTS */

static bool zeno_encoder_has(int64_t pin) {
    for (int64_t which = 0; which < zeno_encoders_made && which < ZENO_ENCODERS; which++) {
        if (zeno_encoder_pins[which][0] == pin || zeno_encoder_pins[which][1] == pin) return true;
    }
    return false;
}

static int64_t zeno_encoder(int64_t a, int64_t b, int line, int col) {
    int64_t which = zeno_encoders_made;
#ifndef ZENO_MINIMAL
    if (a == b) {
        zeno_fail("ValueError", zeno_join(3, "an encoder needs two pins, and pin ", zeno_str_int(a), " is given twice"), line, col);
    }
    int64_t pins[2] = {a, b};
    for (int at = 0; at < 2; at++) {
        if (zeno_encoder_has(pins[at])) {
            zeno_fail("ValueError", zeno_join(3, "pin ", zeno_str_int(pins[at]), " is already one of an encoder's two pins"), line, col);
        }
#ifdef ZENO_INTERRUPTS
        if (zeno_counting[pins[at]]) {
            zeno_fail("ValueError",
                      zeno_join(3, "pin ", zeno_str_int(pins[at]), " counts its edges with interrupt( ), so it cannot be one of an encoder's two pins"),
                      line, col);
        }
#endif /* ZENO_INTERRUPTS */
    }
    if (which == ZENO_ENCODERS) {
        zeno_fail("ValueError",
                  zeno_join(3, "this board keeps ", zeno_str_int(ZENO_ENCODERS),
                            " encoders, and this would be one more. Make each encoder once, outside any loop"),
                  line, col);
    }
    if (!zeno_board_encoder((int)which, (int)a, (int)b)) {
        zeno_fail("ValueError", zeno_join(5, "pins ", zeno_str_int(a), " and ", zeno_str_int(b), " of this board cannot be an encoder's"), line, col);
    }
#else /* ZENO_MINIMAL */
    zeno_board_encoder((int)which, (int)a, (int)b);
#endif /* ZENO_MINIMAL */
    if (which < ZENO_ENCODERS) {
        zeno_encoder_pins[which][0] = a;
        zeno_encoder_pins[which][1] = b;
    }
    zeno_encoders_made++;
    return which;
}

/* `knob.steps()`: one that the board could not follow has none. */
static int64_t zeno_encoder_steps(int64_t which) {
    return which < ZENO_ENCODERS ? zeno_board_encoder_steps((int)which) : 0;
}

/* An encoder as `print` shows it: `Encoder(32, 33)`. */
static const char *zeno_str_encoder(int64_t which) {
    int64_t at = which < ZENO_ENCODERS ? which : 0;
    return zeno_join(5, "Encoder(", zeno_str_int(zeno_encoder_pins[at][0]), ", ", zeno_str_int(zeno_encoder_pins[at][1]), ")");
}

#endif /* ZENO_ENCODER_PIECE */
#ifdef ZENO_INTERRUPTS
/* `button.interrupt(falling)`: the board counts those edges of the pin
 * from now on. The edge comes as the program holds it, the str of its
 * name. */
static int64_t zeno_interrupt(int64_t pin, const char *edge, int line, int col) {
    int which = strcmp(edge, "rising") == 0 ? 1 : strcmp(edge, "falling") == 0 ? 2 : 3;
#ifdef ZENO_ENCODER_PIECE
#ifndef ZENO_MINIMAL
    if (zeno_encoder_has(pin)) {
        zeno_fail("ValueError",
                  zeno_join(3, "pin ", zeno_str_int(pin), " is one of an encoder's two pins, so its edges cannot be counted with interrupt( ) too"),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    zeno_counting[pin] = true;
#endif /* ZENO_ENCODER_PIECE */
#ifndef ZENO_MINIMAL
    if (!zeno_board_interrupt((int)pin, which)) {
        zeno_fail("ValueError", zeno_join(3, "pin ", zeno_str_int(pin), " of this board cannot count its edges"), line, col);
    }
#else /* ZENO_MINIMAL */
    zeno_board_interrupt((int)pin, which);
#endif /* ZENO_MINIMAL */
    return pin;
}

/* `press.edges()`: how many have come since the program last took them. */
static int64_t zeno_interrupt_edges(int64_t pin) {
    return zeno_board_edges((int)pin);
}

/* `press.wait()`: the same, after waiting for one. A board answers 0
 * only when none can ever come, and the program would wait for ever. */
static int64_t zeno_interrupt_wait(int64_t pin, int line, int col) {
    int edges = zeno_board_edges_wait((int)pin);
#ifndef ZENO_MINIMAL
    if (edges == 0) {
        zeno_fail("ValueError",
                  zeno_join(5, "the board says no edge can ever come on pin ", zeno_str_int(pin),
                            ", so the program would wait for ever. On a computer nothing is wired to a pin: drive it with `pin(",
                            zeno_str_int(pin), ")` before the wait"),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    return edges;
}
#endif /* ZENO_INTERRUPTS */

/* An interrupt as `print` shows it. */
static const char *zeno_str_interrupt(int64_t pin) {
    return zeno_join(3, "Interrupt(", zeno_str_int(pin), ")");
}

/* `button.is_high()` and `button.is_low()`. */
static bool zeno_input_is_high(int64_t pin) { return zeno_board_read((int)pin); }
static bool zeno_input_is_low(int64_t pin) { return !zeno_board_read((int)pin); }

/* An input pin as `print` shows it. */
static const char *zeno_str_input_pin(int64_t pin) {
    return zeno_join(3, "InputPin(", zeno_str_int(pin), ")");
}

/* `sleep(500 ms)`. The compiler has already turned the time into
 * seconds. A time that is zero, negative or not a number waits for
 * nothing; one too long to count is cut to about thirty years. */
static void zeno_sleep(double seconds) {
    if (!(seconds > 0.0)) return;
    if (seconds > 1e9) seconds = 1e9;
    zeno_board_sleep(seconds);
}

/* `now()`, in milliseconds. */
static double zeno_now(void) {
    return zeno_board_now();
}
#ifdef ZENO_WALL

/* `date.now()` (decision 138.1): the whole seconds since the start of
 * 1970 by the computer's clock. A board knows the date only if its
 * header gives `zeno_board_wall()`, with `ZENO_BOARD_WALL`, from a clock
 * chip or the like; otherwise -1, which is `none`. So is a chip with no
 * system under it that runs the simulated board, as QEMU's does: only
 * a system keeps the date. */
static int64_t zeno_wall(void) {
#if defined(ZENO_BOARD) && defined(ZENO_BOARD_WALL)
    return zeno_board_wall();
#elif !defined(ZENO_BOARD) && (defined(__unix__) || defined(__APPLE__) || defined(_WIN32) || defined(__wasi__))
    time_t now = time(NULL);
    return now < 0 ? -1 : (int64_t)now;
#else
    return -1;
#endif
}
#endif /* ZENO_WALL */
#ifdef ZENO_WHOLE_CLOCK

/* The clock and the sleep that `tasks` counts in, in whole microseconds,
 * so that its loop does no arithmetic on doubles (decision 73). A board
 * that gives its clock whole gives them straight; a computer makes them
 * from the whole numbers of its system; a board that gives only the
 * clock in milliseconds has them made from that. */
#if defined(ZENO_BOARD_MICROS)
static int64_t zeno_micros(void) {
    return (int64_t)zeno_board_micros();
}

static void zeno_sleep_micros(int64_t us) {
    if (us > 0) zeno_board_sleep_micros((uint64_t)us);
}
#elif defined(ZENO_BOARD)
static int64_t zeno_micros(void) {
    return (int64_t)(zeno_board_now() * 1000.0);
}

static void zeno_sleep_micros(int64_t us) {
    if (us > 0) zeno_sleep((double)us / 1e6);
}
#elif defined(_WIN32)
static int64_t zeno_micros(void) {
#ifdef ZENO_BENCH
    return zeno_bench_micros;
#endif /* ZENO_BENCH */
    int64_t count, counts_a_second;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&counts_a_second);
    return count / counts_a_second * 1000000 + count % counts_a_second * 1000000 / counts_a_second;
}

static void zeno_sleep_micros(int64_t us) {
#ifdef ZENO_BENCH
    zeno_bench_advance(us);
    return;
#endif /* ZENO_BENCH */
    if (us <= 0) return;
    if (us > 4000000000000) us = 4000000000000; /* what an unsigned long of ms holds */
#ifdef ZENO_WATCHDOG_PIECE
    bool bites = zeno_watchdog_cut(&us);
#endif /* ZENO_WATCHDOG_PIECE */
    fflush(stdout);
    Sleep((unsigned long)((us + 999) / 1000));
#ifdef ZENO_WATCHDOG_PIECE
    if (bites) zeno_watchdog_bite();
#endif /* ZENO_WATCHDOG_PIECE */
}
#else
static int64_t zeno_micros(void) {
#ifdef ZENO_BENCH
    return zeno_bench_micros;
#endif /* ZENO_BENCH */
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (int64_t)now.tv_sec * 1000000 + (int64_t)now.tv_nsec / 1000;
}

static void zeno_sleep_micros(int64_t us) {
#ifdef ZENO_BENCH
    zeno_bench_advance(us);
    return;
#endif /* ZENO_BENCH */
    if (us <= 0) return;
    if (us > 1000000000000000) us = 1000000000000000;
#ifdef ZENO_WATCHDOG_PIECE
    bool bites = zeno_watchdog_cut(&us);
#endif /* ZENO_WATCHDOG_PIECE */
    fflush(stdout);
    struct timespec wait;
    wait.tv_sec = (time_t)(us / 1000000);
    wait.tv_nsec = (long)(us % 1000000) * 1000;
    nanosleep(&wait, NULL);
#ifdef ZENO_WATCHDOG_PIECE
    if (bites) zeno_watchdog_bite();
#endif /* ZENO_WATCHDOG_PIECE */
}
#endif
#endif /* ZENO_WHOLE_CLOCK */

/* `int(x)` on a float drops the fraction. Infinity has no int to become. */
static int64_t zeno_int(double x, int line, int col) {
#ifndef ZENO_MINIMAL
    if (x != x || x == INFINITY || x == -INFINITY) {
        zeno_fail("ValueError", zeno_join(3, "cannot turn ", zeno_str_float(x), " into an int"), line, col);
    }
#endif /* ZENO_MINIMAL */
    return zeno_whole(x);
}

/* A str the way it is shown inside a list or an object: in quotes. */
static const char *zeno_repr_str(const char *text) {
    static const char hex[] = "0123456789abcdef";
    /* The longest a byte becomes is the six of `\u{1f}`. */
    char *out = zeno_alloc_text(strlen(text) * 6 + 3);
    char *o = out;
    *o++ = '"';
    for (const unsigned char *p = (const unsigned char *)text; *p != '\0'; p++) {
        unsigned c = *p;
        /* U+0080 to U+009F are the two bytes C2 80 to C2 9F. */
        bool high = c == 0xC2 && p[1] >= 0x80 && p[1] <= 0x9F;
        if (high) c = *++p;
        switch (c) {
        case '"': *o++ = '\\'; *o++ = '"'; break;
        case '\\': *o++ = '\\'; *o++ = '\\'; break;
        case '\n': *o++ = '\\'; *o++ = 'n'; break;
        case '\t': *o++ = '\\'; *o++ = 't'; break;
        case '\r': *o++ = '\\'; *o++ = 'r'; break;
        default:
            if (c < 0x20 || c == 0x7F || high) {
                *o++ = '\\'; *o++ = 'u'; *o++ = '{';
                if (c >= 0x10) *o++ = hex[c >> 4];
                *o++ = hex[c & 15];
                *o++ = '}';
            } else {
                *o++ = (char)c;
            }
        }
    }
    *o++ = '"';
    *o = '\0';
    return out;
}

/* -------------------------------------------------------------------- Lists
 *
 * One list type serves every kind of item. Each item sits in a slot big
 * enough for any Zeno value: a number, a bool, or a pointer to a str, an
 * object, an enum value or another list. The compiler knows what kind of
 * item each list holds, and reads the matching member of the slot.
 *
 * As with strings, the memory is taken and not given back yet.
 */

typedef union {
    int64_t i;
    double f;
    bool b;
    const char *s;
    void *p;
} zeno_slot;

typedef struct {
    int64_t len;
    int64_t room; /* how many items fit before `items` must grow */
    zeno_slot *items;
} zeno_list;

/* The bytes `room` items of `size` take, worked out in 64 bits: on a chip
 * of 32 bits a count past 2^32 would wrap to a small number, and the list
 * would be too short for the items its length lets in (audit boards-6). */
static size_t zeno_room_bytes(int64_t room, size_t size) {
    if (room < 0 || (uint64_t)room > (uint64_t)(SIZE_MAX / (size ? size : 1))) ZENO_NO_ROOM();
    return (size_t)room * size;
}

static zeno_list *zeno_list_new(int64_t room) {
    zeno_list *list = (zeno_list *)zeno_alloc(sizeof(zeno_list));
    list->len = 0;
    list->room = room;
    list->items = room > 0 ? (zeno_slot *)zeno_alloc_rows(zeno_room_bytes(room, sizeof(zeno_slot))) : NULL;
    return list;
}

/* A full list moves to a place twice the size. Only the list itself ever
 * points at its `items`, so the old place can go back at once.
 *
 * This is kept out of line. It runs once in many appends, and with it
 * apart, what is left of `zeno_list_append` is a compare, a store and a
 * count, which the C compiler puts where the program appends, as a C
 * programmer writes a growing array by hand (decision 23.8). */
ZENO_NOINLINE static void zeno_list_grow(zeno_list *list) {
    int64_t room = list->room == 0 ? 4 : list->room * 2;
    list->items = (zeno_slot *)zeno_rows_grow((char *)list->items, (size_t)list->len * sizeof(zeno_slot),
                                              (size_t)room * sizeof(zeno_slot));
    list->room = room;
}

static void zeno_list_append(zeno_list *list, zeno_slot item) {
    if (list->len == list->room) zeno_list_grow(list);
    list->items[list->len++] = item;
}

/* The end of an owned list (`owned list[int]`): its owner's block is over,
 * or its owner was given a new one. What the items point at is shared, and
 * stays the collector's business. NULL means the owner had already given
 * the list away, and there is nothing to do. */
static void zeno_list_drop(zeno_list *list) {
    if (list == NULL) return;
    zeno_free(list->items);
    zeno_free(list);
}

/* `[a, b, c]`: a list holding `count` items. */
static zeno_list *zeno_list_of(int count, ...) {
    zeno_list *list = zeno_list_new(count);
    va_list items;
    va_start(items, count);
    for (int i = 0; i < count; i++) zeno_list_append(list, va_arg(items, zeno_slot));
    va_end(items);
    return list;
}

static zeno_list *zeno_list_copy(zeno_list *list) {
    zeno_list *copy = zeno_list_new(list->len);
    if (list->len > 0) memcpy(copy->items, list->items, (size_t)list->len * sizeof(zeno_slot));
    copy->len = list->len;
    return copy;
}
#ifdef ZENO_LIST_FROM

/* A long list written out, of numbers the compiler knows: one copy of a
 * row of constant data, in place of a slot for each item on the stack
 * (decision 83.1). */
static zeno_list *zeno_list_from(const zeno_slot *data, int64_t count) {
    zeno_list *list = zeno_list_new(count);
    memcpy(list->items, data, (size_t)count * sizeof(zeno_slot));
    list->len = count;
    return list;
}
#endif /* ZENO_LIST_FROM */
#ifdef ZENO_RANGE_LIST

/* `range(5)` used as a value: the list of its numbers, as `zeno run`
 * makes it. (`for i in range(...)` builds no list: it counts.) Each
 * number is worked out without a sign, so a step past half of what an
 * int holds cannot overflow on the way to a number that fits. */
static zeno_list *zeno_range_list(int64_t start, int64_t stop, int64_t step, int line, int col) {
    int64_t count = zeno_range_count(start, stop, step, line, col);
    zeno_list *list = zeno_list_new(count);
    for (int64_t i = 0; i < count; i++) list->items[i].i = (int64_t)((uint64_t)start + (uint64_t)i * (uint64_t)step);
    list->len = count;
    return list;
}
#endif /* ZENO_RANGE_LIST */

#ifdef ZENO_NO_COLLECTOR

/* A list of text, in a build with no collector. Each item that is not
 * text written in the program is the list's own copy (zeno_text_keep),
 * so the end of the list frees those too. */
static void zeno_list_drop_text(zeno_list *list) {
    if (list == NULL) return;
    for (int64_t i = 0; i < list->len; i++) zeno_text_drop(list->items[i].s);
    zeno_list_drop(list);
}

/* `list` was just made, and its items are still somebody else's text: a
 * copy of another list, or two lists joined by `+`. Give it copies of
 * its own. */
static zeno_list *zeno_list_keep_text(zeno_list *list) {
    for (int64_t i = 0; i < list->len; i++) list->items[i].s = zeno_text_keep(list->items[i].s);
    return list;
}

/* The copy of such a list that a `for` loop walks. It has copies of the
 * items as well, so that the body of the loop can give the list new
 * items while the loop is still looking at the old ones. */
static zeno_list *zeno_list_copy_text(zeno_list *list) {
    return zeno_list_keep_text(zeno_list_copy(list));
}

#endif /* ZENO_NO_COLLECTOR */

static zeno_list *zeno_list_concat(zeno_list *a, zeno_list *b) {
    zeno_list *joined = zeno_list_new(a->len + b->len);
    for (int64_t i = 0; i < a->len; i++) zeno_list_append(joined, a->items[i]);
    for (int64_t i = 0; i < b->len; i++) zeno_list_append(joined, b->items[i]);
    return joined;
}

/* `[0] * 64`: the items of `list`, `times` times over (decision 36.3). */
static void zeno_repeat_check(int64_t times, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (times < 0) {
        zeno_fail("ValueError", zeno_join(2, "`*` repeats a list 0 or more times, and this is ", zeno_str_int(times)),
                  line, col);
    }
#else
    (void)times;
    (void)line;
    (void)col;
#endif
}

#ifdef ZENO_LIST_REPEATED

/* `[0.0] * 64`: the items so many times over (decision 100.1). The
 * items are copied once, then what is copied is copied again, doubling,
 * so that a long list takes a few calls of `memcpy`, not an append an
 * item. The list is made at its size at once, as before. */
static zeno_list *zeno_list_repeated(zeno_list *list, int64_t times, int line, int col) {
    zeno_repeat_check(times, line, col);
    int64_t len = times > 0 ? list->len * times : 0;
    zeno_list *repeated = zeno_list_new(len);
    if (len > 0) {
        memcpy(repeated->items, list->items, (size_t)list->len * sizeof(zeno_slot));
        for (int64_t done = list->len; done < len;) {
            int64_t more = done < len - done ? done : len - done;
            memcpy(repeated->items + done, repeated->items, (size_t)more * sizeof(zeno_slot));
            done += more;
        }
    }
    repeated->len = len;
    return repeated;
}
#endif /* ZENO_LIST_REPEATED */

/* Every use of `list[i]` goes through here, so a position that is not in
 * the list is an IndexError and never a read of someone else's memory. */
static zeno_slot *zeno_list_at(zeno_list *list, int64_t i, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (i < 0 || i >= list->len) {
        zeno_fail("IndexError",
                  zeno_join(4, "index ", zeno_str_int(i), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else
    (void)line;
    (void)col;
#endif
    return &list->items[i];
}

static zeno_slot zeno_list_pop(zeno_list *list, int line, int col) {
#ifndef ZENO_MINIMAL
    if (list->len == 0) zeno_fail("IndexError", "cannot pop from an empty list", line, col);
#endif /* ZENO_MINIMAL */
    zeno_slot item = list->items[--list->len];
    /* Wipe the place it was in, or the collector would go on thinking the
     * list holds it. */
    memset(&list->items[list->len], 0, sizeof(zeno_slot));
    return item;
}

/* The three below need to know how to show or compare one item, which
 * depends on its kind. The compiler passes a small function that does. */

#ifdef ZENO_NO_COLLECTOR
/* `text` is the newest thing in the text room, and everything else written
 * since `start` was only needed to build it. Slide it down to `start` and
 * give the rest back. Showing a list joins one item at a time; without
 * this, a list of a hundred items would leave a hundred half-built texts
 * in the room. */
static const char *zeno_text_settle(size_t start, const char *text) {
    size_t size = strlen(text) + 1;
#ifdef ZENO_HEAP
    /* The text may be in a later room than `start`, and may not fit in
     * start's room. zeno_alloc_text finds where it goes. The two places
     * can only overlap within one room, where memmove copes. */
    zeno_text_top = start;
    char *settled = zeno_alloc_text(size);
    memmove(settled, text, size);
    return settled;
#else /* ZENO_HEAP */
    memmove(zeno_text_room + start, text, size);
    zeno_text_top = start + size;
    return zeno_text_room + start;
#endif /* ZENO_HEAP */
}
#endif /* ZENO_NO_COLLECTOR */

static const char *zeno_list_str(zeno_list *list, const char *(*show)(zeno_slot)) {
#ifdef ZENO_NO_COLLECTOR
    size_t start = zeno_text_top;
#endif /* ZENO_NO_COLLECTOR */
    const char *text = "[";
    for (int64_t i = 0; i < list->len; i++) {
        text = zeno_join(3, text, i > 0 ? ", " : "", show(list->items[i]));
#ifdef ZENO_NO_COLLECTOR
        text = zeno_text_settle(start, text);
#endif /* ZENO_NO_COLLECTOR */
    }
    text = zeno_join(2, text, "]");
#ifdef ZENO_NO_COLLECTOR
    text = zeno_text_settle(start, text);
#endif /* ZENO_NO_COLLECTOR */
    return text;
}

static bool zeno_list_eq(zeno_list *a, zeno_list *b, bool (*same)(zeno_slot, zeno_slot)) {
    if (a->len != b->len) return false;
    for (int64_t i = 0; i < a->len; i++) {
        if (!same(a->items[i], b->items[i])) return false;
    }
    return true;
}

static bool zeno_list_contains(zeno_list *list, zeno_slot item, bool (*same)(zeno_slot, zeno_slot)) {
    for (int64_t i = 0; i < list->len; i++) {
        if (same(list->items[i], item)) return true;
    }
    return false;
}

/* `list.find(item)`: the position of the first item equal to `item`, or
 * -1 when there is none. The compiled program turns the answer into an
 * `int or none` (zeno_found, further down). */
static int64_t zeno_list_find(zeno_list *list, zeno_slot item, bool (*same)(zeno_slot, zeno_slot)) {
    for (int64_t i = 0; i < list->len; i++) {
        if (same(list->items[i], item)) return i;
    }
    return -1;
}

/* `list.insert(at, item)`: `item` goes to position `at`, and everything
 * from there on moves up one place. `at` may be the length of the list,
 * which puts the item at the end. */
static void zeno_list_insert(zeno_list *list, int64_t at, zeno_slot item, int line, int col) {
#ifndef ZENO_MINIMAL
    if (at < 0 || at > list->len) {
        zeno_fail("IndexError",
                  zeno_join(4, "cannot insert at ", zeno_str_int(at), " in a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    /* Putting it at the end first makes the room, if room is needed. */
    zeno_list_append(list, item);
    for (int64_t i = list->len - 1; i > at; i--) list->items[i] = list->items[i - 1];
    list->items[at] = item;
}

/* `list.pop(at)`: the item at position `at` leaves the list, and
 * everything after it moves down one place. */
static zeno_slot zeno_list_pop_at(zeno_list *list, int64_t at, int line, int col) {
    zeno_slot item = *zeno_list_at(list, at, line, col);
    for (int64_t i = at; i < list->len - 1; i++) list->items[i] = list->items[i + 1];
    list->len--;
    memset(&list->items[list->len], 0, sizeof(zeno_slot));
    return item;
}
#ifdef ZENO_LIST_SWAP

/* `list.swap(i, j)`: the two items change places, each checked to be
 * in the list first (133.1). */
static void zeno_list_swap(zeno_list *list, int64_t i, int64_t j, int line, int col) {
    zeno_slot *a = zeno_list_at(list, i, line, col);
    zeno_slot *b = zeno_list_at(list, j, line, col);
    zeno_slot kept = *a;
    *a = *b;
    *b = kept;
}
#endif /* ZENO_LIST_SWAP */

static void zeno_list_reverse(zeno_list *list) {
    for (int64_t i = 0, j = list->len - 1; i < j; i++, j--) {
        zeno_slot item = list->items[i];
        list->items[i] = list->items[j];
        list->items[j] = item;
    }
}

/* `list.clear()`: the list holds nothing, and keeps its room for what
 * comes next. Where the items have one owner, the compiled program has
 * freed each of them before it calls this. */
static void zeno_list_clear(zeno_list *list) {
    if (list->len > 0) memset(list->items, 0, (size_t)list->len * sizeof(zeno_slot));
    list->len = 0;
}

/* `list.sort()`: smallest first.
 *
 * `kind` says what the items are, so that two of them can be compared:
 * 0 for whole numbers, 1 for floats, 2 for text.
 *
 * The way of sorting is heapsort. It moves the items about inside the
 * list, so it needs no second list, and it is a loop and never a
 * function that calls itself, so it needs no deep stack. Both matter on
 * a small board. It takes about n log n steps whatever the order was to
 * begin with.
 *
 * A heap is the list seen as a tree: the items at 2i + 1 and 2i + 2 are
 * the two "below" the item at i, and in a heap no item is smaller than
 * one below it. So the biggest is at the front. Sorting is: make the
 * list a heap, then again and again swap the front (the biggest left)
 * with the last item of the heap, and make what is left a heap again. */
static bool zeno_before(zeno_slot a, zeno_slot b, int kind) {
    switch (kind) {
        case 0: return a.i < b.i;
        case 1: return a.f < b.f;
        case 3: return (uint64_t)a.i < (uint64_t)b.i; /* a u64 */
        default: return strcmp(a.s, b.s) < 0;
    }
}

/* Move the item at `root` down until neither item below it is bigger.
 * `end` is where the heap ends. */
static void zeno_sift(zeno_slot *items, int64_t root, int64_t end, int kind) {
    for (;;) {
        int64_t child = 2 * root + 1;
        if (child >= end) return;
        if (child + 1 < end && zeno_before(items[child], items[child + 1], kind)) child++;
        if (!zeno_before(items[root], items[child], kind)) return;
        zeno_slot item = items[root];
        items[root] = items[child];
        items[child] = item;
        root = child;
    }
}

static void zeno_list_sort(zeno_list *list, int kind) {
    for (int64_t root = list->len / 2 - 1; root >= 0; root--) zeno_sift(list->items, root, list->len, kind);
    for (int64_t end = list->len - 1; end > 0; end--) {
        zeno_slot item = list->items[0];
        list->items[0] = list->items[end];
        list->items[end] = item;
        zeno_sift(list->items, 0, end, kind);
    }
}

/* `people.sort(age_of)`: `keys` has what the function gave for each
 * item, and the items go in the order of their keys, smallest first.
 * Two items with keys that are neither before the other stay in the
 * order they were in: `places` is where each item was, and it settles
 * those. The same heapsort as above, with three lists that move
 * together, and the same as `sort_by` in src/builtins.rs. */
static bool zeno_before_by(zeno_slot *keys, zeno_slot *places, int64_t a, int64_t b, int kind) {
    if (zeno_before(keys[a], keys[b], kind)) return true;
    if (zeno_before(keys[b], keys[a], kind)) return false;
    return places[a].i < places[b].i;
}

static void zeno_swap_by(zeno_slot *items, zeno_slot *keys, zeno_slot *places, int64_t a, int64_t b) {
    zeno_slot item = items[a], key = keys[a], place = places[a];
    items[a] = items[b];
    keys[a] = keys[b];
    places[a] = places[b];
    items[b] = item;
    keys[b] = key;
    places[b] = place;
}

static void zeno_sift_by(zeno_slot *items, zeno_slot *keys, zeno_slot *places, int64_t root, int64_t end, int kind) {
    for (;;) {
        int64_t child = 2 * root + 1;
        if (child >= end) return;
        if (child + 1 < end && zeno_before_by(keys, places, child, child + 1, kind)) child++;
        if (!zeno_before_by(keys, places, root, child, kind)) return;
        zeno_swap_by(items, keys, places, root, child);
        root = child;
    }
}

static void zeno_list_sort_by(zeno_list *list, zeno_list *keys, int kind, int line, int col) {
#ifndef ZENO_MINIMAL
    if (keys->len != list->len) {
        zeno_fail("ValueError", "the function given to `sort` changed how many items the list has", line, col);
    }
#endif /* ZENO_MINIMAL */
    zeno_list *places = zeno_list_new(list->len);
    for (int64_t i = 0; i < list->len; i++) places->items[i].i = i;
    places->len = list->len;
    for (int64_t root = list->len / 2 - 1; root >= 0; root--) {
        zeno_sift_by(list->items, keys->items, places->items, root, list->len, kind);
    }
    for (int64_t end = list->len - 1; end > 0; end--) {
        zeno_swap_by(list->items, keys->items, places->items, 0, end);
        zeno_sift_by(list->items, keys->items, places->items, 0, end, kind);
    }
    zeno_list_drop(places);
}

/* `slice(from)` and `slice(from, to)` take the items (or characters)
 * from position `from` up to `to`, which is not taken itself, as in
 * `range`. With `to_end` there was no `to`, and the slice goes on to the
 * end. Anything that is not inside what is being sliced is an
 * IndexError. */
static void zeno_slice_ends(int64_t from, int64_t *to, bool to_end, int64_t length, const char *what, int line,
                            int col) {
    if (to_end) *to = length;
#ifndef ZENO_MINIMAL
    if (from < 0 || *to < from || *to > length) {
        zeno_fail("IndexError",
                  zeno_join(8, "slice ", zeno_str_int(from), " to ", zeno_str_int(*to), " is out of range for a ",
                            what, " of length ", zeno_str_int(length)),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)what;
#endif /* ZENO_MINIMAL */
}

/* A new list with a copy of each slot. The items themselves are shared
 * with the first list, as they are after `+`. */
static zeno_list *zeno_list_slice(zeno_list *list, int64_t from, int64_t to, bool to_end, int line, int col) {
    zeno_slice_ends(from, &to, to_end, list->len, "list", line, col);
    zeno_list *slice = zeno_list_new(to - from);
    if (to > from) memcpy(slice->items, list->items + from, (size_t)(to - from) * sizeof(zeno_slot));
    slice->len = to - from;
    return slice;
}

/* `words.join(", ")`: the items of a list of text, with `separator`
 * between each two. The length is added up first, so the text is made
 * in one piece. */
static const char *zeno_list_join(zeno_list *list, const char *separator) {
    size_t gap = strlen(separator);
    size_t length = 0;
    for (int64_t i = 0; i < list->len; i++) length += strlen(list->items[i].s) + (i > 0 ? gap : 0);
    char *joined = zeno_alloc_text(length + 1);
    char *end = joined;
    /* Each item is copied a byte at a time up to its end, which finds the
     * end and copies in one pass: most items are a few bytes long. */
    for (int64_t i = 0; i < list->len; i++) {
        if (i > 0) {
            memcpy(end, separator, gap);
            end += gap;
        }
        for (const char *p = list->items[i].s; *p != '\0'; p++) *end++ = *p;
    }
    *end = '\0';
    return joined;
}

/* A str is a row of characters, and in UTF-8 a character can take from one
 * to four bytes. Every byte after the first looks like 10xxxxxx. */
static size_t zeno_char_size(const char *p) {
    size_t size = 1;
    while (((unsigned char)p[size] & 0xC0) == 0x80) size++;
    return size;
}

/* `text[i]`: the character at position i, as a str of its own. */
static const char *zeno_char_at(const char *text, int64_t i, int line, int col) {
    int64_t position = 0;
    for (const char *p = text; *p != '\0' && i >= 0; p += zeno_char_size(p), position++) {
        if (position == i) return zeno_copy(p, zeno_char_size(p));
    }
#ifndef ZENO_MINIMAL
    zeno_fail("IndexError",
              zeno_join(4, "index ", zeno_str_int(i), " is out of range for a str of length ",
                        zeno_str_int(zeno_len(text))),
              line, col);
#else /* ZENO_MINIMAL */
    return "";
#endif /* ZENO_MINIMAL */
}

/* `for ch in text`, walked where the text is: the character that starts
 * at `p`, as a str. An ASCII one is in `zeno_ascii`, made once. Any other
 * is copied into a block. With a collector the block is left to it. With
 * no collector the loop holds the last such block in `*held` and frees it
 * when it makes the next one, or when the loop is over: whatever keeps
 * the character keeps a copy of its own. */
static const char *zeno_char_here(const char *p, const char **held) {
    if ((unsigned char)*p < 128) return zeno_ascii[(unsigned char)*p];
#ifdef ZENO_NO_COLLECTOR
    zeno_text_drop(*held);
    *held = zeno_piece(p, zeno_char_size(p));
    return *held;
#else /* ZENO_NO_COLLECTOR */
    (void)held;
    return zeno_piece(p, zeno_char_size(p));
#endif /* ZENO_NO_COLLECTOR */
}

/* `for c in text`: the characters of `text`, each as a str. */
static zeno_list *zeno_chars(const char *text) {
    zeno_list *chars = zeno_list_new(0);
    for (const char *p = text; *p != '\0'; p += zeno_char_size(p)) {
        zeno_list_append(chars, (zeno_slot){.s = zeno_piece(p, zeno_char_size(p))});
    }
    return chars;
}

/* `sum`, `min` and `max` of a list of numbers. */

static int64_t zeno_list_sum_int(zeno_list *list, int line, int col) {
    int64_t total = 0;
#ifndef ZENO_MINIMAL
    for (int64_t i = 0; i < list->len; i++) total = zeno_add(total, list->items[i].i, line, col);
#else /* ZENO_MINIMAL */
    for (int64_t i = 0; i < list->len; i++) total += list->items[i].i;
#endif /* ZENO_MINIMAL */
    return total;
}

static double zeno_list_sum_float(zeno_list *list) {
    double total = 0.0;
    for (int64_t i = 0; i < list->len; i++) total += list->items[i].f;
    return total;
}

/* `sum` of a list of f32s: added in 32 bits, one at a time (41.2). */
static float zeno_list_sum_f32(zeno_list *list) {
    float total = 0.0f;
    for (int64_t i = 0; i < list->len; i++) total = (float)(total + (float)list->items[i].f);
    return total;
}

/* `sum` of a list of u64s, each kept as the int with the same bits. */
static uint64_t zeno_list_sum_u64(zeno_list *list, int line, int col) {
    uint64_t total = 0;
#ifndef ZENO_MINIMAL
    for (int64_t i = 0; i < list->len; i++) total = zeno_add_u64(total, (uint64_t)list->items[i].i, line, col);
#else /* ZENO_MINIMAL */
    for (int64_t i = 0; i < list->len; i++) total += (uint64_t)list->items[i].i;
#endif /* ZENO_MINIMAL */
    return total;
}

static void zeno_list_not_empty(zeno_list *list, const char *name, int line, int col) {
    if (list->len == 0) zeno_fail("ValueError", zeno_join(3, "`", name, "` of nothing"), line, col);
}

static int64_t zeno_list_best_int(zeno_list *list, bool smallest, const char *name, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_list_not_empty(list, name, line, col);
#else /* ZENO_MINIMAL */
    (void)name;
#endif /* ZENO_MINIMAL */
    int64_t best = list->items[0].i;
    for (int64_t i = 1; i < list->len; i++) {
        int64_t item = list->items[i].i;
        if (smallest ? item < best : item > best) best = item;
    }
    return best;
}

static uint64_t zeno_list_best_u64(zeno_list *list, bool smallest, const char *name, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_list_not_empty(list, name, line, col);
#else /* ZENO_MINIMAL */
    (void)name;
#endif /* ZENO_MINIMAL */
    uint64_t best = (uint64_t)list->items[0].i;
    for (int64_t i = 1; i < list->len; i++) {
        uint64_t item = (uint64_t)list->items[i].i;
        if (smallest ? item < best : item > best) best = item;
    }
    return best;
}

static double zeno_list_best_float(zeno_list *list, bool smallest, const char *name, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_list_not_empty(list, name, line, col);
#else /* ZENO_MINIMAL */
    (void)name;
#endif /* ZENO_MINIMAL */
    double best = list->items[0].f;
    for (int64_t i = 1; i < list->len; i++) {
        double item = list->items[i].f;
        if (smallest ? item < best : item > best) best = item;
    }
    return best;
}

/* ---------------------------------------------------------- Lists of bytes
 *
 * A `list[u8]` is a zeno_list whose `items` are bytes and not slots, so
 * that each item takes one byte and not eight (decision 36.2). `len` and
 * `room` count bytes. The struct is the same, so a list of bytes is made
 * an owner's, given back and freed as every other list is; only what
 * reads or writes the items needs to know, and the compiler, which knows
 * the type, calls the functions below for it. */

#define ZENO_BYTES(list) ((uint8_t *)(list)->items)

static zeno_list *zeno_bytes_new(int64_t room) {
    zeno_list *list = (zeno_list *)zeno_alloc(sizeof(zeno_list));
    list->len = 0;
    list->room = room;
    list->items = room > 0 ? (zeno_slot *)zeno_alloc_number_rows(zeno_room_bytes(room, 1)) : NULL;
    return list;
}

ZENO_NOINLINE static void zeno_bytes_grow(zeno_list *list) {
    int64_t room = list->room < 8 ? 8 : list->room * 2;
    list->items = (zeno_slot *)zeno_number_rows_grow((char *)list->items, (size_t)list->len, (size_t)room);
    list->room = room;
}

/* A byte goes in and comes out as an int64_t, which is how the compiled
 * program holds every whole number; the checker has seen that it fits. */
static void zeno_bytes_append(zeno_list *list, int64_t item) {
    if (list->len == list->room) zeno_bytes_grow(list);
    ZENO_BYTES(list)[list->len++] = (uint8_t)item;
}

/* `[1, 2, 3]` where a list[u8] is wanted. Each byte travels through
 * `...` as an int64_t. */
static zeno_list *zeno_bytes_of(int count, ...) {
    zeno_list *list = zeno_bytes_new(count);
    va_list items;
    va_start(items, count);
    for (int i = 0; i < count; i++) ZENO_BYTES(list)[i] = (uint8_t)va_arg(items, int64_t);
    va_end(items);
    list->len = count;
    return list;
}
#ifdef ZENO_BYTES_FROM

/* The same for a long list[u8] written out: its bytes, copied once. */
static zeno_list *zeno_bytes_from(const uint8_t *data, int64_t count) {
    zeno_list *list = zeno_bytes_new(count);
    memcpy(list->items, data, (size_t)count);
    list->len = count;
    return list;
}
#endif /* ZENO_BYTES_FROM */

static zeno_list *zeno_bytes_copy(zeno_list *list) {
    zeno_list *copy = zeno_bytes_new(list->len);
    if (list->len > 0) memcpy(copy->items, list->items, (size_t)list->len);
    copy->len = list->len;
    return copy;
}

static zeno_list *zeno_bytes_concat(zeno_list *a, zeno_list *b) {
    zeno_list *joined = zeno_bytes_new(a->len + b->len);
    if (a->len > 0) memcpy(ZENO_BYTES(joined), a->items, (size_t)a->len);
    if (b->len > 0) memcpy(ZENO_BYTES(joined) + a->len, b->items, (size_t)b->len);
    joined->len = a->len + b->len;
    return joined;
}

/* `bytes + [300]`: a list[u8] and a list[int] make a list[int], one slot
 * to an item (36.2). */
static zeno_list *zeno_list_concat_mixed(zeno_list *a, bool a_bytes, zeno_list *b, bool b_bytes) {
    zeno_list *joined = zeno_list_new(a->len + b->len);
    for (int64_t i = 0; i < a->len; i++) {
        zeno_slot slot = a_bytes ? (zeno_slot){.i = ZENO_BYTES(a)[i]} : a->items[i];
        zeno_list_append(joined, slot);
    }
    for (int64_t i = 0; i < b->len; i++) {
        zeno_slot slot = b_bytes ? (zeno_slot){.i = ZENO_BYTES(b)[i]} : b->items[i];
        zeno_list_append(joined, slot);
    }
    return joined;
}

#ifdef ZENO_BYTES_REPEATED

/* `[0] * 1514`: the bytes so many times over (decision 100.1). One byte
 * fills the list with `memset`; more are copied once, then what is
 * copied is copied again, doubling. The list is made at its size at
 * once, as before. */
static zeno_list *zeno_bytes_repeated(zeno_list *list, int64_t times, int line, int col) {
    zeno_repeat_check(times, line, col);
    int64_t len = times > 0 ? list->len * times : 0;
    zeno_list *repeated = zeno_bytes_new(len);
    if (len > 0 && list->len == 1) {
        memset(repeated->items, ZENO_BYTES(list)[0], (size_t)len);
    } else if (len > 0) {
        memcpy(repeated->items, list->items, (size_t)list->len);
        for (int64_t done = list->len; done < len;) {
            int64_t more = done < len - done ? done : len - done;
            memcpy(ZENO_BYTES(repeated) + done, repeated->items, (size_t)more);
            done += more;
        }
    }
    repeated->len = len;
    return repeated;
}
#endif /* ZENO_BYTES_REPEATED */

static uint8_t *zeno_bytes_at(zeno_list *list, int64_t i, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (i < 0 || i >= list->len) {
        zeno_fail("IndexError",
                  zeno_join(4, "index ", zeno_str_int(i), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else
    (void)line;
    (void)col;
#endif
    return &ZENO_BYTES(list)[i];
}

#ifdef ZENO_NEVER

/* The traps, for a build asked for with the word `trap` (decision 106): each test
 * the build left out because it cannot fire is kept as a trap, to show
 * that it never does. Each takes what the test takes, so that the program
 * is the one with the tests but for their names. One that fires stops
 * the program; no `try` catches it, as none could catch a test that the
 * build without the word leaves out. */
static void zeno_never_fired(int line, int col) {
    zeno_bug("a check Zeno left out would have fired", line, col);
}

static int64_t zeno_never_add(int64_t a, int64_t b, int line, int col) {
    int64_t result;
    if (zeno_add_overflows(a, b, &result)) zeno_never_fired(line, col);
    return result;
}

static int64_t zeno_never_sub(int64_t a, int64_t b, int line, int col) {
    int64_t result;
    if (zeno_sub_overflows(a, b, &result)) zeno_never_fired(line, col);
    return result;
}

static int64_t zeno_never_mul(int64_t a, int64_t b, int line, int col) {
    int64_t result;
    if (zeno_mul_overflows(a, b, &result)) zeno_never_fired(line, col);
    return result;
}

static int64_t zeno_never_neg(int64_t a, int line, int col) {
    return zeno_never_sub(0, a, line, col);
}

static int64_t zeno_never_shl(int64_t a, int64_t n, int line, int col) {
    if (n < 0 || n > 63) zeno_never_fired(line, col);
    int64_t shifted = (int64_t)((uint64_t)a << n);
    if ((shifted < 0 ? ~(~shifted >> n) : shifted >> n) != a) zeno_never_fired(line, col);
    return shifted;
}

/* Left out only for a number not below 0. */
static int64_t zeno_never_shr(int64_t a, int64_t n, int line, int col) {
    if (n < 0 || n > 63 || a < 0) zeno_never_fired(line, col);
    return a >> n;
}

/* `xs[i]` at one of the list's own positions. */
static zeno_slot *zeno_never_list_at(zeno_list *list, int64_t i, int line, int col) {
    if (i < 0 || i >= list->len) zeno_never_fired(line, col);
    return &list->items[i];
}

static uint8_t *zeno_never_bytes_at(zeno_list *list, int64_t i, int line, int col) {
    if (i < 0 || i >= list->len) zeno_never_fired(line, col);
    return &ZENO_BYTES(list)[i];
}

/* `u8(n)` of a number seen to be a u8's. */
static int64_t zeno_never_fit(int64_t n, int64_t min, int64_t max, const char *size, int line, int col) {
    (void)size;
    if (n < min || n > max) zeno_never_fired(line, col);
    return n;
}

/* `u8.wrap(n)` of a number seen to be a u8's: the number itself. */
static int64_t zeno_never_wrap(int64_t n, int bits, bool is_signed) {
    if (zeno_wrap(n, bits, is_signed) != n) {
        zeno_sayf("error: a check Zeno left out would have fired: `.wrap` of a number not of its type\n");
        zeno_stop(1);
    }
    return n;
}
/* (the end of the traps) */
#endif /* ZENO_NEVER */
static int64_t zeno_bytes_pop(zeno_list *list, int line, int col) {
#ifndef ZENO_MINIMAL
    if (list->len == 0) zeno_fail("IndexError", "cannot pop from an empty list", line, col);
#endif /* ZENO_MINIMAL */
    return ZENO_BYTES(list)[--list->len];
}

static int64_t zeno_bytes_pop_at(zeno_list *list, int64_t at, int line, int col) {
    int64_t item = *zeno_bytes_at(list, at, line, col);
    memmove(ZENO_BYTES(list) + at, ZENO_BYTES(list) + at + 1, (size_t)(list->len - at - 1));
    list->len--;
    return item;
}

static void zeno_bytes_insert(zeno_list *list, int64_t at, int64_t item, int line, int col) {
#ifndef ZENO_MINIMAL
    if (at < 0 || at > list->len) {
        zeno_fail("IndexError",
                  zeno_join(4, "cannot insert at ", zeno_str_int(at), " in a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    zeno_bytes_append(list, item);
    memmove(ZENO_BYTES(list) + at + 1, ZENO_BYTES(list) + at, (size_t)(list->len - 1 - at));
    ZENO_BYTES(list)[at] = (uint8_t)item;
}

static const char *zeno_bytes_str(zeno_list *list) {
    /* At most "255, " for each, the brackets and the end. */
    char *text = zeno_alloc_text((size_t)list->len * 5 + 3);
    char *end = text;
    *end++ = '[';
    for (int64_t i = 0; i < list->len; i++) {
        if (i > 0) {
            *end++ = ',';
            *end++ = ' ';
        }
        unsigned n = ZENO_BYTES(list)[i];
        if (n >= 100) *end++ = (char)('0' + n / 100);
        if (n >= 10) *end++ = (char)('0' + n / 10 % 10);
        *end++ = (char)('0' + n % 10);
    }
    *end++ = ']';
    *end = '\0';
    return text;
}

static bool zeno_bytes_eq(zeno_list *a, zeno_list *b) {
    return a->len == b->len && (a->len == 0 || memcmp(a->items, b->items, (size_t)a->len) == 0);
}

/* `bytes == [1, 2]`, where the list written out is a list of ints. */
static bool zeno_bytes_eq_ints(zeno_list *bytes, zeno_list *ints) {
    if (bytes->len != ints->len) return false;
    for (int64_t i = 0; i < bytes->len; i++) {
        if (ZENO_BYTES(bytes)[i] != ints->items[i].i) return false;
    }
    return true;
}

#ifdef ZENO_MAYBE_BYTES_EQ
/* The same where one side may be `none` (NULL), which no list equals:
 * `card.read_block(1) == [1, 2]`. */
static bool zeno_maybe_bytes_eq_ints(zeno_list *bytes, zeno_list *ints) {
    return bytes != NULL && ints != NULL && zeno_bytes_eq_ints(bytes, ints);
}

#endif /* ZENO_MAYBE_BYTES_EQ */
static int64_t zeno_bytes_find(zeno_list *list, int64_t item) {
    if (item < 0 || item > 255 || list->len == 0) return -1;
    const uint8_t *at = memchr(list->items, (int)item, (size_t)list->len);
    return at == NULL ? -1 : (int64_t)(at - ZENO_BYTES(list));
}

static bool zeno_bytes_contains(zeno_list *list, int64_t item) {
    return zeno_bytes_find(list, item) >= 0;
}
#ifdef ZENO_BYTES_SWAP

static void zeno_bytes_swap(zeno_list *list, int64_t i, int64_t j, int line, int col) {
    uint8_t *a = zeno_bytes_at(list, i, line, col);
    uint8_t *b = zeno_bytes_at(list, j, line, col);
    uint8_t kept = *a;
    *a = *b;
    *b = kept;
}
#endif /* ZENO_BYTES_SWAP */

static void zeno_bytes_reverse(zeno_list *list) {
    for (int64_t i = 0, j = list->len - 1; i < j; i++, j--) {
        uint8_t item = ZENO_BYTES(list)[i];
        ZENO_BYTES(list)[i] = ZENO_BYTES(list)[j];
        ZENO_BYTES(list)[j] = item;
    }
}

static void zeno_bytes_clear(zeno_list *list) {
    list->len = 0;
}

/* Smallest first. With only 256 values a byte can have, counting how
 * many there are of each is quicker than any sort that compares, and
 * needs no room but the counts. */
static void zeno_bytes_sort(zeno_list *list) {
    int64_t counts[256] = {0};
    for (int64_t i = 0; i < list->len; i++) counts[ZENO_BYTES(list)[i]]++;
    int64_t at = 0;
    for (int value = 0; value < 256; value++) {
        for (int64_t k = 0; k < counts[value]; k++) ZENO_BYTES(list)[at++] = (uint8_t)value;
    }
}

/* `bytes.sort(key)`: the bytes go into a list of slots for the heapsort
 * that every list uses, and come back in their new order. */
static void zeno_bytes_sort_by(zeno_list *list, zeno_list *keys, int kind, int line, int col) {
    zeno_list *slots = zeno_list_new(list->len);
    for (int64_t i = 0; i < list->len; i++) slots->items[i].i = ZENO_BYTES(list)[i];
    slots->len = list->len;
    zeno_list_sort_by(slots, keys, kind, line, col);
    for (int64_t i = 0; i < list->len; i++) ZENO_BYTES(list)[i] = (uint8_t)slots->items[i].i;
    zeno_list_drop(slots);
}

static zeno_list *zeno_bytes_slice(zeno_list *list, int64_t from, int64_t to, bool to_end, int line, int col) {
    zeno_slice_ends(from, &to, to_end, list->len, "list", line, col);
    zeno_list *slice = zeno_bytes_new(to - from);
    if (to > from) memcpy(slice->items, ZENO_BYTES(list) + from, (size_t)(to - from));
    slice->len = to - from;
    return slice;
}

#ifdef ZENO_LIST_PUT

/* `xs.put(at, ys)`: the items of `ys` over those of `xs` from `at`,
 * where they are, and nothing written unless all of them fit. `ys` may
 * be `xs` itself, which `memmove` allows for (decision 85.1). A table
 * is read here as the list it is. */
static void zeno_list_put(zeno_list *list, int64_t at, const zeno_list *given, int line, int col) {
#ifndef ZENO_MINIMAL
    if (at < 0 || at > list->len || given->len > list->len - at) {
        int64_t to = at > 0 && given->len > INT64_MAX - at ? INT64_MAX : at + given->len;
        zeno_fail("IndexError",
                  zeno_join(6, "put ", zeno_str_int(at), " to ", zeno_str_int(to), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
    if (given->len == 0) return;
    /* `memcpy`, which the C library does a word at a time wherever the
     * two ends lie, unless the items overlap, as they do when `ys` is
     * `xs` or a part of it lent (decision 100.3): then `memmove`. */
    zeno_slot *to = list->items + at;
    size_t count = (size_t)given->len * sizeof(zeno_slot);
    uintptr_t start = (uintptr_t)to, from = (uintptr_t)given->items;
    if (from < start + count && start < from + count) {
        memmove(to, given->items, count);
    } else {
        memcpy(to, given->items, count);
    }
}
#endif /* ZENO_LIST_PUT */
#ifdef ZENO_BYTES_PUT

/* The same for a list[u8], a byte an item. */
static void zeno_bytes_put(zeno_list *list, int64_t at, const zeno_list *given, int line, int col) {
#ifndef ZENO_MINIMAL
    if (at < 0 || at > list->len || given->len > list->len - at) {
        int64_t to = at > 0 && given->len > INT64_MAX - at ? INT64_MAX : at + given->len;
        zeno_fail("IndexError",
                  zeno_join(6, "put ", zeno_str_int(at), " to ", zeno_str_int(to), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
    if (given->len == 0) return;
    /* As for a list of slots, above. */
    uint8_t *to = ZENO_BYTES(list) + at;
    size_t count = (size_t)given->len;
    uintptr_t start = (uintptr_t)to, from = (uintptr_t)given->items;
    if (from < start + count && start < from + count) {
        memmove(to, given->items, count);
    } else {
        memcpy(to, given->items, count);
    }
}
#endif /* ZENO_BYTES_PUT */
#ifdef ZENO_BYTES_EXTEND

/* `xs.extend(ys)` of bytes: `count` of them from `from` in `given`, at the
 * end of `list` (decision 100.2). The list grows as the appends grew it,
 * as many times and to the same sizes, so that the pool is asked for the
 * same blocks in the same order and says the same when it is full; then
 * the bytes are copied once. `given` may be `list` itself, whose items
 * the growing moved: they are looked for after it. What is copied lies
 * below the list's old length and goes above it, so nothing overlaps. */
static void zeno_bytes_extend(zeno_list *list, const zeno_list *given, int64_t from, int64_t count) {
    /* A part of the list itself, lent (decision 100.4), is found again
     * where the list's items are once they have grown. */
    uintptr_t items = (uintptr_t)((const uint8_t *)given->items + from);
    uintptr_t at = items - (uintptr_t)list->items;
    bool own = items >= (uintptr_t)list->items && at < (uintptr_t)list->room;
    while (list->room < list->len + count) zeno_bytes_grow(list);
    memcpy(ZENO_BYTES(list) + list->len, own ? ZENO_BYTES(list) + at : (const uint8_t *)items, (size_t)count);
    list->len += count;
}
#endif /* ZENO_BYTES_EXTEND */
#ifdef ZENO_LIST_EXTEND

/* The same for a list of plain numbers or `bool`, a slot an item. */
static void zeno_list_extend(zeno_list *list, const zeno_list *given, int64_t from, int64_t count) {
    uintptr_t items = (uintptr_t)(given->items + from);
    uintptr_t at = items - (uintptr_t)list->items;
    bool own = items >= (uintptr_t)list->items && at < (uintptr_t)list->room * sizeof(zeno_slot);
    while (list->room < list->len + count) zeno_list_grow(list);
    memcpy(list->items + list->len, own ? (const zeno_slot *)((uintptr_t)list->items + at) : (const zeno_slot *)items,
           (size_t)count * sizeof(zeno_slot));
    list->len += count;
}
#endif /* ZENO_LIST_EXTEND */
#ifdef ZENO_BYTES_LEND

/* `xs.slice(from, to)` given straight to a built-in that only reads it
 * (decision 100.4): no new list, but `part`, which the caller keeps for
 * the statement, shows the items where they are in `list`. The ends are
 * checked as `slice` checks them. */
static zeno_list *zeno_bytes_lend(zeno_list *part, zeno_list *list, int64_t from, int64_t to, bool to_end, int line,
                                  int col) {
    zeno_slice_ends(from, &to, to_end, list->len, "list", line, col);
    part->len = to - from;
    part->room = to - from;
    part->items = to > from ? (zeno_slot *)(ZENO_BYTES(list) + from) : list->items;
    return part;
}
#endif /* ZENO_BYTES_LEND */
#ifdef ZENO_LIST_LEND

/* The same for a list of plain numbers or `bool`, a slot an item. */
static zeno_list *zeno_list_lend(zeno_list *part, zeno_list *list, int64_t from, int64_t to, bool to_end, int line,
                                 int col) {
    zeno_slice_ends(from, &to, to_end, list->len, "list", line, col);
    part->len = to - from;
    part->room = to - from;
    part->items = to > from ? list->items + from : list->items;
    return part;
}
#endif /* ZENO_LIST_LEND */
#ifdef ZENO_LIST_CUT

/* `xs.cut(from, to)`: the items `slice` would give, taken out of the
 * list where it is, and the items after them moved down. Nothing moves
 * unless both ends are inside the list. The slots move to the new list,
 * so an item that has an owner has the new list as its owner, and
 * nothing is copied (decision 93.2). */
static zeno_list *zeno_list_cut(zeno_list *list, int64_t from, int64_t to, bool to_end, int line, int col) {
    if (to_end) to = list->len;
#ifndef ZENO_MINIMAL
    if (from < 0 || to < from || to > list->len) {
        zeno_fail("IndexError",
                  zeno_join(6, "cut ", zeno_str_int(from), " to ", zeno_str_int(to), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
    int64_t count = to - from;
    zeno_list *cut = zeno_list_new(count);
    if (count > 0) {
        memcpy(cut->items, list->items + from, (size_t)count * sizeof(zeno_slot));
        memmove(list->items + from, list->items + to, (size_t)(list->len - to) * sizeof(zeno_slot));
        memset(list->items + list->len - count, 0, (size_t)count * sizeof(zeno_slot));
    }
    cut->len = count;
    list->len -= count;
    return cut;
}
#endif /* ZENO_LIST_CUT */
#ifdef ZENO_BYTES_CUT

/* The same for a list[u8], a byte an item. */
static zeno_list *zeno_bytes_cut(zeno_list *list, int64_t from, int64_t to, bool to_end, int line, int col) {
    if (to_end) to = list->len;
#ifndef ZENO_MINIMAL
    if (from < 0 || to < from || to > list->len) {
        zeno_fail("IndexError",
                  zeno_join(6, "cut ", zeno_str_int(from), " to ", zeno_str_int(to), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
    int64_t count = to - from;
    zeno_list *cut = zeno_bytes_new(count);
    if (count > 0) {
        memcpy(cut->items, ZENO_BYTES(list) + from, (size_t)count);
        memmove(ZENO_BYTES(list) + from, ZENO_BYTES(list) + to, (size_t)(list->len - to));
    }
    cut->len = count;
    list->len -= count;
    return cut;
}
#endif /* ZENO_BYTES_CUT */
/* No sum of bytes can overflow an int: a list would need more than
 * 2^55 of them. */
static int64_t zeno_bytes_sum(zeno_list *list) {
    int64_t total = 0;
    for (int64_t i = 0; i < list->len; i++) total += ZENO_BYTES(list)[i];
    return total;
}

static int64_t zeno_bytes_best(zeno_list *list, bool smallest, const char *name, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_list_not_empty(list, name, line, col);
#else /* ZENO_MINIMAL */
    (void)name;
#endif /* ZENO_MINIMAL */
    int64_t best = ZENO_BYTES(list)[0];
    for (int64_t i = 1; i < list->len; i++) {
        int64_t item = ZENO_BYTES(list)[i];
        if (smallest ? item < best : item > best) best = item;
    }
    return best;
}
#ifdef ZENO_SMALL

/* ------------------------------------------- Lists of other sized numbers
 *
 * A `list[i16]`, and a list of any sized number but `u8` (which has the
 * functions above) and `u64`: a zeno_list whose `items` are the numbers
 * at their own size, two bytes an item for i16 and u16, four for i32, u32
 * and f32, one for i8 (decision 113). `len` and `room` count items. The
 * compiler knows the type and calls the functions stamped for it below;
 * those that only move items call these, which are told the item's size. */

static zeno_list *zeno_small_new(int64_t room, size_t size) {
    zeno_list *list = (zeno_list *)zeno_alloc(sizeof(zeno_list));
    list->len = 0;
    list->room = room;
    list->items = room > 0 ? (zeno_slot *)zeno_alloc_number_rows(zeno_room_bytes(room, size)) : NULL;
    return list;
}

ZENO_NOINLINE static void zeno_small_grow(zeno_list *list, size_t size) {
    int64_t room = list->room < 8 ? 8 : list->room * 2;
    list->items = (zeno_slot *)zeno_number_rows_grow((char *)list->items, (size_t)list->len * size, (size_t)room * size);
    list->room = room;
}

static zeno_list *zeno_small_copy(zeno_list *list, size_t size) {
    zeno_list *copy = zeno_small_new(list->len, size);
    if (list->len > 0) memcpy(copy->items, list->items, (size_t)list->len * size);
    copy->len = list->len;
    return copy;
}

static zeno_list *zeno_small_concat(zeno_list *a, zeno_list *b, size_t size) {
    zeno_list *joined = zeno_small_new(a->len + b->len, size);
    if (a->len > 0) memcpy(joined->items, a->items, (size_t)a->len * size);
    if (b->len > 0) memcpy((char *)joined->items + (size_t)a->len * size, b->items, (size_t)b->len * size);
    joined->len = a->len + b->len;
    return joined;
}

/* `[i16.wrap(0)] * 512`: as for bytes, the items copied once, then what
 * is copied copied again, doubling. */
static zeno_list *zeno_small_repeated(zeno_list *list, int64_t times, size_t size, int line, int col) {
    zeno_repeat_check(times, line, col);
    int64_t len = times > 0 ? list->len * times : 0;
    zeno_list *repeated = zeno_small_new(len, size);
    if (len > 0) {
        memcpy(repeated->items, list->items, (size_t)list->len * size);
        for (int64_t done = list->len; done < len;) {
            int64_t more = done < len - done ? done : len - done;
            memcpy((char *)repeated->items + (size_t)done * size, repeated->items, (size_t)more * size);
            done += more;
        }
    }
    repeated->len = len;
    return repeated;
}

static void zeno_small_check(zeno_list *list, int64_t i, int line, int col) {
#ifndef ZENO_UNCHECKED
    if (i < 0 || i >= list->len) {
        zeno_fail("IndexError",
                  zeno_join(4, "index ", zeno_str_int(i), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else
    (void)list;
    (void)i;
    (void)line;
    (void)col;
#endif
}

static void zeno_small_pop_check(zeno_list *list, int line, int col) {
#ifndef ZENO_MINIMAL
    if (list->len == 0) zeno_fail("IndexError", "cannot pop from an empty list", line, col);
#else /* ZENO_MINIMAL */
    (void)list;
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
}

/* The item at `at` taken out: the ones after it move down. */
static void zeno_small_close(zeno_list *list, int64_t at, size_t size) {
    char *items = (char *)list->items;
    memmove(items + (size_t)at * size, items + (size_t)(at + 1) * size, (size_t)(list->len - at - 1) * size);
    list->len--;
}

/* Room for an item at `at`: the ones from it move up, and the list is one
 * longer. What is at `at` is the caller's to write. */
static void zeno_small_open(zeno_list *list, int64_t at, size_t size, int line, int col) {
#ifndef ZENO_MINIMAL
    if (at < 0 || at > list->len) {
        zeno_fail("IndexError",
                  zeno_join(4, "cannot insert at ", zeno_str_int(at), " in a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
    if (list->len == list->room) zeno_small_grow(list, size);
    char *items = (char *)list->items;
    memmove(items + (size_t)(at + 1) * size, items + (size_t)at * size, (size_t)(list->len - at) * size);
    list->len++;
}

static zeno_list *zeno_small_slice(zeno_list *list, int64_t from, int64_t to, bool to_end, size_t size, int line,
                                   int col) {
    zeno_slice_ends(from, &to, to_end, list->len, "list", line, col);
    zeno_list *slice = zeno_small_new(to - from, size);
    if (to > from) memcpy(slice->items, (char *)list->items + (size_t)from * size, (size_t)(to - from) * size);
    slice->len = to - from;
    return slice;
}

/* `xs.put(at, ys)`, as zeno_list_put does it. */
static void zeno_small_put(zeno_list *list, int64_t at, const zeno_list *given, size_t size, int line, int col) {
#ifndef ZENO_MINIMAL
    if (at < 0 || at > list->len || given->len > list->len - at) {
        int64_t to = at > 0 && given->len > INT64_MAX - at ? INT64_MAX : at + given->len;
        zeno_fail("IndexError",
                  zeno_join(6, "put ", zeno_str_int(at), " to ", zeno_str_int(to), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
    if (given->len == 0) return;
    char *to = (char *)list->items + (size_t)at * size;
    size_t count = (size_t)given->len * size;
    uintptr_t start = (uintptr_t)to, from = (uintptr_t)given->items;
    if (from < start + count && start < from + count) {
        memmove(to, given->items, count);
    } else {
        memcpy(to, given->items, count);
    }
}

/* `xs.extend(ys)`, as zeno_bytes_extend does it, `size` bytes an item. */
static void zeno_small_extend(zeno_list *list, const zeno_list *given, int64_t from, int64_t count, size_t size) {
    uintptr_t items = (uintptr_t)((const char *)given->items + (size_t)from * size);
    uintptr_t at = items - (uintptr_t)list->items;
    bool own = items >= (uintptr_t)list->items && at < (uintptr_t)list->room * size;
    while (list->room < list->len + count) zeno_small_grow(list, size);
    memcpy((char *)list->items + (size_t)list->len * size, own ? (const char *)list->items + at : (const char *)items,
           (size_t)count * size);
    list->len += count;
}

/* A part of a list lent where it is (decision 100.4). */
static zeno_list *zeno_small_lend(zeno_list *part, zeno_list *list, int64_t from, int64_t to, bool to_end, size_t size,
                                  int line, int col) {
    zeno_slice_ends(from, &to, to_end, list->len, "list", line, col);
    part->len = to - from;
    part->room = to - from;
    part->items = to > from ? (zeno_slot *)((char *)list->items + (size_t)from * size) : list->items;
    return part;
}

/* `xs.cut(from, to)`, as zeno_bytes_cut does it. */
static zeno_list *zeno_small_cut(zeno_list *list, int64_t from, int64_t to, bool to_end, size_t size, int line, int col) {
    if (to_end) to = list->len;
#ifndef ZENO_MINIMAL
    if (from < 0 || to < from || to > list->len) {
        zeno_fail("IndexError",
                  zeno_join(6, "cut ", zeno_str_int(from), " to ", zeno_str_int(to), " is out of range for a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
#else /* ZENO_MINIMAL */
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
    int64_t count = to - from;
    zeno_list *cut = zeno_small_new(count, size);
    if (count > 0) {
        char *items = (char *)list->items;
        memcpy(cut->items, items + (size_t)from * size, (size_t)count * size);
        memmove(items + (size_t)from * size, items + (size_t)to * size, (size_t)(list->len - to) * size);
    }
    cut->len = count;
    list->len -= count;
    return cut;
}

/* An item of a list as a slot, whatever the list keeps, for the two
 * functions below, which read two lists that keep their items in two
 * ways (113). `code` says how: 0 slots of ints, 1 slots of floats, 2 u8,
 * 3 i8, 4 u16, 5 i16, 6 u32, 7 i32, 8 f32. */
static zeno_slot zeno_small_slot(const zeno_list *list, int64_t i, int code) {
    switch (code) {
    case 2:
        return (zeno_slot){.i = ((const uint8_t *)list->items)[i]};
    case 3:
        return (zeno_slot){.i = ((const int8_t *)list->items)[i]};
    case 4:
        return (zeno_slot){.i = ((const uint16_t *)list->items)[i]};
    case 5:
        return (zeno_slot){.i = ((const int16_t *)list->items)[i]};
    case 6:
        return (zeno_slot){.i = ((const uint32_t *)list->items)[i]};
    case 7:
        return (zeno_slot){.i = ((const int32_t *)list->items)[i]};
    case 8:
        return (zeno_slot){.f = ((const float *)list->items)[i]};
#ifdef ZENO_SMALL_BOOL
    case 9: {
        /* The whole slot set, so that two slots compare as numbers too. */
        zeno_slot slot = {.i = 0};
        slot.b = ((const bool *)list->items)[i];
        return slot;
    }
#endif /* ZENO_SMALL_BOOL */
    default:
        return list->items[i];
    }
}

/* `a + b` where the two keep their items in two ways: a new list of slots. */
static zeno_list *zeno_small_join(zeno_list *a, int a_code, zeno_list *b, int b_code) {
    zeno_list *joined = zeno_list_new(a->len + b->len);
    for (int64_t i = 0; i < a->len; i++) {
        zeno_list_append(joined, zeno_small_slot(a, i, a_code));
    }
    for (int64_t i = 0; i < b->len; i++) {
        zeno_list_append(joined, zeno_small_slot(b, i, b_code));
    }
    return joined;
}

/* `a == b` of the same two: the same numbers in the same order. A list
 * that is `none` is equal to no list. */
static bool zeno_small_same(zeno_list *a, int a_code, zeno_list *b, int b_code) {
    if (a == NULL || b == NULL || a->len != b->len) return false;
    bool floats = a_code == 1 || a_code == 8 || b_code == 1 || b_code == 8;
#ifdef ZENO_SMALL_BOOL
    if (a_code == 9 || b_code == 9) {
        for (int64_t i = 0; i < a->len; i++) {
            if (zeno_small_slot(a, i, a_code).b != zeno_small_slot(b, i, b_code).b) return false;
        }
        return true;
    }
#endif /* ZENO_SMALL_BOOL */
    for (int64_t i = 0; i < a->len; i++) {
        zeno_slot x = zeno_small_slot(a, i, a_code);
        zeno_slot y = zeno_small_slot(b, i, b_code);
        if (floats ? x.f != y.f : x.i != y.i) return false;
    }
    return true;
}

/* The functions of each type begin. What follows, to where they end, is
 * written once for each type: emit_c.rs puts in the name (`i16`), the C
 * type (`int16_t`), the type an item is read as (`int64_t`, `double` for
 * an f32), how it is held in a slot of a list of slots, and the ends of
 * the type. Each item goes to a function and comes back as a value of the
 * type it is read as; the checker has seen that it fits. */

static zeno_list *zeno_small_new_ZENO_T(int64_t room) {
    return zeno_small_new(room, sizeof(ZENO_T_TYPE));
}

static void zeno_small_append_ZENO_T(zeno_list *list, ZENO_T_VALUE item) {
    if (list->len == list->room) zeno_small_grow(list, sizeof(ZENO_T_TYPE));
    ((ZENO_T_TYPE *)list->items)[list->len++] = (ZENO_T_TYPE)item;
}

/* `[1, 2, 3]` where this list is wanted: each item through `...` as an
 * int64_t, or a double for an f32. */
static zeno_list *zeno_small_of_ZENO_T(int count, ...) {
    zeno_list *list = zeno_small_new(count, sizeof(ZENO_T_TYPE));
    va_list items;
    va_start(items, count);
    for (int i = 0; i < count; i++) ((ZENO_T_TYPE *)list->items)[i] = (ZENO_T_TYPE)va_arg(items, ZENO_T_PASSED);
    va_end(items);
    list->len = count;
    return list;
}

/* A long list written out: its numbers, copied once. */
static zeno_list *zeno_small_from_ZENO_T(const ZENO_T_TYPE *data, int64_t count) {
    zeno_list *list = zeno_small_new(count, sizeof(ZENO_T_TYPE));
    if (count > 0) memcpy(list->items, data, (size_t)count * sizeof(ZENO_T_TYPE));
    list->len = count;
    return list;
}

static zeno_list *zeno_small_copy_ZENO_T(zeno_list *list) {
    return zeno_small_copy(list, sizeof(ZENO_T_TYPE));
}

static zeno_list *zeno_small_concat_ZENO_T(zeno_list *a, zeno_list *b) {
    return zeno_small_concat(a, b, sizeof(ZENO_T_TYPE));
}

/* This list and a list of slots, in either order, make a list of slots:
 * `samples + [100000]` (as bytes and ints do, 36.2). */
static zeno_list *zeno_small_repeated_ZENO_T(zeno_list *list, int64_t times, int line, int col) {
    return zeno_small_repeated(list, times, sizeof(ZENO_T_TYPE), line, col);
}

static ZENO_T_TYPE *zeno_small_at_ZENO_T(zeno_list *list, int64_t i, int line, int col) {
    zeno_small_check(list, i, line, col);
    return &((ZENO_T_TYPE *)list->items)[i];
}
#ifdef ZENO_NEVER

static ZENO_T_TYPE *zeno_never_small_at_ZENO_T(zeno_list *list, int64_t i, int line, int col) {
    if (i < 0 || i >= list->len) zeno_never_fired(line, col);
    return &((ZENO_T_TYPE *)list->items)[i];
}
#endif /* ZENO_NEVER */

static ZENO_T_VALUE zeno_small_pop_ZENO_T(zeno_list *list, int line, int col) {
    zeno_small_pop_check(list, line, col);
    return ((ZENO_T_TYPE *)list->items)[--list->len];
}

static ZENO_T_VALUE zeno_small_pop_at_ZENO_T(zeno_list *list, int64_t at, int line, int col) {
    ZENO_T_VALUE item = *zeno_small_at_ZENO_T(list, at, line, col);
    zeno_small_close(list, at, sizeof(ZENO_T_TYPE));
    return item;
}

static void zeno_small_insert_ZENO_T(zeno_list *list, int64_t at, ZENO_T_VALUE item, int line, int col) {
    zeno_small_open(list, at, sizeof(ZENO_T_TYPE), line, col);
    ((ZENO_T_TYPE *)list->items)[at] = (ZENO_T_TYPE)item;
}

/* Shown as a list of slots of the same numbers is: `show` is what shows
 * one such slot. */
static const char *zeno_small_str_ZENO_T(zeno_list *list, const char *(*show)(zeno_slot)) {
#ifdef ZENO_NO_COLLECTOR
    size_t start = zeno_text_top;
#endif /* ZENO_NO_COLLECTOR */
    const char *text = "[";
    for (int64_t i = 0; i < list->len; i++) {
        text = zeno_join(3, text, i > 0 ? ", " : "", show(ZENO_T_SLOT(((ZENO_T_TYPE *)list->items)[i])));
#ifdef ZENO_NO_COLLECTOR
        text = zeno_text_settle(start, text);
#endif /* ZENO_NO_COLLECTOR */
    }
    text = zeno_join(2, text, "]");
#ifdef ZENO_NO_COLLECTOR
    text = zeno_text_settle(start, text);
#endif /* ZENO_NO_COLLECTOR */
    return text;
}

/* Item by item with `==`, so that an f32's -0.0 equals 0.0 and a NaN
 * equals nothing, as in a list of slots. */
static bool zeno_small_eq_ZENO_T(zeno_list *a, zeno_list *b) {
    if (a->len != b->len) return false;
    for (int64_t i = 0; i < a->len; i++) {
        if (((ZENO_T_TYPE *)a->items)[i] != ((ZENO_T_TYPE *)b->items)[i]) return false;
    }
    return true;
}

/* This list and a list of slots of the same numbers: `samples == [1, 2]`. */
static int64_t zeno_small_find_ZENO_T(zeno_list *list, ZENO_T_VALUE item) {
    for (int64_t i = 0; i < list->len; i++) {
        if (((ZENO_T_TYPE *)list->items)[i] == item) return i;
    }
    return -1;
}

static bool zeno_small_contains_ZENO_T(zeno_list *list, ZENO_T_VALUE item) {
    return zeno_small_find_ZENO_T(list, item) >= 0;
}

static void zeno_small_swap_ZENO_T(zeno_list *list, int64_t i, int64_t j, int line, int col) {
    zeno_small_check(list, i, line, col);
    zeno_small_check(list, j, line, col);
    ZENO_T_TYPE *items = (ZENO_T_TYPE *)list->items;
    ZENO_T_TYPE kept = items[i];
    items[i] = items[j];
    items[j] = kept;
}

static void zeno_small_reverse_ZENO_T(zeno_list *list) {
    ZENO_T_TYPE *items = (ZENO_T_TYPE *)list->items;
    for (int64_t i = 0, j = list->len - 1; i < j; i++, j--) {
        ZENO_T_TYPE item = items[i];
        items[i] = items[j];
        items[j] = item;
    }
}

static void zeno_small_clear_ZENO_T(zeno_list *list) {
    list->len = 0;
}

/* Smallest first: the heapsort of a list of slots, `kind` as for one,
 * the items compared as their slots are. */
static void zeno_small_sift_ZENO_T(ZENO_T_TYPE *items, int64_t root, int64_t end, int kind) {
    for (;;) {
        int64_t child = 2 * root + 1;
        if (child >= end) return;
        if (child + 1 < end && zeno_before(ZENO_T_SLOT(items[child]), ZENO_T_SLOT(items[child + 1]), kind)) child++;
        if (!zeno_before(ZENO_T_SLOT(items[root]), ZENO_T_SLOT(items[child]), kind)) return;
        ZENO_T_TYPE item = items[root];
        items[root] = items[child];
        items[child] = item;
        root = child;
    }
}

static void zeno_small_sort_ZENO_T(zeno_list *list, int kind) {
    ZENO_T_TYPE *items = (ZENO_T_TYPE *)list->items;
    for (int64_t root = list->len / 2 - 1; root >= 0; root--) zeno_small_sift_ZENO_T(items, root, list->len, kind);
    for (int64_t end = list->len - 1; end > 0; end--) {
        ZENO_T_TYPE item = items[0];
        items[0] = items[end];
        items[end] = item;
        zeno_small_sift_ZENO_T(items, 0, end, kind);
    }
}

/* `samples.sort(key)`: through a list of slots, as for bytes. */
static void zeno_small_sort_by_ZENO_T(zeno_list *list, zeno_list *keys, int kind, int line, int col) {
    zeno_list *slots = zeno_list_new(list->len);
    for (int64_t i = 0; i < list->len; i++) slots->items[i] = ZENO_T_SLOT(((ZENO_T_TYPE *)list->items)[i]);
    slots->len = list->len;
    zeno_list_sort_by(slots, keys, kind, line, col);
    for (int64_t i = 0; i < list->len; i++) ((ZENO_T_TYPE *)list->items)[i] = (ZENO_T_TYPE)ZENO_T_READ(slots->items[i]);
    zeno_list_drop(slots);
}

static zeno_list *zeno_small_slice_ZENO_T(zeno_list *list, int64_t from, int64_t to, bool to_end, int line, int col) {
    return zeno_small_slice(list, from, to, to_end, sizeof(ZENO_T_TYPE), line, col);
}

static void zeno_small_put_ZENO_T(zeno_list *list, int64_t at, const zeno_list *given, int line, int col) {
    zeno_small_put(list, at, given, sizeof(ZENO_T_TYPE), line, col);
}

static void zeno_small_extend_ZENO_T(zeno_list *list, const zeno_list *given, int64_t from, int64_t count) {
    zeno_small_extend(list, given, from, count, sizeof(ZENO_T_TYPE));
}

static zeno_list *zeno_small_lend_ZENO_T(zeno_list *part, zeno_list *list, int64_t from, int64_t to, bool to_end, int line,
                                         int col) {
    return zeno_small_lend(part, list, from, to, to_end, sizeof(ZENO_T_TYPE), line, col);
}

static zeno_list *zeno_small_cut_ZENO_T(zeno_list *list, int64_t from, int64_t to, bool to_end, int line, int col) {
    return zeno_small_cut(list, from, to, to_end, sizeof(ZENO_T_TYPE), line, col);
}

/* `sum`: in an int, which no list of these can overflow (it would need
 * 2^32 items); an f32's added in 32 bits, one at a time (41.2). */
static ZENO_T_VALUE zeno_small_sum_ZENO_T(zeno_list *list) {
    ZENO_T_SUM total = 0;
    for (int64_t i = 0; i < list->len; i++) total = (ZENO_T_SUM)(total + ((ZENO_T_TYPE *)list->items)[i]);
    return total;
}

static ZENO_T_VALUE zeno_small_best_ZENO_T(zeno_list *list, bool smallest, const char *name, int line, int col) {
#ifndef ZENO_MINIMAL
    zeno_list_not_empty(list, name, line, col);
#else /* ZENO_MINIMAL */
    (void)name;
    (void)line;
    (void)col;
#endif /* ZENO_MINIMAL */
    ZENO_T_VALUE best = ((ZENO_T_TYPE *)list->items)[0];
    for (int64_t i = 1; i < list->len; i++) {
        ZENO_T_VALUE item = ((ZENO_T_TYPE *)list->items)[i];
        if (smallest ? item < best : item > best) best = item;
    }
    return best;
}
/* The functions of each type end. */
#endif /* ZENO_SMALL */

/* ------------------------------------------------------------ Serial ports
 *
 * `serial(1, 115200 baud)`, `port.write(text)`, `port.write_bytes(bytes)`
 * and `port.read_byte()`, over the three functions of the board layer
 * for a serial port (see "The board"). Only a program that makes a port
 * keeps this part. */

#ifdef ZENO_SERIAL_PORTS
/* The port with that number, opened at that speed, if the board has it. */
static int64_t zeno_serial(int64_t number, double baud, int line, int col) {
#ifndef ZENO_MINIMAL
    if (number < 0 || number >= ZENO_SERIALS) {
        zeno_fail("ValueError",
                  zeno_join(4, "this board has no serial port ", zeno_str_int(number), ". Its ports are 0 to ",
                            zeno_str_int(ZENO_SERIALS - 1)),
                  line, col);
    }
    if (!(baud > 0.0)) {
        zeno_fail("ValueError", "the speed of a serial port must be above 0 baud", line, col);
    }
#endif /* ZENO_MINIMAL */
    zeno_board_serial_open((int)number, baud);
    return number;
}

/* Text goes as the bytes of its UTF-8, and no line end is added. */
static void zeno_serial_write(int64_t port, const char *text) {
    zeno_board_serial_write((int)port, (const uint8_t *)text, strlen(text));
}

static void zeno_serial_write_bytes(int64_t port, zeno_list *bytes) {
    zeno_board_serial_write((int)port, ZENO_BYTES(bytes), (size_t)bytes->len);
}

/* The next byte, or -1 when no more can come. The compiler makes it a
 * `u8 or none` with `zeno_found`. */
static int64_t zeno_serial_read_byte(int64_t port) {
    return zeno_board_serial_read((int)port);
}

static bool zeno_serial_has_byte(int64_t port) {
    return zeno_board_serial_ready((int)port);
}
#ifdef ZENO_SERIAL_ENDED

/* `port.ended()`: can no more bytes ever come (decision 81.8)? On a board
 * never. On a computer, after the end of what was typed or piped in:
 * only a read that would not wait is made to find out, and a byte it
 * finds is put back, as `has_byte` does. */
static bool zeno_serial_ended(int64_t port) {
    (void)port;
#ifndef ZENO_BOARD
    fflush(stdout);
    zeno_keyboard_start();
    if (zeno_keyboard_put_back) return false;
    if (feof(stdin)) return true;
    if (!zeno_keyboard_would_not_wait()) return false;
    int byte = getchar();
    if (byte == EOF) return true;
    ungetc(byte, stdin);
    zeno_keyboard_put_back = true;
    return false;
#else
    return false;
#endif
}
#endif /* ZENO_SERIAL_ENDED */
#endif /* ZENO_SERIAL_PORTS */

#ifdef ZENO_STORAGE_PIECE
/* ----------------------------------------------------------------- Storage
 *
 * `storage(64)`, `memory.read(at, count)`, `memory.write(at, bytes)` and
 * `memory.erase()`, over the two functions of the board layer for its
 * storage (see "The board" and docs/storage.md, decision 80). A board has
 * one storage, so a `Storage` is how many bytes of it the program uses.
 * Only a program that opens one keeps this part. */

#ifndef ZENO_STORAGE_BYTES
#error "this program keeps bytes with `storage`, and the board's header does not say how many it keeps: #define ZENO_STORAGE_BYTES and write zeno_board_storage_read and zeno_board_storage_write (docs/storage.md)"
#define ZENO_STORAGE_BYTES 1 /* the one error, and none after it */
#define zeno_board_storage_read(at, bytes, count) ((void)(at), (void)(bytes), (void)(count))
#define zeno_board_storage_write(at, bytes, count) ((void)(at), (void)(bytes), (void)(count))
#endif /* ZENO_STORAGE_BYTES */

static int64_t zeno_storage(int64_t size, int line, int col) {
#ifndef ZENO_MINIMAL
    if (size < 1 || size > ZENO_STORAGE_BYTES) {
        zeno_fail("ValueError",
                  zeno_join(4, "this board keeps ", zeno_str_int(ZENO_STORAGE_BYTES),
                            " bytes, so `storage` opens 1 to that many, and was asked for ", zeno_str_int(size)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
#ifndef ZENO_BOARD
    const char *wrong = zeno_storage_begin();
#ifndef ZENO_MINIMAL
    if (wrong != NULL) zeno_fail("FileError", wrong, line, col);
#endif /* ZENO_MINIMAL */
    (void)wrong;
#endif
    (void)line;
    (void)col;
    return size;
}

/* `count` bytes from `at` on, and every one of them inside. */
static void zeno_storage_inside(int64_t size, int64_t at, int64_t count, int line, int col) {
#ifndef ZENO_MINIMAL
    if (count < 0) {
        zeno_fail("IndexError", zeno_join(2, "a count of bytes is 0 or more, and this one is ", zeno_str_int(count)),
                  line, col);
    }
    if (at < 0 || at > size || count > size - at) {
        const char *what = count == 0   ? zeno_join(3, "position ", zeno_str_int(at), " is not inside")
                           : count == 1 ? zeno_join(3, "1 byte at position ", zeno_str_int(at), " is not inside")
                                        : zeno_join(4, zeno_str_int(count), " bytes at position ", zeno_str_int(at),
                                                    " are not all inside");
        zeno_fail("IndexError",
                  zeno_join(5, what, " the storage, which has ", zeno_str_int(size), " bytes: 0 to ",
                            zeno_str_int(size - 1)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    (void)size;
    (void)at;
    (void)count;
    (void)line;
    (void)col;
}

static zeno_list *zeno_storage_read(int64_t size, int64_t at, int64_t count, int line, int col) {
    zeno_storage_inside(size, at, count, line, col);
    zeno_list *bytes = zeno_bytes_new(count);
    if (count > 0) zeno_board_storage_read((size_t)at, ZENO_BYTES(bytes), (size_t)count);
    bytes->len = count;
    return bytes;
}

/* The bytes there are read first, and only the runs of them that differ
 * are written: a cell of flash or EEPROM lasts a counted number of
 * writes, and saving what did not change should cost none. */
static bool zeno_storage_put(int64_t at, const uint8_t *given, int64_t count, bool shown) {
    uint8_t there[32];
    bool changed = false;
    int64_t run = -1; /* where the bytes that differ begin, or none */
    for (int64_t i = 0; i <= count; i++) {
        if (i < count && i % 32 == 0) {
            int64_t piece = count - i < 32 ? count - i : 32;
            zeno_board_storage_read((size_t)(at + i), there, (size_t)piece);
        }
        bool differs = i < count && there[i % 32] != given[i];
        if (differs && run < 0) run = i;
        if (!differs && run >= 0) {
            zeno_board_storage_write((size_t)(at + run), given + run, (size_t)(i - run));
#ifndef ZENO_BOARD
            if (shown) zeno_storage_show((size_t)(at + run), given + run, (size_t)(i - run));
#endif
            changed = true;
            run = -1;
        }
    }
    (void)shown;
    return changed;
}

#ifndef ZENO_BOARD
/* A write to the file named in ZENO_STORAGE that failed. */
static void zeno_storage_written(int line, int col) {
#ifndef ZENO_MINIMAL
    const char *wrong = zeno_storage_wrong;
    zeno_storage_wrong = NULL;
    if (wrong != NULL) zeno_fail("FileError", wrong, line, col);
#endif /* ZENO_MINIMAL */
    (void)line;
    (void)col;
}
#endif

static void zeno_storage_write(int64_t size, int64_t at, zeno_list *bytes, int line, int col) {
    zeno_storage_inside(size, at, bytes->len, line, col);
    zeno_storage_put(at, ZENO_BYTES(bytes), bytes->len, true);
#ifndef ZENO_BOARD
    zeno_storage_written(line, col);
#endif
}

/* Every byte of it is 255 again: writes of 255, of only the bytes that
 * differ, as for `write`, and a line of its own when any did. */
static void zeno_storage_erase(int64_t size, int line, int col) {
    static const uint8_t erased[32] = {255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
                                       255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
                                       255, 255, 255, 255, 255, 255, 255, 255, 255, 255};
    bool changed = false;
    for (int64_t at = 0; at < size; at += 32) {
        int64_t piece = size - at < 32 ? size - at : 32;
        if (zeno_storage_put(at, erased, piece, false)) changed = true;
    }
#ifndef ZENO_BOARD
    if (changed) zeno_storage_show_erase(size);
    zeno_storage_written(line, col);
#endif
    (void)changed;
    (void)line;
    (void)col;
}

/* A storage as `print` shows it. */
static const char *zeno_str_storage(int64_t size) {
    return zeno_join(3, "Storage(", zeno_str_int(size), ")");
}

#endif /* ZENO_STORAGE_PIECE */
#ifdef ZENO_I2C_PIECE
/* ------------------------------------------------------------- I2C buses
 *
 * `i2c(0, 100 kHz)`, `bus.write(address, bytes)`, `bus.read(address,
 * count)`, `bus.write_read(address, bytes, count)` and
 * `bus.answers(address)`, over the two functions of the board layer for
 * a bus (see "The board" and docs/i2c.md, decision 81). A bus is its
 * number. A device that does not answer is `false` or `none`, never an
 * error: a loose wire is an ordinary day for firmware. Only a program
 * that opens a bus keeps this part. */

#ifndef ZENO_I2C_BUSES
#error "this program uses an I2C bus, and the board's header does not say how many it has: #define ZENO_I2C_BUSES and write zeno_board_i2c_open and zeno_board_i2c_transfer (docs/i2c.md)"
#define ZENO_I2C_BUSES 1 /* the one error, and none after it */
#define zeno_board_i2c_open(bus, hertz) ((void)(bus), (void)(hertz))
#define zeno_board_i2c_transfer(bus, address, send, sent, read, count) \
    ((void)(bus), (void)(address), (void)(send), (void)(sent), (void)(read), (void)(count), false)
#endif /* ZENO_I2C_BUSES */

/* A bus value holds its number, in bits 0 to 7, and the speed it was set
 * to, in thousandths of a hertz from bit 8 (decision 84.2). What the bus
 * was last opened as is kept, and a call through a value that says
 * otherwise opens it again first. */
static int64_t zeno_i2c_now[ZENO_I2C_BUSES];
static bool zeno_i2c_opened[ZENO_I2C_BUSES];

static int64_t zeno_i2c_value(int64_t bus, double hertz) {
    double milli = hertz * 1000.0 + 0.5;
    int64_t most = INT64_C(36028797018963967); /* 2^55 - 1: the rest of the 64 bits */
    int64_t speed = milli >= (double)most ? most : (int64_t)milli;
    return bus | (speed << 8);
}

/* The speed a bus value holds, in hertz. */
static double zeno_i2c_hertz(int64_t value) {
    return (double)(value >> 8) / 1000.0;
}

#ifndef ZENO_BOARD
/* "100 kHz": a speed of the simulated board's lines, from thousandths of
 * a hertz, with no more digits than it has. */
static void zeno_i2c_speed(int64_t milli) {
    int64_t scale = milli >= INT64_C(1000000000) ? INT64_C(1000000000) : milli >= INT64_C(1000000) ? INT64_C(1000000) : 1000;
    int digits = scale == 1000 ? 3 : scale == INT64_C(1000000) ? 6 : 9;
    const char *unit = scale == 1000 ? "Hz" : scale == INT64_C(1000000) ? "kHz" : "MHz";
    int64_t whole = milli / scale, part = milli % scale;
    if (part == 0) {
        printf("%lld %s", (long long)whole, unit);
        return;
    }
    while (part % 10 == 0) {
        part /= 10;
        digits--;
    }
    printf("%lld.%0*lld %s", (long long)whole, digits, (long long)part, unit);
}
#endif

/* Opens the bus as `value` says, if it was last opened otherwise. */
static void zeno_i2c_use(int64_t value) {
    int bus = (int)(value & 255);
    if (zeno_i2c_opened[bus] && zeno_i2c_now[bus] == value) return;
    bool again = zeno_i2c_opened[bus];
    zeno_i2c_now[bus] = value;
    zeno_i2c_opened[bus] = true;
    zeno_board_i2c_open(bus, zeno_i2c_hertz(value));
#if !defined(ZENO_BOARD) && !defined(ZENO_BENCH)
    if (again) {
        printf("i2c %d: now ", bus);
        zeno_i2c_speed(value >> 8);
        printf("\n");
    }
#endif
    (void)again;
}

/* An address is seven bits, as a data sheet gives it. */
static void zeno_i2c_address(int64_t address, int line, int col) {
#ifndef ZENO_MINIMAL
    if (address < 0 || address > 127) {
        zeno_fail("ValueError",
                  zeno_join(2, "an I2C address is 0 to 127, seven bits as a data sheet gives it, and this one is ",
                            zeno_str_int(address)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    (void)address;
    (void)line;
    (void)col;
}

/* How many bytes a transfer reads. */
static void zeno_i2c_count(int64_t count, int line, int col) {
#ifndef ZENO_MINIMAL
    if (count < 0 || count > 65535) {
        zeno_fail("IndexError",
                  zeno_join(2, "a count of bytes read on an I2C bus is 0 to 65535, and this one is ", zeno_str_int(count)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    (void)count;
    (void)line;
    (void)col;
}

static int64_t zeno_i2c(int64_t bus, double hertz, int line, int col) {
#ifndef ZENO_MINIMAL
    if (bus < 0 || bus >= ZENO_I2C_BUSES) {
        zeno_fail("ValueError",
                  zeno_join(4, "this board has no I2C bus ", zeno_str_int(bus), ". Its buses are 0 to ",
                            zeno_str_int(ZENO_I2C_BUSES - 1)),
                  line, col);
    }
    if (!(hertz > 0.0)) zeno_fail("ValueError", "the speed of an I2C bus must be above 0 Hz", line, col);
#endif /* ZENO_MINIMAL */
    (void)line;
    (void)col;
    int64_t value = zeno_i2c_value(bus, hertz);
    /* Opening a bus is never a line of its own. */
    zeno_i2c_opened[bus] = false;
    zeno_i2c_use(value);
    return value;
}

#ifndef ZENO_BOARD
/* The simulated board's line for a call: what was sent, what was asked,
 * and what came back, or that nobody answered. None with a bench. */
static void zeno_i2c_show(int64_t bus, int64_t address, bool writes, const uint8_t *sent, int64_t count_sent,
                          bool reads, const uint8_t *got, int64_t count_got, bool answered) {
#ifdef ZENO_BENCH
    return;
#endif /* ZENO_BENCH */
    printf("i2c %ld", (long)bus);
    if (writes) {
        printf(" to 0x%02lx", (unsigned long)address);
        if (count_sent > 0) printf(":");
        for (int64_t i = 0; i < count_sent; i++) printf(" %02x", sent[i]);
    }
    if (reads) printf("%s from 0x%02lx", writes ? ", then" : "", (unsigned long)address);
    if (!writes && !reads) printf(" at 0x%02lx", (unsigned long)address);
    if (!answered) {
        printf(", no answer");
    } else if (reads) {
        printf(":");
        for (int64_t i = 0; i < count_got; i++) printf(" %02x", got[i]);
    }
    printf("\n");
}
#endif

/* Sends, then reads into a new list[u8], or NULL for no answer. */
static zeno_list *zeno_i2c_transfer(int64_t bus, int64_t address, bool writes, zeno_list *bytes, bool reads,
                                    int64_t count, bool *answered, int line, int col) {
    zeno_i2c_address(address, line, col);
    if (reads) zeno_i2c_count(count, line, col);
    const uint8_t *send = writes ? ZENO_BYTES(bytes) : NULL;
    size_t sent = writes ? (size_t)bytes->len : 0;
    zeno_list *got = reads ? zeno_bytes_new(count) : NULL;
    zeno_i2c_use(bus);
    bus &= 255;
    *answered = zeno_board_i2c_transfer((int)bus, (int)address, send, sent, reads ? ZENO_BYTES(got) : NULL,
                                        reads ? (size_t)count : 0);
#ifndef ZENO_BOARD
    zeno_i2c_show(bus, address, writes, send, (int64_t)sent, reads, reads ? ZENO_BYTES(got) : NULL, count, *answered);
#endif
    if (!reads) return NULL;
    if (!*answered) {
        zeno_list_drop(got);
        return NULL;
    }
    got->len = count;
    return got;
}

static bool zeno_i2c_write(int64_t bus, int64_t address, zeno_list *bytes, int line, int col) {
    bool answered;
    zeno_i2c_transfer(bus, address, true, bytes, false, 0, &answered, line, col);
    return answered;
}

static zeno_list *zeno_i2c_read(int64_t bus, int64_t address, int64_t count, int line, int col) {
    bool answered;
    return zeno_i2c_transfer(bus, address, false, NULL, true, count, &answered, line, col);
}

static zeno_list *zeno_i2c_write_read(int64_t bus, int64_t address, zeno_list *bytes, int64_t count, int line,
                                      int col) {
    bool answered;
    return zeno_i2c_transfer(bus, address, true, bytes, true, count, &answered, line, col);
}

static bool zeno_i2c_answers(int64_t bus, int64_t address, int line, int col) {
    bool answered;
    zeno_i2c_transfer(bus, address, false, NULL, false, 0, &answered, line, col);
    return answered;
}

/* A bus as `print` shows it. */
static const char *zeno_str_i2c(int64_t bus) {
    return zeno_join(3, "I2C(", zeno_str_int(bus & 255), ")");
}

/* For library/bench.zeno, whose bus is the bench's (81.3): the checks a
 * bus makes, in the same words, and a mistake of the test's. */
static void zeno_bench_i2c_check(int64_t address, int64_t count, int line, int col) {
    zeno_i2c_address(address, line, col);
    zeno_i2c_count(count, line, col);
}

static void zeno_bench_i2c_wrong(int64_t which, int64_t bus, int64_t address, int64_t given, int64_t asked, int line,
                                 int col) {
#ifndef ZENO_MINIMAL
    static const char hex[] = "0123456789abcdef";
    char at[5] = {'0', 'x', hex[(address >> 4) & 15], hex[address & 15], 0};
    const char *device = zeno_join(4, "the bench's device at ", at, " on I2C bus ", zeno_str_int(bus));
    const char *words;
    if (which == 0) {
        words = zeno_join(6, device, " gave ", zeno_str_int(given), given == 1 ? " byte, and " : " bytes, and ",
                          zeno_str_int(asked), asked == 1 ? " was asked for" : " were asked for");
    } else if (which == 1) {
        words = zeno_join(2, device, " is a function of the test, and has no registers to read");
    } else if (which == 2) {
        words = zeno_join(4, "there is no device of the bench at ", at, " on I2C bus ", zeno_str_int(bus));
    } else {
        words = zeno_join(2, device, " must hold at least one byte");
    }
    zeno_fail("ValueError", words, line, col);
#endif /* ZENO_MINIMAL */
    (void)which;
    (void)bus;
    (void)address;
    (void)given;
    (void)asked;
    (void)line;
    (void)col;
}


#endif /* ZENO_I2C_PIECE */
#ifdef ZENO_SPI_PIECE
/* ------------------------------------------------------------- SPI buses
 *
 * `spi(0, 400 kHz)` (the checker has put the mode third), `bus.transfer(
 * bytes)`, `bus.write(bytes)` and `bus.read(count)`, over the two
 * functions of the board layer for a bus (see "The board" and
 * docs/spi.md, decision 82). A bus is its number. SPI has no answer: a
 * bus with nothing on it gives back what the line holds. The select line
 * is a pin of the program. Only a program that opens a bus keeps this
 * part. */

#ifndef ZENO_SPI_BUSES
#error "this program uses an SPI bus, and the board's header does not say how many it has: #define ZENO_SPI_BUSES and write zeno_board_spi_open and zeno_board_spi_transfer (docs/spi.md)"
#define ZENO_SPI_BUSES 1 /* the one error, and none after it */
#define zeno_board_spi_open(bus, hertz, mode) ((void)(bus), (void)(hertz), (void)(mode))
#define zeno_board_spi_transfer(bus, send, back, count) ((void)(bus), (void)(send), (void)(back), (void)(count))
#endif /* ZENO_SPI_BUSES */

/* A bus value holds its number, in bits 0 to 7, its mode, in bits 8 and
 * 9, and the speed it was set to, in thousandths of a hertz from bit 10
 * (decision 84.2). What the bus was last opened as is kept, and a call
 * through a value that says otherwise opens it again first: a card and
 * a display on one bus each keep their own speed and mode. */
static int64_t zeno_spi_now[ZENO_SPI_BUSES];
static bool zeno_spi_opened[ZENO_SPI_BUSES];

static int64_t zeno_spi_value(int64_t bus, double hertz, int64_t mode) {
    double milli = hertz * 1000.0 + 0.5;
    int64_t most = INT64_C(9007199254740991); /* 2^53 - 1: the rest of the 64 bits */
    int64_t speed = milli >= (double)most ? most : (int64_t)milli;
    return bus | (mode << 8) | (speed << 10);
}

/* The speed a bus value holds, in hertz. */
static double zeno_spi_hertz(int64_t value) {
    return (double)(value >> 10) / 1000.0;
}

#ifndef ZENO_BOARD
/* "1 MHz": a speed of the simulated board's lines, from thousandths of a
 * hertz, with no more digits than it has. */
static void zeno_spi_speed(int64_t milli) {
    int64_t scale = milli >= INT64_C(1000000000) ? INT64_C(1000000000) : milli >= INT64_C(1000000) ? INT64_C(1000000) : 1000;
    int digits = scale == 1000 ? 3 : scale == INT64_C(1000000) ? 6 : 9;
    const char *unit = scale == 1000 ? "Hz" : scale == INT64_C(1000000) ? "kHz" : "MHz";
    int64_t whole = milli / scale, part = milli % scale;
    if (part == 0) {
        printf("%lld %s", (long long)whole, unit);
        return;
    }
    while (part % 10 == 0) {
        part /= 10;
        digits--;
    }
    printf("%lld.%0*lld %s", (long long)whole, digits, (long long)part, unit);
}
#endif

/* Opens the bus as `value` says, if it was last opened otherwise. */
static void zeno_spi_use(int64_t value) {
    int bus = (int)(value & 255);
    if (zeno_spi_opened[bus] && zeno_spi_now[bus] == value) return;
    bool again = zeno_spi_opened[bus];
    zeno_spi_now[bus] = value;
    zeno_spi_opened[bus] = true;
    zeno_board_spi_open(bus, zeno_spi_hertz(value), (int)((value >> 8) & 3));
#if !defined(ZENO_BOARD) && !defined(ZENO_BENCH)
    if (again) {
        printf("spi %d: now ", bus);
        zeno_spi_speed(value >> 10);
        printf(", mode %d\n", (int)((value >> 8) & 3));
    }
#endif
    (void)again;
}

/* How many bytes `read` sends and reads. */
static void zeno_spi_count(int64_t count, int line, int col) {
#ifndef ZENO_MINIMAL
    if (count < 0 || count > 65535) {
        zeno_fail("IndexError",
                  zeno_join(2, "a count of bytes read on an SPI bus is 0 to 65535, and this one is ", zeno_str_int(count)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    (void)count;
    (void)line;
    (void)col;
}

static int64_t zeno_spi(int64_t bus, double hertz, int64_t mode, int line, int col) {
#ifndef ZENO_MINIMAL
    if (bus < 0 || bus >= ZENO_SPI_BUSES) {
        zeno_fail("ValueError",
                  zeno_join(4, "this board has no SPI bus ", zeno_str_int(bus), ". Its buses are 0 to ",
                            zeno_str_int(ZENO_SPI_BUSES - 1)),
                  line, col);
    }
    if (!(hertz > 0.0)) zeno_fail("ValueError", "the speed of an SPI bus must be above 0 Hz", line, col);
    if (mode < 0 || mode > 3) {
        zeno_fail("ValueError",
                  zeno_join(2, "the mode of an SPI bus is 0, 1, 2 or 3, as data sheets number them, and this one is ",
                            zeno_str_int(mode)),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    (void)line;
    (void)col;
    int64_t value = zeno_spi_value(bus, hertz, mode);
    /* Opening a bus is never a line of its own. */
    zeno_spi_opened[bus] = false;
    zeno_spi_use(value);
    return value;
}

#ifndef ZENO_BOARD
/* Up to 16 bytes, then how many more; " nothing" for none. */
static void zeno_spi_bytes(const uint8_t *bytes, int64_t count) {
    if (count == 0) printf(" nothing");
    for (int64_t i = 0; i < count && i < 16; i++) printf(" %02x", bytes[i]);
    if (count > 16) printf(" and %ld more", (long)(count - 16));
}

/* The simulated board's line for a call: the bytes sent, then those that
 * came back, if the call keeps them. None with a bench. */
static void zeno_spi_show(int64_t bus, const uint8_t *sent, int64_t count, bool read, bool keeps, const uint8_t *back) {
#ifdef ZENO_BENCH
    return;
#endif /* ZENO_BENCH */
    printf("spi %ld:", (long)bus);
    /* A read of nothing is shown as a transfer of nothing. */
    if (read && count > 0) {
        printf(" %ld %s of ff", (long)count, count == 1 ? "byte" : "bytes");
    } else {
        zeno_spi_bytes(sent, count);
    }
    if (keeps) {
        printf(", back");
        zeno_spi_bytes(back, count);
    }
    printf("\n");
}
#endif

/* Sends the bytes (255 for each when `bytes` is NULL), and gives what
 * came back as a new list[u8] when it is kept, NULL when not. */
static zeno_list *zeno_spi_exchange(int64_t bus, zeno_list *bytes, int64_t count, bool keeps) {
    zeno_spi_use(bus);
    bus &= 255;
    const uint8_t *send = bytes != NULL ? ZENO_BYTES(bytes) : NULL;
    zeno_list *back = keeps ? zeno_bytes_new(count) : NULL;
    /* Nothing to send is not asked of the board. */
    if (count > 0) zeno_board_spi_transfer((int)bus, send, keeps ? ZENO_BYTES(back) : NULL, (size_t)count);
    if (keeps) back->len = count;
#ifndef ZENO_BOARD
    zeno_spi_show(bus, send, count, bytes == NULL, keeps, keeps ? ZENO_BYTES(back) : NULL);
#endif
    return back;
}

static zeno_list *zeno_spi_transfer(int64_t bus, zeno_list *bytes, bool keeps, int line, int col) {
    (void)line;
    (void)col;
    return zeno_spi_exchange(bus, bytes, bytes->len, keeps);
}

static zeno_list *zeno_spi_read(int64_t bus, int64_t count, int line, int col) {
    zeno_spi_count(count, line, col);
    return zeno_spi_exchange(bus, NULL, count, true);
}

/* A bus as `print` shows it. */
static const char *zeno_str_spi(int64_t bus) {
    return zeno_join(3, "SPI(", zeno_str_int(bus & 255), ")");
}

/* For library/bench.zeno, whose bus is the bench's (82.3): the check of a
 * count, in the same words, and a mistake of the test's. */
static void zeno_bench_spi_check(int64_t count, int line, int col) {
    zeno_spi_count(count, line, col);
}

static void zeno_bench_spi_wrong(int64_t which, int64_t bus, int64_t pin, int64_t given, int64_t asked, int line,
                                 int col) {
#ifndef ZENO_MINIMAL
    const char *words;
    if (which == 0) {
        words = zeno_join(9, "the bench's device on pin ", zeno_str_int(pin), " of SPI bus ", zeno_str_int(bus), " gave ",
                          zeno_str_int(given), given == 1 ? " byte back, and " : " bytes back, and ", zeno_str_int(asked),
                          asked == 1 ? " was sent" : " were sent");
    } else {
        words = zeno_join(7, "the bench's devices on pins ", zeno_str_int(pin), " and ", zeno_str_int(given),
                          " of SPI bus ", zeno_str_int(bus), " are both selected: on a board that is two chips driving one wire");
    }
    zeno_fail("ValueError", words, line, col);
#endif /* ZENO_MINIMAL */
    (void)which;
    (void)bus;
    (void)pin;
    (void)given;
    (void)asked;
    (void)line;
    (void)col;
}


#endif /* ZENO_SPI_PIECE */
#ifdef ZENO_BENCH_SERIAL
/* For library/bench.zeno, whose end of a serial port is the bench's
 * (86.2): a write to the port from inside the function that answers it,
 * and a read with nothing to read. */
static void zeno_bench_serial_wrong(int64_t which, int64_t port, int line, int col) {
#ifndef ZENO_MINIMAL
    const char *words;
    if (which == 0) {
        words = zeno_join(3, "a write to serial port ", zeno_str_int(port),
                          " from inside the function that answers it: give the bytes back from the function, or send them "
                          "with `bench.serial_receive`");
    } else {
        words = zeno_join(3, "read_byte() on serial port ", zeno_str_int(port),
                          " would wait for ever: the bench has no byte for it. Ask `has_byte()` first, or send bytes with "
                          "`bench.serial_receive`");
    }
    zeno_fail("ValueError", words, line, col);
#endif /* ZENO_MINIMAL */
    (void)which;
    (void)port;
    (void)line;
    (void)col;
}
#endif /* ZENO_BENCH_SERIAL */
/* ------------------------------------------------------------- Analog pins
 *
 * `analog_pin(0)`, `sensor.voltage()`, `sensor.count()` and
 * `sensor.max_count`, over the two functions of the board layer for the
 * converter (see "The board"). Only a program that reads a voltage keeps
 * this part. */

#ifdef ZENO_ANALOG_PINS
/* The pin with that number, made one the converter reads. */
static int64_t zeno_analog_pin(int64_t number, int line, int col) {
    int64_t pin = zeno_pin(number, line, col);
#ifndef ZENO_MINIMAL
    if (!zeno_board_analog((int)pin)) {
        zeno_fail("ValueError", zeno_join(3, "pin ", zeno_str_int(pin), " of this board cannot read a voltage"), line, col);
    }
#else /* ZENO_MINIMAL */
    zeno_board_analog((int)pin);
#endif /* ZENO_MINIMAL */
    return pin;
}

/* The count that stands for the whole reference voltage. */
static int64_t zeno_analog_max(void) {
    return ((int64_t)1 << ZENO_ANALOG_BITS) - 1;
}

static int64_t zeno_analog_count(int64_t pin) {
    return zeno_board_analog_read((int)pin);
}

/* The count's share of the largest count, times the reference, in that
 * order, as `zeno run` works it out. */
static double zeno_analog_voltage(int64_t pin) {
    return (double)zeno_analog_count(pin) / (double)zeno_analog_max() * ZENO_ANALOG_REFERENCE;
}
#endif /* ZENO_ANALOG_PINS */

/* ---------------------------------------------------------------- PWM pins
 *
 * `pwm_pin(9, 1 kHz)`, `lamp.duty(0.25)` and `servo.pulse(1500 us)`,
 * over the one function of the board layer for PWM (see "The board").
 * Only a program with a PWM pin keeps this part. */

#ifdef ZENO_PWM_PINS
/* The frequency each PWM pin was made with, in hertz. */
static double zeno_pwm_hertz[ZENO_PINS];

/* The pin with that number, making a signal of that frequency that is
 * off all the time, until the program says otherwise. */
static int64_t zeno_pwm_pin(int64_t number, double hertz, int line, int col) {
    int64_t pin = zeno_pin(number, line, col);
#ifndef ZENO_MINIMAL
    if (!(hertz > 0.0)) {
        zeno_fail("ValueError", "the frequency of a PWM signal must be above 0 Hz", line, col);
    }
    if (!zeno_board_pwm((int)pin, hertz, 0.0)) {
        zeno_fail("ValueError", zeno_join(3, "pin ", zeno_str_int(pin), " of this board cannot make a PWM signal"), line, col);
    }
#else /* ZENO_MINIMAL */
    zeno_board_pwm((int)pin, hertz, 0.0);
#endif /* ZENO_MINIMAL */
    zeno_pwm_hertz[pin] = hertz;
    return pin;
}

/* `lamp.duty(0.25)`: on for that share of the time. */
static void zeno_pwm_duty(int64_t pin, double share, int line, int col) {
#ifndef ZENO_MINIMAL
    if (!(share >= 0.0 && share <= 1.0)) {
        zeno_fail("ValueError",
                  zeno_join(3, "a duty is from 0.0 to 1.0, and this is ", zeno_str_float(share),
                            ". For a quarter of the time on, write 0.25"),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    zeno_board_pwm((int)pin, zeno_pwm_hertz[pin], share);
}

/* `servo.pulse(1500 us)`: on for that long in each period. The compiler
 * has already turned the time into seconds. A pulse of one whole period,
 * give or take the last digit of the sum, is all the time on. */
static void zeno_pwm_pulse(int64_t pin, double seconds, int line, int col) {
    double hertz = zeno_pwm_hertz[pin];
    double share = seconds * hertz;
    if (share > 1.0 && share <= 1.0 + 1e-9) share = 1.0;
#ifndef ZENO_MINIMAL
    if (!(share >= 0.0 && share <= 1.0)) {
        zeno_fail("ValueError",
                  zeno_join(4, "a pulse lasts from no time to one whole period, which is ", zeno_str_quantity(1.0 / hertz, "s"),
                            " at this frequency, and this is ", zeno_str_quantity(seconds, "s")),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    zeno_board_pwm((int)pin, hertz, share);
}
#endif /* ZENO_PWM_PINS */
#ifdef ZENO_BENCH

/* ------------------------------------------------------------------ Bench
 *
 * The built-ins under `board` and `time` that library/bench.zeno is made
 * of (decision 78); nothing else can call them. Each raises a ValueError
 * for what it cannot take, as `pin()` and `serial` do. Only a program
 * that imports `bench` has them, and only on a computer: a build for a
 * board refuses the import. */

static void zeno_bench_start(void) {
    zeno_bench_micros = 0;
}

static void zeno_bench_voltage(int64_t pin, double volts, int line, int col) {
    pin = zeno_pin(pin, line, col);
    if (!(volts >= 0.0 && volts <= 3.3)) {
        zeno_fail("ValueError",
                  zeno_join(2, "the converter of the simulated board reads 0 V to 3.3 V, and was given ",
                            zeno_str_quantity(volts, "V")),
                  line, col);
    }
    zeno_bench_counts[pin] = (int)(volts / 3.3 * 4095.0 + 0.5) + 1;
}

/* The outside holds the pin at that level. An interrupt that watches it
 * counts the edge, as when the program drives it. */
static void zeno_bench_hold(int64_t pin, bool level, int line, int col) {
    pin = zeno_pin(pin, line, col);
    if (zeno_levels[pin] == level) return;
    zeno_levels[pin] = level;
#ifdef ZENO_INTERRUPTS
    if (zeno_watched[pin] & (level ? 1 : 2)) zeno_edges[pin]++;
#endif /* ZENO_INTERRUPTS */
#ifdef ZENO_ENCODER_PIECE
    zeno_encoders_see((int)pin);
#endif /* ZENO_ENCODER_PIECE */
}

static bool zeno_bench_level(int64_t pin, int line, int col) {
    return zeno_levels[zeno_pin(pin, line, col)];
}

/* The pin, which must be a PWM pin. */
static int64_t zeno_bench_pwm_pin(int64_t pin, int line, int col) {
    pin = zeno_pin(pin, line, col);
    bool pwm = false;
#ifdef ZENO_PWM_PINS
    pwm = zeno_pwm_rates[pin] > 0.0;
#endif /* ZENO_PWM_PINS */
    if (!pwm) {
        zeno_fail("ValueError",
                  zeno_join(5, "pin ", zeno_str_int(pin), " is not a PWM pin: make it one with `pwm_pin(", zeno_str_int(pin),
                            ", ...)` first"),
                  line, col);
    }
    return pin;
}

/* What its PWM signal was last set to, as a share of the time. */
static double zeno_bench_duty(int64_t pin, int line, int col) {
    pin = zeno_bench_pwm_pin(pin, line, col);
#ifdef ZENO_PWM_PINS
    return zeno_pwm_duties[pin];
#endif /* ZENO_PWM_PINS */
    return 0.0;
}

/* Its frequency, in hertz. */
static double zeno_bench_hertz(int64_t pin, int line, int col) {
    pin = zeno_bench_pwm_pin(pin, line, col);
#ifdef ZENO_PWM_PINS
    return zeno_pwm_rates[pin];
#endif /* ZENO_PWM_PINS */
    return 0.0;
}

static void zeno_bench_reset(void) {
    for (int pin = 0; pin < ZENO_PINS; pin++) zeno_bench_counts[pin] = 0;
#ifdef ZENO_INPUT_PINS
    /* A level the bench held on a pulled input goes back to its pull
     * (audit boards-8). */
    for (int pin = 0; pin < ZENO_PINS; pin++) {
        if (zeno_pulls[pin] == 1) zeno_levels[pin] = true;
        if (zeno_pulls[pin] == 2) zeno_levels[pin] = false;
    }
#endif /* ZENO_INPUT_PINS */
}

/* `bench.advance(1 ms)`, the time in milliseconds. */
static void zeno_bench_advance_ms(double ms, int line, int col) {
    if (!(ms >= 0.0)) {
        zeno_fail("ValueError", zeno_join(2, "the clock only goes forward, and was asked to move by ", zeno_str_quantity(ms, "ms")),
                  line, col);
    }
    zeno_bench_advance(zeno_bench_whole(ms / 1000.0));
}
#endif /* ZENO_BENCH */
#ifdef ZENO_BENCH_RISES
/* How many times the program drove the pin from low to high (82.3). */
static int64_t zeno_bench_rises(int64_t pin, int line, int col) {
    return zeno_bench_rises_of[zeno_pin(pin, line, col)];
}
#endif /* ZENO_BENCH_RISES */

/* ----------------------------------------------------------------- Tickers
 *
 * `ticker(10 ms)`, `beat.wait()`, `beat.ticks()` and `beat.restart()`.
 * They are kept on the board's clock and its sleep, so they ask the
 * board layer for nothing beyond its first four functions. Only a
 * program with a ticker keeps this part. */

#ifdef ZENO_TICKING
/* How many tickers a program can make. A board header may say another
 * number. Each costs two doubles, or a double and two whole numbers on
 * a board whose clock is whole. */
#ifndef ZENO_TICKERS
#define ZENO_TICKERS 16
#endif

#ifdef ZENO_BOARD_MICROS
/* A board whose clock is whole (decision 95.2): each ticker is kept in
 * whole microseconds of that clock, its period to the nearest one, so a
 * wait, `ticks()` and `restart()` do no arithmetic on doubles. The
 * period as the program wrote it is kept for `beat.period`. */
static double zeno_ticker_periods[ZENO_TICKERS];
static uint64_t zeno_ticker_every[ZENO_TICKERS];
static uint64_t zeno_ticker_due[ZENO_TICKERS];
#else
/* For each ticker, its period and when its next tick is due, both in
 * milliseconds of the board's clock. */
static double zeno_ticker_periods[ZENO_TICKERS];
static double zeno_ticker_due[ZENO_TICKERS];
#endif /* ZENO_BOARD_MICROS */
static int zeno_tickers_made = 0;

/* A new ticker, whose first tick is one period from now. The compiler
 * has already turned the period into milliseconds. */
static int64_t zeno_ticker(double period, int line, int col) {
#ifndef ZENO_MINIMAL
    if (!(period > 0.0)) {
        zeno_fail("ValueError", "the period of a ticker must be above 0 s", line, col);
    }
    if (zeno_tickers_made == ZENO_TICKERS) {
        zeno_fail("ValueError",
                  zeno_join(3, "this board keeps ", zeno_str_int(ZENO_TICKERS),
                            " tickers, and this would be one more. Make each ticker once, outside any loop"),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    int64_t ticker = zeno_tickers_made++;
    zeno_ticker_periods[ticker] = period;
#ifdef ZENO_BOARD_MICROS
    /* The nearest whole microsecond, a half going up, and at least one;
     * a period of 2^62 microseconds or more is held there and never
     * ticks. Cut first, then the part left is looked at: adding a half
     * before the cut would round a large odd number up. Below one
     * microsecond nothing is cut: a minimal build lets a period below
     * zero come here, and C does not say what a cut of one gives. */
    double us = period * 1000.0;
    uint64_t every = 4611686018427387904u;
    if (us < 1.0) {
        every = 1;
    } else if (us < 4611686018427387904.0) {
        every = (uint64_t)us;
        if (us - (double)every >= 0.5) every++;
    }
    zeno_ticker_every[ticker] = every;
    zeno_ticker_due[ticker] = zeno_board_micros() + every;
#else
    zeno_ticker_due[ticker] = zeno_board_now() + period;
#endif /* ZENO_BOARD_MICROS */
    return ticker;
}

/* `beat.ticks()`: the ticks that have come and were not yet taken. They
 * are taken: the next tick due is the first one after now. */
static int64_t zeno_ticker_ticks(int64_t ticker) {
#ifdef ZENO_BOARD_MICROS
    uint64_t now = zeno_board_micros();
    uint64_t due = zeno_ticker_due[ticker];
    if (now < due) return 0;
    uint64_t every = zeno_ticker_every[ticker];
    uint64_t late = now - due;
    uint64_t ticks = late < every ? 1u : late / every + 1u;
    zeno_ticker_due[ticker] = due + ticks * every;
    return (int64_t)ticks;
#else
    double now = zeno_board_now();
    double due = zeno_ticker_due[ticker];
    if (now < due) return 0;
    double period = zeno_ticker_periods[ticker];
    double ticks = floor((now - due) / period) + 1.0;
    zeno_ticker_due[ticker] = due + ticks * period;
    return (int64_t)ticks;
#endif /* ZENO_BOARD_MICROS */
}

/* `beat.wait()`: sleep until the next tick, then take what has come. A
 * sleep may end a little early, so the clock is asked again. */
static int64_t zeno_ticker_wait(int64_t ticker) {
#ifdef ZENO_BOARD_MICROS
    for (;;) {
        uint64_t now = zeno_board_micros();
        uint64_t due = zeno_ticker_due[ticker];
        if (now >= due) break;
        zeno_board_sleep_micros(due - now);
    }
#else
    for (;;) {
        double left = zeno_ticker_due[ticker] - zeno_board_now();
        if (!(left > 0.0)) break;
        /* A computer's sleep can end half a millisecond late, as macOS's
         * does, which is more than the whole period of a fine ticker:
         * examples/loop took 0.6 ms a pass of 0.1 ms there, and ran past
         * the 20 s of tools/minimal.py. The last millisecond is waited
         * out by asking the clock. A board of its own may move its clock
         * only when it sleeps, so it sleeps all that is left. */
#ifdef ZENO_BOARD
        zeno_sleep(left / 1000.0);
#else
        if (left > 1.0) zeno_sleep((left - 1.0) / 1000.0);
#endif /* ZENO_BOARD */
    }
#endif /* ZENO_BOARD_MICROS */
    return zeno_ticker_ticks(ticker);
}

/* `beat.restart()`: the next tick is one period from now. */
static void zeno_ticker_restart(int64_t ticker) {
#ifdef ZENO_BOARD_MICROS
    zeno_ticker_due[ticker] = zeno_board_micros() + zeno_ticker_every[ticker];
#else
    zeno_ticker_due[ticker] = zeno_board_now() + zeno_ticker_periods[ticker];
#endif /* ZENO_BOARD_MICROS */
}

/* `beat.period`, in milliseconds. */
static double zeno_ticker_period(int64_t ticker) {
    return zeno_ticker_periods[ticker];
}

/* A ticker as `print` shows it: `Ticker(10 ms)`. */
static const char *zeno_ticker_str(int64_t ticker) {
    return zeno_join(3, "Ticker(", zeno_str_quantity(zeno_ticker_periods[ticker], "ms"), ")");
}
#endif /* ZENO_TICKING */

/* A PWM pin as `print` shows it. */
static const char *zeno_str_pwm_pin(int64_t pin) {
    return zeno_join(3, "PwmPin(", zeno_str_int(pin), ")");
}

/* An analog pin as `print` shows it. */
static const char *zeno_str_analog_pin(int64_t pin) {
    return zeno_join(3, "AnalogPin(", zeno_str_int(pin), ")");
}

/* A serial port as `print` shows it. */
static const char *zeno_str_serial(int64_t port) {
    return zeno_join(3, "Serial(", zeno_str_int(port), ")");
}

/* ------------------------------------------------------- Text into numbers */

/* The blank characters that `strip`, `split`, `int` and `float` skip. */
static bool zeno_is_blank(char c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\f';
}

/* `text` without the blanks at either end. */
static const char *zeno_strip(const char *text) {
    while (zeno_is_blank(*text)) text++;
    size_t length = strlen(text);
    while (length > 0 && zeno_is_blank(text[length - 1])) length--;
    return zeno_copy(text, length);
}

/* Read a whole number out of text. Blanks around the number and `_`
 * inside it are allowed, as in `1_000`. Gives `false` for anything else. */
static bool zeno_read_int(const char *text, int64_t *result) {
    const char *stripped = zeno_strip(text);
    /* Take every `_` out first, then read what is left. */
    char *digits = zeno_alloc_text(strlen(stripped) + 1);
    char *end = digits;
    for (const char *p = stripped; *p != '\0'; p++) {
        if (*p != '_') *end++ = *p;
    }
    *end = '\0';

    const char *p = digits;
    bool negative = *p == '-';
    if (*p == '-' || *p == '+') p++;
    bool good = *p != '\0';
    int64_t n = 0;
    for (; *p != '\0' && good; p++) {
        int digit = *p - '0';
        /* Build the number as a negative when it is one, because the
         * smallest int has no positive twin to pass through. */
        good = *p >= '0' && *p <= '9' && !zeno_mul_overflows(n, 10, &n)
               && !(negative ? zeno_sub_overflows(n, digit, &n) : zeno_add_overflows(n, digit, &n));
    }
    *result = n;
    return good;
}

/* The float nearest to n * 10^tens, for an n above zero. `more` says
 * that the number is a little over that: digits that were not all 0
 * were left off the end of n. A number exactly between two floats goes
 * to the one whose mantissa is even. Both n and what it is divided by
 * can take ZENO_READ_WORDS words. */
static double zeno_big_float(uint32_t *n, int nn, int tens, bool more) {
    uint32_t m[ZENO_READ_WORDS];
    int mn = zeno_big_set(m, 1);
    if (tens >= 0) {
        nn = zeno_big_times_ten_to(n, nn, tens);
    } else {
        mn = zeno_big_times_ten_to(m, mn, -tens);
    }
    /* The number is n / m. One of the two is doubled until n has 63
     * bits more than m, so that n / m has 63 or 64 bits before its
     * point: more than the 53 a float keeps, and the bit after them. */
    int shift = zeno_big_bits(m, mn) + 63 - zeno_big_bits(n, nn);
    if (shift >= 0) {
        nn = zeno_big_shift(n, nn, shift);
    } else {
        mn = zeno_big_shift(m, mn, -shift);
    }
    /* A long division, one bit at a time. */
    uint64_t q = 0;
    mn = zeno_big_shift(m, mn, 63);
    for (int i = 63; i >= 0; i--) {
        if (zeno_big_compare(n, nn, m, mn) >= 0) {
            nn = zeno_big_subtract(n, nn, m, mn);
            q |= UINT64_C(1) << i;
        }
        mn = zeno_big_halve(m, mn);
    }
    more = more || nn != 0;

    /* The number is from 2^exponent to twice that. A float keeps 53
     * bits of it, and fewer where floats are at their smallest and lie
     * 2^-1074 apart. */
    int top = (q >> 63) != 0 ? 64 : 63;
    int exponent = top - 1 - shift;
    if (exponent > 1023) return INFINITY;
    int keep = exponent >= -1022 ? 53 : exponent + 1075;
    if (keep < 0) return 0.0;
    int drop = top - keep;
    uint64_t mantissa = drop == 64 ? 0 : q >> drop;
    bool half = ((q >> (drop - 1)) & 1) != 0;
    bool rest = more || (q & ((UINT64_C(1) << (drop - 1)) - 1)) != 0;
    if (half && (rest || (mantissa & 1) != 0)) mantissa++;

    /* The bits of the float. One of the smallest is its mantissa and no
     * more, also when it was rounded up to the first of the others. */
    uint64_t bits = mantissa;
    if (exponent >= -1022) {
        if (mantissa == UINT64_C(1) << 53) {
            mantissa >>= 1;
            exponent++;
        }
        if (exponent > 1023) return INFINITY;
        bits = ((uint64_t)(exponent + 1023) << 52) | (mantissa & ((UINT64_C(1) << 52) - 1));
    }
    double x;
    memcpy(&x, &bits, sizeof x);
    return x;
}

/* Where `text` goes on after the letters of `word`, in capitals or not;
 * NULL if it does not begin with them. */
static const char *zeno_after_letters(const char *text, const char *word) {
    for (; *word != '\0'; text++, word++) {
        if ((*text | 0x20) != *word) return NULL;
    }
    return text;
}

/* Read a float out of text: `2.5`, `-.5`, `1e-3`, `6.02E23`, `inf`,
 * `infinity`, `nan`, with a `+` or a `-` before any of them and blanks
 * around. Gives `false` for anything else. The float is the nearest one
 * to the number that is written, however many digits it has. */
static bool zeno_read_float(const char *text, double *result) {
    *result = 0.0;
    const char *p = text;
    while (zeno_is_blank(*p)) p++;
    bool negative = *p == '-';
    if (*p == '-' || *p == '+') p++;
    double x = 0.0;
    const char *end;
    if ((end = zeno_after_letters(p, "infinity")) != NULL || (end = zeno_after_letters(p, "inf")) != NULL) {
        x = INFINITY;
    } else if ((end = zeno_after_letters(p, "nan")) != NULL) {
        x = NAN;
    } else {
        /* The number is n * 10^tens: n is its digits from the first
         * that is not 0, as many as are kept. They wait in `nine` and
         * go into n nine at a time. */
        uint32_t n[ZENO_READ_WORDS];
        int nn = 0, kept = 0, waiting = 0;
        uint32_t nine = 0;
        int64_t tens = 0;
        bool any = false, more = false, after_point = false;
        for (;; p++) {
            if (*p == '.' && !after_point) {
                after_point = true;
                continue;
            }
            if (*p < '0' || *p > '9') break;
            any = true;
            uint32_t digit = (uint32_t)(*p - '0');
            if (kept == 0 && digit == 0) {
                if (after_point) tens--;
            } else if (kept < ZENO_READ_DIGITS) {
                nine = nine * 10 + digit;
                kept++;
                if (++waiting == 9) {
                    nn = zeno_big_plus(n, zeno_big_times(n, nn, 1000000000u), nine);
                    nine = 0;
                    waiting = 0;
                }
                if (after_point) tens--;
            } else {
                more = more || digit != 0;
                if (!after_point) tens++;
            }
        }
        if (!any) return false;
        if (waiting > 0) nn = zeno_big_plus(n, zeno_big_times_ten_to(n, nn, waiting), nine);
        if (*p == 'e' || *p == 'E') {
            p++;
            bool down = *p == '-';
            if (*p == '-' || *p == '+') p++;
            if (*p < '0' || *p > '9') return false;
            int power = 0;
            for (; *p >= '0' && *p <= '9'; p++) {
                if (power < 100000) power = power * 10 + (*p - '0');
            }
            tens += down ? -power : power;
        }
        end = p;
        /* The number is 0.ddd... * 10^point. The smallest float is
         * about 10^-323 and the largest about 10^308. */
        int64_t point = kept + tens;
        if (kept == 0 || point < -330) {
            x = 0.0;
        } else if (point > 310) {
            x = INFINITY;
        } else if (kept <= 15 && tens >= -22 && tens <= 22) {
            /* Most numbers a program reads are short: `2.5`, `1013.25`.
             * With no more than 15 digits and a power of ten no more
             * than 22, n and the power are both floats exactly, and
             * the processor's one multiplication or division gives the
             * float nearest to the answer by itself (Clinger, 1990). */
            static const double powers[] = {1e0,  1e1,  1e2,  1e3,  1e4,  1e5,  1e6,  1e7,  1e8,  1e9,  1e10, 1e11,
                                            1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22};
            double whole = (double)(int64_t)(((uint64_t)(nn > 1 ? n[1] : 0) << 32) | n[0]);
            x = tens < 0 ? whole / powers[-tens] : whole * powers[tens];
        } else {
            x = zeno_big_float(n, nn, (int)tens, more);
        }
    }
    while (zeno_is_blank(*end)) end++;
    if (*end != '\0') return false;
    *result = negative ? -x : x;
    return true;
}

/* The ValueError for text that is not a number. `what` is "an int" or
 * "a float". */
static zeno_error *zeno_not_a_number(const char *text, const char *what) {
    return zeno_error_new("ValueError", zeno_join(4, "cannot turn ", zeno_repr_str(text), " into ", what), NULL);
}

/* `int("42")` and `float("2.5")`. Text from outside may not be a number
 * at all, so these two can raise, and how they do it depends on the kind
 * of build. */
#ifndef ZENO_FIRMWARE

static int64_t zeno_parse_int(const char *text, int line, int col) {
    int64_t n;
    if (!zeno_read_int(text, &n)) zeno_raise(zeno_not_a_number(text, "an int"), line, col);
    return n;
}

static double zeno_parse_float(const char *text, int line, int col) {
    double x;
    if (!zeno_read_float(text, &x)) zeno_raise(zeno_not_a_number(text, "a float"), line, col);
    return x;
}

#else /* ZENO_FIRMWARE */

static bool zeno_parse_int(const char *text, int line, int col, int64_t *result) {
    if (zeno_read_int(text, result)) return true;
    zeno_note(zeno_not_a_number(text, "an int"), line, col);
    return false;
}

static bool zeno_parse_float(const char *text, int line, int col, double *result) {
    if (zeno_read_float(text, result)) return true;
    zeno_note(zeno_not_a_number(text, "a float"), line, col);
    return false;
}

#endif /* ZENO_FIRMWARE */
#ifdef ZENO_INT_BASE

/* `int(text, base = 16)` (decision 92.6): a whole number in base 2 or 16,
 * read as `zeno_read_int` reads one in base 10: blanks round it, every
 * `_` taken out, a sign, and then `0x` (16) or `0b` (2), in either case,
 * if it is there. Base 10 is `int(text)` itself. */
static bool zeno_read_int_base(const char *text, int64_t base, int64_t *result) {
    if (base == 10) return zeno_read_int(text, result);
    const char *stripped = zeno_strip(text);
    char *digits = zeno_alloc_text(strlen(stripped) + 1);
    char *end = digits;
    for (const char *p = stripped; *p != '\0'; p++) {
        if (*p != '_') *end++ = *p;
    }
    *end = '\0';

    const char *p = digits;
    bool negative = *p == '-';
    if (*p == '-' || *p == '+') p++;
    char mark = base == 16 ? 'x' : 'b';
    if (p[0] == '0' && (p[1] == mark || p[1] == mark - 32)) p += 2;
    bool good = *p != '\0';
    int64_t n = 0;
    for (; *p != '\0' && good; p++) {
        int digit = *p >= '0' && *p <= '9' ? *p - '0'
                    : *p >= 'a' && *p <= 'f' ? *p - 'a' + 10
                    : *p >= 'A' && *p <= 'F' ? *p - 'A' + 10 : 99;
        /* As a negative when it is one, as `zeno_read_int` builds it. */
        good = digit < base && !zeno_mul_overflows(n, base, &n)
               && !(negative ? zeno_sub_overflows(n, digit, &n) : zeno_add_overflows(n, digit, &n));
    }
    *result = n;
    return good;
}

/* The ValueError of a base that is not 2, 10 or 16, or of text that is
 * not a number in that base. NULL when the number was read. */
static zeno_error *zeno_int_base_wrong(const char *text, int64_t base, int64_t *result) {
    if (base != 2 && base != 10 && base != 16) {
        return zeno_error_new("ValueError", zeno_join(2, "the base of `int` is 2, 10 or 16, not ", zeno_str_int(base)), NULL);
    }
    if (zeno_read_int_base(text, base, result)) return NULL;
    return zeno_not_a_number(text, base == 10 ? "an int" : base == 16 ? "an int in base 16" : "an int in base 2");
}

#ifndef ZENO_FIRMWARE
static int64_t zeno_parse_int_base(const char *text, int64_t base, int line, int col) {
    int64_t n = 0;
    zeno_error *wrong = zeno_int_base_wrong(text, base, &n);
    if (wrong != NULL) zeno_raise(wrong, line, col);
    return n;
}
#else /* ZENO_FIRMWARE */
static bool zeno_parse_int_base(const char *text, int64_t base, int line, int col, int64_t *result) {
    zeno_error *wrong = zeno_int_base_wrong(text, base, result);
    if (wrong == NULL) return true;
    zeno_note(wrong, line, col);
    return false;
}
#endif /* ZENO_FIRMWARE */
#endif /* ZENO_INT_BASE */
#ifdef ZENO_MEMORY_READINGS

/* The readings of `import memory` (decision 99.2): 0 the bytes of the
 * pool cut so far, 1 the pool's size, 2 the most of the room for text in
 * use at once, 3 that room's size. -1 is `none`: with the collector
 * there is no pool of a fixed size, and a pool that grows (`memory
 * owned` on a computer) has no size, so what it gives as taken is what
 * it asked of the system. */
static int64_t zeno_memory_reading(int64_t which) {
#ifdef ZENO_NO_COLLECTOR
#ifdef ZENO_HEAP
    if (which == 0) return (int64_t)zeno_pool_taken;
    if (which == 2) return (int64_t)zeno_text_most_read;
#else /* ZENO_HEAP */
    if (which == 0) return (int64_t)zeno_pool_top;
    if (which == 1) return (int64_t)ZENO_POOL;
    if (which == 2) return (int64_t)zeno_text_most_read;
    if (which == 3) return (int64_t)ZENO_TEXT_ROOM;
#endif /* ZENO_HEAP */
#endif /* ZENO_NO_COLLECTOR */
    (void)which;
    return -1;
}
#endif /* ZENO_MEMORY_READINGS */
#ifdef ZENO_STACK_PIECE

/* The stack's two readings: 4 the deepest it has gone, 5 what it may
 * have before it meets the variables. Only a board whose header says
 * ZENO_BOARD_STACK knows them; -1 (`none`) everywhere else. */
static int64_t zeno_stack_reading(int64_t which) {
#ifdef ZENO_BOARD_STACK
    return which == 4 ? zeno_board_stack_most() : zeno_board_stack_size();
#else
    (void)which;
    return -1;
#endif
}

/* The first thing `main` does in a program that reads its stack: the
 * board fills the stack's room, so that the deepest can be read. */
static void zeno_stack_start(void) {
#ifdef ZENO_BOARD_STACK
    zeno_board_stack_start();
#endif
}
#endif /* ZENO_STACK_PIECE */
#ifdef ZENO_JSON_READ

/* `json.parse(text, Class)` (decision 97). The compiler writes the reader
 * of each class in Zeno, and it calls these with places in the text,
 * counted in bytes. `zeno_json_scan` reads the whole text first, as
 * `json.parse(text)` reads it, with the depth counted at each bracket;
 * the rest go to a place it has read, so the text is JSON there. */

#define ZENO_JSON_DEEPEST 32

static size_t zeno_json_spaces(const char *t, size_t at) {
    while (t[at] == ' ' || t[at] == '\t' || t[at] == '\n' || t[at] == '\r') at++;
    return at;
}

static bool zeno_json_hex(const char *t, size_t at, uint32_t *code) {
    uint32_t n = 0;
    for (int k = 0; k < 4; k++) {
        char c = t[at + k];
        int digit = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
        if (digit < 0) return false;
        n = n * 16 + (uint32_t)digit;
    }
    *code = n;
    return true;
}

/* The text in quotes at `at`: where it ends, after its closing quote, or
 * 0 when the reader does not take it. With `out`, the text it stands for
 * is written there, never longer than it is written, and its length is
 * put in `length`. */
static size_t zeno_json_text(const char *t, size_t at, char *out, size_t *length) {
    size_t n = 0;
    at++;
    for (;;) {
        char c = t[at];
        if (c == '\0') return 0;
        at++;
        if (c == '"') {
            if (length != NULL) *length = n;
            return at;
        }
        if (c != '\\') {
            /* A raw control character is not JSON (audit STDLIB-7). */
            if ((unsigned char)c < 0x20) return 0;
            if (out != NULL) out[n] = c;
            n++;
            continue;
        }
        char e = t[at];
        if (e == '\0') return 0;
        at++;
        uint32_t code;
        switch (e) {
        case 'n': code = '\n'; break;
        case 't': code = '\t'; break;
        case 'r': code = '\r'; break;
        case 'b': code = 8; break;
        case 'f': code = 12; break;
        case 'u':
            if (!zeno_json_hex(t, at, &code)) return 0;
            at += 4;
            /* A character past the first 65,536 is written as two. */
            if (code >= 0xD800 && code < 0xDC00 && t[at] == '\\' && t[at + 1] == 'u') {
                uint32_t low;
                if (!zeno_json_hex(t, at + 2, &low) || low < 0xDC00 || low >= 0xE000) return 0;
                at += 6;
                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
            }
            if (code >= 0xD800 && code < 0xE000) return 0;
            break;
        case '"':
        case '\\':
        case '/':
            /* `\"`, `\\` and `\/`: the byte itself. */
            if (out != NULL) out[n] = e;
            n++;
            continue;
        default:
            /* Only the escapes JSON has (audit STDLIB-7). */
            return 0;
        }
        char bytes[4];
        int count = code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4;
        if (count == 1) {
            bytes[0] = (char)code;
        } else {
            for (int k = count - 1; k > 0; k--) {
                bytes[k] = (char)(0x80 | (code & 0x3F));
                code >>= 6;
            }
            bytes[0] = (char)((count == 2 ? 0xC0 : count == 3 ? 0xE0 : 0xF0) | code);
        }
        if (out != NULL) memcpy(out + n, bytes, (size_t)count);
        n += (size_t)count;
    }
}

static size_t zeno_json_number_end(const char *t, size_t at) {
    for (;; at++) {
        char c = t[at];
        if (!((c >= '0' && c <= '9') || c == '-' || c == '+' || c == '.' || c == 'e' || c == 'E')) return at;
    }
}

/* Whether the bytes from `at` to `end` are a number by the grammar of RFC
 * 8259: `-`, then 0 or digits that do not start with 0, then a fraction
 * and an exponent that each have a digit (audit STDLIB-7). */
static bool zeno_json_grammar(const char *t, size_t at, size_t end) {
    if (at < end && t[at] == '-') at++;
    if (at < end && t[at] == '0') {
        at++;
    } else if (at < end && t[at] >= '1' && t[at] <= '9') {
        while (at < end && t[at] >= '0' && t[at] <= '9') at++;
    } else {
        return false;
    }
    if (at < end && t[at] == '.') {
        at++;
        if (!(at < end && t[at] >= '0' && t[at] <= '9')) return false;
        while (at < end && t[at] >= '0' && t[at] <= '9') at++;
    }
    if (at < end && (t[at] == 'e' || t[at] == 'E')) {
        at++;
        if (at < end && (t[at] == '+' || t[at] == '-')) at++;
        if (!(at < end && t[at] >= '0' && t[at] <= '9')) return false;
        while (at < end && t[at] >= '0' && t[at] <= '9') at++;
    }
    return at == end;
}

/* The number written from `at` to `end`, as the reader reads it. */
static bool zeno_json_number(const char *t, size_t at, size_t end, double *x) {
    char short_one[64];
    size_t length = end - at;
    char *copy = length < sizeof short_one ? short_one : zeno_alloc_text(length + 1);
    memcpy(copy, t + at, length);
    copy[length] = '\0';
    return zeno_read_float(copy, x);
}

static bool zeno_json_word(const char *t, size_t *at, const char *word) {
    size_t n = strlen(word);
    if (strncmp(t + *at, word, n) != 0) return false;
    *at += n;
    return true;
}

static bool zeno_json_value(const char *t, size_t *at, int *depth, bool *deep) {
    *at = zeno_json_spaces(t, *at);
    char c = t[*at];
    switch (c) {
    case '\0': return false;
    case 'n': return zeno_json_word(t, at, "null");
    case 't': return zeno_json_word(t, at, "true");
    case 'f': return zeno_json_word(t, at, "false");
    case '"': {
        size_t end = zeno_json_text(t, *at, NULL, NULL);
        *at = end;
        return end != 0;
    }
    case '[':
    case '{': {
        if (++*depth > ZENO_JSON_DEEPEST) {
            *deep = true;
            return false;
        }
        (*at)++;
        char close = c == '[' ? ']' : '}';
        for (bool first = true;; first = false) {
            *at = zeno_json_spaces(t, *at);
            if (t[*at] == close) {
                (*at)++;
                --*depth;
                return true;
            }
            if (!first) {
                if (t[*at] != ',') return false;
                (*at)++;
            }
            if (c == '{') {
                *at = zeno_json_spaces(t, *at);
                if (t[*at] != '"') return false;
                size_t end = zeno_json_text(t, *at, NULL, NULL);
                if (end == 0) return false;
                *at = zeno_json_spaces(t, end);
                if (t[*at] != ':') return false;
                (*at)++;
            }
            if (!zeno_json_value(t, at, depth, deep)) return false;
        }
    }
    default: {
        size_t end = zeno_json_number_end(t, *at);
        double x;
        /* Only a number by the grammar of RFC 8259 (audit STDLIB-7). */
        bool good = zeno_json_grammar(t, *at, end) && zeno_json_number(t, *at, end, &x);
        *at = end;
        return good;
    }
    }
}

/* Where the value at `at` ends. */
static size_t zeno_json_skip(const char *t, size_t at) {
    switch (t[at]) {
    case 'n':
    case 't': return at + 4;
    case 'f': return at + 5;
    case '"': return zeno_json_text(t, at, NULL, NULL);
    case '[':
    case '{': {
        char close = t[at] == '[' ? ']' : '}';
        at = zeno_json_spaces(t, at + 1);
        if (t[at] == close) return at + 1;
        for (;;) {
            at = zeno_json_spaces(t, zeno_json_skip(t, at));
            if (t[at] == ':') at = zeno_json_spaces(t, zeno_json_skip(t, zeno_json_spaces(t, at + 1)));
            if (t[at] == close) return at + 1;
            at = zeno_json_spaces(t, at + 1);
        }
    }
    default: return zeno_json_number_end(t, at);
    }
}

static int64_t zeno_json_first(const char *t, int64_t at) {
    size_t inside = zeno_json_spaces(t, (size_t)at + 1);
    return t[inside] == ']' || t[inside] == '}' ? -1 : (int64_t)inside;
}

static int64_t zeno_json_next(const char *t, int64_t at) {
    size_t after = zeno_json_spaces(t, zeno_json_skip(t, (size_t)at));
    if (t[after] == ':') after = zeno_json_spaces(t, zeno_json_skip(t, zeno_json_spaces(t, after + 1)));
    return t[after] == ',' ? (int64_t)zeno_json_spaces(t, after + 1) : -1;
}

static int64_t zeno_json_value_at(const char *t, int64_t at) {
    size_t value = zeno_json_spaces(t, zeno_json_spaces(t, zeno_json_text(t, (size_t)at, NULL, NULL)) + 1);
    return t[value] == 'n' ? -1 : (int64_t)value;
}

static bool zeno_json_null(const char *t, int64_t at) {
    return t[at] == 'n';
}

/* The value of the last member of the object at `at` called `name` that
 * is not `null`, or -1. A name is what its text stands for. */
static int64_t zeno_json_member(const char *t, int64_t at, const char *name) {
    int64_t found = -1;
    size_t wanted = strlen(name);
    for (int64_t member = zeno_json_first(t, at); member >= 0; member = zeno_json_next(t, member)) {
        int64_t value = zeno_json_value_at(t, member);
        if (value < 0) continue;
        size_t written = zeno_json_text(t, (size_t)member, NULL, NULL) - (size_t)member;
        if (written < wanted + 2) continue;
        char short_one[64];
        char *said = written < sizeof short_one ? short_one : zeno_alloc_text(written);
        size_t length;
        zeno_json_text(t, (size_t)member, said, &length);
        if (length == wanted && memcmp(said, name, wanted) == 0) found = value;
    }
    return found;
}

/* What the JSON has at `at`, as a message says it. */
static const char *zeno_json_kind(const char *t, int64_t at) {
    switch (t[at]) {
    case '"': return "text";
    case '[': return "a list";
    case '{': return "an object";
    case 't': return "true";
    case 'f': return "false";
    case 'n': return "null";
    default: {
        double x = 0.0;
        zeno_json_number(t, (size_t)at, zeno_json_number_end(t, (size_t)at), &x);
        /* An int when it is whole and small enough to be exact. */
        if (x < 9.0e15 && x > -9.0e15 && (double)(int64_t)x == x) return zeno_str_int((int64_t)x);
        return zeno_str_float(x);
    }
    }
}

static zeno_error *zeno_json_wrong(const char *t, int64_t at, const char *what, const char *word) {
    return zeno_error_new("ValueError", zeno_join(5, what, " should be ", word, ", and the JSON has ", zeno_json_kind(t, at)), NULL);
}

static bool zeno_json_is_number(const char *t, int64_t at) {
    char c = t[at];
    return !(c == '"' || c == '[' || c == '{' || c == 't' || c == 'f' || c == 'n');
}

static zeno_error *zeno_json_scan_wrong(const char *t, int64_t *result) {
    size_t at = 0;
    int depth = 0;
    bool deep = false;
    bool good = zeno_json_value(t, &at, &depth, &deep) && t[zeno_json_spaces(t, at)] == '\0';
    if (deep) return zeno_error_new("ValueError", "the JSON is nested deeper than 32", NULL);
    if (!good) {
        /* Enough of the text to know it by, and no more. */
        const char *seen = t + zeno_json_spaces(t, 0);
        size_t bytes = 0;
        int count = 0;
        while (seen[bytes] != '\0' && count <= 30) {
            if (((unsigned char)seen[bytes] & 0xC0) != 0x80) count++;
            if (count > 30) break;
            bytes++;
        }
        const char *more = seen[bytes] != '\0' ? "...`" : "`";
        return zeno_error_new("ValueError", zeno_join(3, "this text is not JSON: `", zeno_copy(seen, bytes), more), NULL);
    }
    *result = (int64_t)zeno_json_spaces(t, 0);
    return NULL;
}

static zeno_error *zeno_json_object_wrong(const char *t, int64_t at, const char *what, const char *owner, int64_t *result) {
    *result = at;
    if (t[at] == '{') return NULL;
    if (what[0] != '\0') return zeno_json_wrong(t, at, what, "an object");
    const char *article = strchr("AEIOUaeiou", owner[0]) != NULL && owner[0] != '\0' ? "an " : "a ";
    return zeno_error_new("ValueError", zeno_join(5, article, owner, " is read from an object, and the JSON is ", zeno_json_kind(t, at), ""), NULL);
}

static zeno_error *zeno_json_need_wrong(int64_t at, const char *name, const char *owner, int64_t *result) {
    *result = at;
    if (at >= 0) return NULL;
    return zeno_error_new("ValueError", zeno_join(5, "the JSON has no `", name, "`, which ", owner, " needs"), NULL);
}

static zeno_error *zeno_json_int_wrong(const char *t, int64_t at, const char *what, const char *word, int64_t least, int64_t most, int64_t *result) {
    *result = 0;
    if (!zeno_json_is_number(t, at)) return zeno_json_wrong(t, at, what, word);
    double x = 0.0;
    zeno_json_number(t, (size_t)at, zeno_json_number_end(t, (size_t)at), &x);
    if (!(x < 9.0e15 && x > -9.0e15 && (double)(int64_t)x == x)) return zeno_json_wrong(t, at, what, word);
    int64_t n = (int64_t)x;
    if (least <= most && (n < least || n > most)) return zeno_json_wrong(t, at, what, word);
    *result = n;
    return NULL;
}

static zeno_error *zeno_json_real_wrong(const char *t, int64_t at, const char *what, const char *word, double *result) {
    *result = 0.0;
    if (!zeno_json_is_number(t, at)) return zeno_json_wrong(t, at, what, word);
    zeno_json_number(t, (size_t)at, zeno_json_number_end(t, (size_t)at), result);
    /* An infinity is no number of JSON's, and past the largest f32 is not
       an f32. -0.0 is 0.0, as json.parse(text) reads it. */
    double x = *result;
    if (x - x != 0.0 || (word[1] == 'n' && (x >= 3.4028235677973366e38 || x <= -3.4028235677973366e38))) {
        return zeno_json_wrong(t, at, what, word);
    }
    if (x == 0.0) *result = 0.0;
    return NULL;
}

static zeno_error *zeno_json_bool_wrong(const char *t, int64_t at, const char *what, bool *result) {
    *result = t[at] == 't';
    if (t[at] == 't' || t[at] == 'f') return NULL;
    return zeno_json_wrong(t, at, what, "a bool");
}

static zeno_error *zeno_json_str_wrong(const char *t, int64_t at, const char *what, const char **result) {
    *result = "";
    if (t[at] != '"') return zeno_json_wrong(t, at, what, "text");
    size_t written = zeno_json_text(t, (size_t)at, NULL, NULL) - (size_t)at;
    char *said = zeno_alloc_text(written);
    size_t length;
    zeno_json_text(t, (size_t)at, said, &length);
    said[length] = '\0';
    /* A str of C ends at a zero, so no runtime takes one in. */
    if (strlen(said) != length) {
        return zeno_error_new("ValueError", zeno_join(2, what, " should be text, and the JSON has text with a zero in it"), NULL);
    }
    *result = said;
    return NULL;
}

static zeno_error *zeno_json_list_wrong(const char *t, int64_t at, const char *what, int64_t n, int64_t *result) {
    *result = at;
    const char *word = n < 0 ? "a list" : zeno_join(2, "a list of ", zeno_str_int(n));
    if (t[at] != '[') return zeno_json_wrong(t, at, what, word);
    int64_t count = 0;
    for (int64_t item = zeno_json_first(t, at); item >= 0; item = zeno_json_next(t, item)) count++;
    if (n < 0 || count == n) return NULL;
    return zeno_error_new("ValueError", zeno_join(5, what, " should be ", word, ", and the JSON has a list of ", zeno_str_int(count)), NULL);
}

/* An error the reader does not catch is told where the program called
   json.parse(text, Class), never in the reader's own hidden lines. */
#ifndef ZENO_MINIMAL
static int zeno_json_line = 0;
static int zeno_json_col = 0;
static void zeno_json_from(int line, int col) {
    zeno_json_line = line;
    zeno_json_col = col;
}
#endif /* ZENO_MINIMAL */
#ifndef ZENO_FIRMWARE
static void zeno_json_raise(zeno_error *error, int line, int col) {
#ifndef ZENO_MINIMAL
    line = zeno_json_line;
    col = zeno_json_col;
#endif /* ZENO_MINIMAL */
    zeno_raise(error, line, col);
}
#else /* ZENO_FIRMWARE */
static void zeno_json_note(zeno_error *error, int line, int col) {
#ifndef ZENO_MINIMAL
    line = zeno_json_line;
    col = zeno_json_col;
#endif /* ZENO_MINIMAL */
    zeno_note(error, line, col);
}
#endif /* ZENO_FIRMWARE */
#ifndef ZENO_FIRMWARE
static int64_t zeno_json_scan(const char *t, int line, int col) {
    int64_t result;
    zeno_error *error = zeno_json_scan_wrong(t, &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return result;
}
static int64_t zeno_json_object(const char *t, int64_t at, const char *what, const char *owner, int line, int col) {
    int64_t result;
    zeno_error *error = zeno_json_object_wrong(t, at, what, owner, &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return result;
}
static int64_t zeno_json_need(int64_t at, const char *name, const char *owner, int line, int col) {
    int64_t result;
    zeno_error *error = zeno_json_need_wrong(at, name, owner, &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return result;
}
static int64_t zeno_json_int(const char *t, int64_t at, const char *what, const char *word, int64_t least, int64_t most, int line, int col) {
    int64_t result;
    zeno_error *error = zeno_json_int_wrong(t, at, what, word, least, most, &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return result;
}
static double zeno_json_float(const char *t, int64_t at, const char *what, int line, int col) {
    double result;
    zeno_error *error = zeno_json_real_wrong(t, at, what, "a float", &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return result;
}
static bool zeno_json_bool(const char *t, int64_t at, const char *what, int line, int col) {
    bool result;
    zeno_error *error = zeno_json_bool_wrong(t, at, what, &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return result;
}
static const char *zeno_json_str(const char *t, int64_t at, const char *what, int line, int col) {
    const char *result;
    zeno_error *error = zeno_json_str_wrong(t, at, what, &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return result;
}
static int64_t zeno_json_list(const char *t, int64_t at, const char *what, int64_t n, int line, int col) {
    int64_t result;
    zeno_error *error = zeno_json_list_wrong(t, at, what, n, &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return result;
}
static float zeno_json_f32(const char *t, int64_t at, const char *what, int line, int col) {
    double result;
    zeno_error *error = zeno_json_real_wrong(t, at, what, "an f32", &result);
    if (error != NULL) zeno_json_raise(error, line, col);
    return (float)result;
}
#else /* ZENO_FIRMWARE */
static bool zeno_json_scan(const char *t, int line, int col, int64_t *result) {
    zeno_error *error = zeno_json_scan_wrong(t, result);
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
static bool zeno_json_object(const char *t, int64_t at, const char *what, const char *owner, int line, int col, int64_t *result) {
    zeno_error *error = zeno_json_object_wrong(t, at, what, owner, result);
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
static bool zeno_json_need(int64_t at, const char *name, const char *owner, int line, int col, int64_t *result) {
    zeno_error *error = zeno_json_need_wrong(at, name, owner, result);
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
static bool zeno_json_int(const char *t, int64_t at, const char *what, const char *word, int64_t least, int64_t most, int line, int col, int64_t *result) {
    zeno_error *error = zeno_json_int_wrong(t, at, what, word, least, most, result);
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
static bool zeno_json_float(const char *t, int64_t at, const char *what, int line, int col, double *result) {
    zeno_error *error = zeno_json_real_wrong(t, at, what, "a float", result);
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
static bool zeno_json_bool(const char *t, int64_t at, const char *what, int line, int col, bool *result) {
    zeno_error *error = zeno_json_bool_wrong(t, at, what, result);
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
static bool zeno_json_str(const char *t, int64_t at, const char *what, int line, int col, const char **result) {
    zeno_error *error = zeno_json_str_wrong(t, at, what, result);
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
static bool zeno_json_list(const char *t, int64_t at, const char *what, int64_t n, int line, int col, int64_t *result) {
    zeno_error *error = zeno_json_list_wrong(t, at, what, n, result);
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
static bool zeno_json_f32(const char *t, int64_t at, const char *what, int line, int col, float *result) {
    double x;
    zeno_error *error = zeno_json_real_wrong(t, at, what, "an f32", &x);
    *result = (float)x;
    if (error == NULL) return true;
    zeno_json_note(error, line, col);
    return false;
}
#endif /* ZENO_FIRMWARE */
#endif /* ZENO_JSON_READ */

/* ------------------------------------------------------- Methods of a str
 *
 * `upper` and `lower` change the letters a to z only. See decisions.md.
 */

static const char *zeno_upper(const char *text) {
    size_t length = strlen(text);
    char *out = zeno_alloc_text(length + 1);
    for (size_t i = 0; i <= length; i++) out[i] = (text[i] >= 'a' && text[i] <= 'z') ? text[i] - 32 : text[i];
    return out;
}

static const char *zeno_lower(const char *text) {
    size_t length = strlen(text);
    char *out = zeno_alloc_text(length + 1);
    for (size_t i = 0; i <= length; i++) out[i] = (text[i] >= 'A' && text[i] <= 'Z') ? text[i] + 32 : text[i];
    return out;
}

static bool zeno_starts_with(const char *text, const char *start) {
    return strncmp(text, start, strlen(start)) == 0;
}

static bool zeno_ends_with(const char *text, const char *end) {
    size_t length = strlen(text);
    size_t tail = strlen(end);
    return tail <= length && strcmp(text + length - tail, end) == 0;
}

/* `text.split()`: the words of `text`, with the blanks between them gone. */
static zeno_list *zeno_split_blanks(const char *text) {
    zeno_list *parts = zeno_list_new(0);
    const char *p = text;
    while (*p != '\0') {
        while (zeno_is_blank(*p)) p++;
        const char *start = p;
        while (*p != '\0' && !zeno_is_blank(*p)) p++;
        if (p > start) zeno_list_append(parts, (zeno_slot){.s = zeno_piece(start, (size_t)(p - start))});
    }
    return parts;
}

/* `text.split(",")`: the pieces of `text` between each `separator`. */
static zeno_list *zeno_split(const char *text, const char *separator, int line, int col) {
    size_t step = strlen(separator);
#ifndef ZENO_MINIMAL
    if (step == 0) zeno_fail("ValueError", "cannot split on an empty str", line, col);
#endif /* ZENO_MINIMAL */
    zeno_list *parts = zeno_list_new(0);
    const char *start = text;
    for (;;) {
        const char *found = strstr(start, separator);
        size_t length = found != NULL ? (size_t)(found - start) : strlen(start);
        zeno_list_append(parts, (zeno_slot){.s = zeno_piece(start, length)});
        if (found == NULL) break;
        start = found + step;
    }
    return parts;
}

/* `text.lines()`: the lines of `text`. A line ends at "\n", and a "\r"
 * just before that "\n" (a file from Windows) goes with it. The last
 * line need not end, and text that ends in "\n" has no empty line after
 * it: "a\nb\n" and "a\nb" are both the two lines "a" and "b". */
static zeno_list *zeno_lines(const char *text) {
    zeno_list *lines = zeno_list_new(0);
    const char *start = text;
    while (*start != '\0') {
        const char *end = strchr(start, '\n');
        size_t length = end != NULL ? (size_t)(end - start) : strlen(start);
        const char *next = start + length + (end != NULL ? 1 : 0);
        if (end != NULL && length > 0 && start[length - 1] == '\r') length--;
        zeno_list_append(lines, (zeno_slot){.s = zeno_piece(start, length)});
        start = next;
    }
    return lines;
}

/* `text.replace(old, new)`: every `old` in `text` becomes `new`. */
static const char *zeno_replace(const char *text, const char *old, const char *new_text) {
    /* The places are counted first and the text made once at its length:
     * joining after each place copied all made so far, and 80,000
     * places took seconds (audit regress-2). */
    size_t step = strlen(old);
    size_t put = strlen(new_text);
    size_t length = strlen(text);
    size_t places = 0;
    if (step == 0) {
        /* An empty `old` is found between every two characters. */
        for (const char *p = text; *p != '\0'; p++) {
            if (((unsigned char)*p & 0xC0) != 0x80) places++;
        }
        places++;
    } else {
        for (const char *p = strstr(text, old); p != NULL; p = strstr(p + step, old)) places++;
    }
    size_t total = length - places * step + places * put;
    char *out = zeno_alloc_text(total + 1);
    char *at = out;
    if (step == 0) {
        for (const char *p = text; *p != '\0'; p++) {
            if (((unsigned char)*p & 0xC0) != 0x80) {
                memcpy(at, new_text, put);
                at += put;
            }
            *at++ = *p;
        }
        memcpy(at, new_text, put);
        at += put;
    } else {
        const char *start = text;
        for (const char *found = strstr(start, old); found != NULL; found = strstr(start, old)) {
            memcpy(at, start, (size_t)(found - start));
            at += found - start;
            memcpy(at, new_text, put);
            at += put;
            start = found + step;
        }
        size_t rest = strlen(start);
        memcpy(at, start, rest);
        at += rest;
    }
    *at = '\0';
    return out;
}

/* `text.find(part)`: where `part` first begins in `text`, counted in
 * characters, or -1 when it is not there. */
static int64_t zeno_find(const char *text, const char *part) {
    const char *found = strstr(text, part);
    if (found == NULL) return -1;
    int64_t position = 0;
    for (const char *p = text; p < found; p++) {
        if (((unsigned char)*p & 0xC0) != 0x80) position++;
    }
    return position;
}

/* `text.slice(from, to)`: the characters from position `from` up to
 * `to`. Positions count characters, so each end is found by walking. */
static const char *zeno_slice(const char *text, int64_t from, int64_t to, bool to_end, int line, int col) {
    zeno_slice_ends(from, &to, to_end, zeno_len(text), "str", line, col);
    const char *start = text;
    for (int64_t i = 0; i < from; i++) start += zeno_char_size(start);
    const char *end = start;
    for (int64_t i = from; i < to; i++) end += zeno_char_size(end);
    return zeno_copy(start, (size_t)(end - start));
}

/* `"A".code()`: the number Unicode gives to the one character in `text`.
 *
 * UTF-8 spreads the bits of that number over one to four bytes. The
 * first byte says how many there are by how many 1s it begins with, and
 * each byte after it begins with 10 and carries six bits:
 *
 *     0xxxxxxx                              up to 127
 *     110xxxxx 10xxxxxx                     up to 2047
 *     1110xxxx 10xxxxxx 10xxxxxx            up to 65535
 *     11110xxx 10xxxxxx 10xxxxxx 10xxxxxx   the rest
 */
static int64_t zeno_char_code(const char *text, int line, int col) {
#ifndef ZENO_MINIMAL
    if (zeno_len(text) != 1) {
        zeno_fail("ValueError",
                  zeno_join(2, "`code` needs a str of exactly one character, and this one has ",
                            zeno_str_int(zeno_len(text))),
                  line, col);
    }
#endif /* ZENO_MINIMAL */
    const unsigned char *p = (const unsigned char *)text;
    if (p[0] < 0x80) return p[0];
    if (p[0] < 0xE0) return ((int64_t)(p[0] & 0x1F) << 6) | (p[1] & 0x3F);
    if (p[0] < 0xF0) return ((int64_t)(p[0] & 0x0F) << 12) | ((int64_t)(p[1] & 0x3F) << 6) | (p[2] & 0x3F);
    return ((int64_t)(p[0] & 0x07) << 18) | ((int64_t)(p[1] & 0x3F) << 12) | ((int64_t)(p[2] & 0x3F) << 6)
           | (p[3] & 0x3F);
}

/* `char(65)`: the other way round. 0 is refused, because a zero byte is
 * where text ends. So are the numbers from 0xD800 to 0xDFFF, which
 * Unicode keeps free, and anything above its last character. */
static const char *zeno_char(int64_t code, int line, int col) {
#ifndef ZENO_MINIMAL
    if (code < 1 || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)) {
        zeno_fail("ValueError", zeno_join(2, zeno_str_int(code), " is not the code of a character"), line, col);
    }
#endif /* ZENO_MINIMAL */
    char bytes[4];
    size_t size;
    if (code < 0x80) {
        bytes[0] = (char)code;
        size = 1;
    } else if (code < 0x800) {
        bytes[0] = (char)(0xC0 | (code >> 6));
        bytes[1] = (char)(0x80 | (code & 0x3F));
        size = 2;
    } else if (code < 0x10000) {
        bytes[0] = (char)(0xE0 | (code >> 12));
        bytes[1] = (char)(0x80 | ((code >> 6) & 0x3F));
        bytes[2] = (char)(0x80 | (code & 0x3F));
        size = 3;
    } else {
        bytes[0] = (char)(0xF0 | (code >> 18));
        bytes[1] = (char)(0x80 | ((code >> 12) & 0x3F));
        bytes[2] = (char)(0x80 | ((code >> 6) & 0x3F));
        bytes[3] = (char)(0x80 | (code & 0x3F));
        size = 4;
    }
    return zeno_copy(bytes, size);
}

/* -------------------------------------------------------------------- Files
 *
 * The `files` module: a whole file read as text, text written to a file,
 * and two questions about a path. Each function has a twin in
 * builtins.rs, for `zeno run`, and the two are written to give the same
 * answer and the same message in every case.
 *
 * A file is opened in binary mode ("rb", "wb"), so that the bytes of the
 * text are the bytes of the file on every system.
 */

/* What is at a path: 0 for nothing, 1 for a file that can be read, and 2
 * for anything else (a folder, or a file this program may not read).
 * A folder can be opened on some systems and only fails when it is read,
 * so one byte is read to find out. */
static int zeno_file_at(const char *path) {
    FILE *file = fopen(path, "rb");
    if (file == NULL) return errno == ENOENT ? 0 : 2;
    int first = fgetc(file);
    int at = (first == EOF && ferror(file) != 0) ? 2 : 1;
    (void)fclose(file);
    return at;
}

/* Is this text? Text is well-formed UTF-8 with no zero byte in it, since
 * a zero is where a str ends.
 *
 * The first byte of a character says how many bytes follow, and each of
 * those must look like 10xxxxxx. For four first bytes the second byte is
 * held tighter still (`low` and `high`), which rules out a character
 * written in more bytes than it needs, the numbers Unicode keeps free,
 * and anything past its last character. */
static bool zeno_is_text(const unsigned char *bytes, size_t size) {
    size_t i = 0;
    while (i < size) {
        unsigned char first = bytes[i];
        size_t more;
        unsigned char low = 0x80;
        unsigned char high = 0xBF;
        if (first == 0) return false;
        if (first < 0x80) {
            i++;
            continue;
        }
        if (first >= 0xC2 && first <= 0xDF) {
            more = 1;
        } else if (first == 0xE0) {
            more = 2;
            low = 0xA0;
        } else if (first == 0xED) {
            more = 2;
            high = 0x9F;
        } else if (first >= 0xE1 && first <= 0xEF) {
            more = 2;
        } else if (first == 0xF0) {
            more = 3;
            low = 0x90;
        } else if (first >= 0xF1 && first <= 0xF3) {
            more = 3;
        } else if (first == 0xF4) {
            more = 3;
            high = 0x8F;
        } else {
            return false;
        }
        if (size - i <= more) return false;
        if (bytes[i + 1] < low || bytes[i + 1] > high) return false;
        for (size_t k = 2; k <= more; k++) {
            if ((bytes[i + k] & 0xC0) != 0x80) return false;
        }
        i += more + 1;
    }
    return true;
}
#ifdef ZENO_STR_BYTES

/* `text.bytes()`: the text as UTF-8, which it is held as, in a new
 * list[u8] (decision 84.3). */
static zeno_list *zeno_str_bytes(const char *text) {
    size_t count = strlen(text);
    zeno_list *list = zeno_bytes_new((int64_t)count);
    if (count > 0) memcpy(list->items, text, count);
    list->len = (int64_t)count;
    return list;
}
#endif /* ZENO_STR_BYTES */
#ifdef ZENO_STR_FROM_BYTES

/* `str.from_bytes(bytes)`: new text of those bytes, or NULL, which is
 * `none`, when `files.read` would say they are not text: broken UTF-8,
 * or a zero byte (decision 84.3). */
static const char *zeno_str_from_bytes(zeno_list *bytes) {
    size_t count = (size_t)bytes->len;
    if (!zeno_is_text(ZENO_BYTES(bytes), count)) return NULL;
    char *text = zeno_alloc_text(count + 1);
    if (count > 0) memcpy(text, ZENO_BYTES(bytes), count);
    text[count] = '\0';
    return text;
}
#endif /* ZENO_STR_FROM_BYTES */

/* The three below do the work. Each gives back NULL when all went well,
 * or the message of the FileError. */

/* How many bytes a file holds, read to its end: the size the system
 * tells is 0 for a file of /proc, and 4096 for one of /sys, whatever they
 * hold (audit STDLIB-15). The file is left at its start. -1 if it cannot
 * be read. */
static long zeno_file_length(FILE *file) {
    char piece[4096];
    long count = 0;
    size_t got;
    do {
        got = fread(piece, 1, sizeof piece, file);
        count += (long)got;
    } while (got == sizeof piece);
    if (ferror(file) || fseek(file, 0, SEEK_SET) != 0) return -1;
    return count;
}

static const char *zeno_file_read(const char *path, const char **result) {
    int at = zeno_file_at(path);
    if (at == 0) return zeno_join(3, "there is no file `", path, "`");
    FILE *file = at == 1 ? fopen(path, "rb") : NULL;
    /* How long it is: go to the end, and ask where that is. */
    long size = -1;
    if (file != NULL && fseek(file, 0, SEEK_END) == 0) size = ftell(file);
    if (file == NULL || size < 0 || fseek(file, 0, SEEK_SET) != 0) {
        if (file != NULL) (void)fclose(file);
        return zeno_join(3, "cannot read `", path, "`");
    }
    size = zeno_file_length(file);
    if (size < 0) {
        (void)fclose(file);
        return zeno_join(3, "cannot read `", path, "`");
    }
    char *text = zeno_alloc_text((size_t)size + 1);
    size_t got = fread(text, 1, (size_t)size, file);
    (void)fclose(file);
    if (got != (size_t)size) return zeno_join(3, "cannot read `", path, "`");
    text[size] = '\0';
    if (!zeno_is_text((const unsigned char *)text, (size_t)size)) {
        return zeno_join(3, "`", path, "` does not hold text");
    }
    *result = text;
    return NULL;
}

/* The bytes of a file, one to an item of a list[u8] (decisions 36.1, 36.2). */
static const char *zeno_file_read_bytes(const char *path, zeno_list **result) {
    int at = zeno_file_at(path);
    if (at == 0) return zeno_join(3, "there is no file `", path, "`");
    FILE *file = at == 1 ? fopen(path, "rb") : NULL;
    long size = -1;
    if (file != NULL && fseek(file, 0, SEEK_END) == 0) size = ftell(file);
    if (file == NULL || size < 0 || fseek(file, 0, SEEK_SET) != 0) {
        if (file != NULL) (void)fclose(file);
        return zeno_join(3, "cannot read `", path, "`");
    }
    size = zeno_file_length(file);
    if (size < 0) {
        (void)fclose(file);
        return zeno_join(3, "cannot read `", path, "`");
    }
    /* The bytes go straight into the list, which has room for them all. */
    zeno_list *bytes = zeno_bytes_new((int64_t)size);
    size_t got = size > 0 ? fread(bytes->items, 1, (size_t)size, file) : 0;
    (void)fclose(file);
    if (got != (size_t)size) return zeno_join(3, "cannot read `", path, "`");
    bytes->len = (int64_t)size;
    *result = bytes;
    return NULL;
}

/* A list[u8] written out, one byte an item. Its items fit a byte: the
 * checker saw to that. */
static const char *zeno_file_put_bytes(const char *path, zeno_list *bytes) {
    FILE *file = fopen(path, "wb");
    bool good = file != NULL && (bytes->len == 0 || fwrite(bytes->items, 1, (size_t)bytes->len, file) == (size_t)bytes->len);
    if (file != NULL && fclose(file) != 0) good = false;
    return good ? NULL : zeno_join(3, "cannot write `", path, "`");
}

/* `mode` is "wb" to replace what the file held, and "ab" to add to it. */
static const char *zeno_file_put(const char *path, const char *text, const char *mode) {
    FILE *file = fopen(path, mode);
    size_t size = strlen(text);
    bool good = file != NULL && fwrite(text, 1, size, file) == size;
    if (file != NULL && fclose(file) != 0) good = false;
    return good ? NULL : zeno_join(3, "cannot write `", path, "`");
}

static const char *zeno_file_remove(const char *path) {
    int at = zeno_file_at(path);
    if (at == 0) return zeno_join(3, "there is no file `", path, "`");
    if (at == 2 || remove(path) != 0) return zeno_join(3, "cannot remove `", path, "`");
    return NULL;
}

static bool zeno_files_exists(const char *path) {
    return zeno_file_at(path) == 1;
}

/* What the compiled program calls. A file can be missing however careful
 * the program is, so a FileError is raised as an error that can be
 * caught in every kind of build: by a jump in an ordinary one, and as a
 * value in a firmware one, like `int("x")`. */
#ifndef ZENO_FIRMWARE

static void zeno_file_done(const char *wrong, int line, int col) {
    if (wrong != NULL) zeno_raise(zeno_error_new("FileError", wrong, NULL), line, col);
}

static const char *zeno_files_read(const char *path, int line, int col) {
    const char *text = "";
    zeno_file_done(zeno_file_read(path, &text), line, col);
    return text;
}

static void zeno_files_write(const char *path, const char *text, int line, int col) {
    zeno_file_done(zeno_file_put(path, text, "wb"), line, col);
}

static void zeno_files_append(const char *path, const char *text, int line, int col) {
    zeno_file_done(zeno_file_put(path, text, "ab"), line, col);
}

static void zeno_files_remove(const char *path, int line, int col) {
    zeno_file_done(zeno_file_remove(path), line, col);
}

static zeno_list *zeno_files_read_bytes(const char *path, int line, int col) {
    zeno_list *bytes = NULL;
    zeno_file_done(zeno_file_read_bytes(path, &bytes), line, col);
    return bytes != NULL ? bytes : zeno_bytes_new(0);
}

static void zeno_files_write_bytes(const char *path, zeno_list *bytes, int line, int col) {
    zeno_file_done(zeno_file_put_bytes(path, bytes), line, col);
}

#else /* ZENO_FIRMWARE */

static bool zeno_file_done(const char *wrong, int line, int col) {
    if (wrong == NULL) return true;
    zeno_note(zeno_error_new("FileError", wrong, NULL), line, col);
    return false;
}

static bool zeno_files_read(const char *path, int line, int col, const char **result) {
    return zeno_file_done(zeno_file_read(path, result), line, col);
}

static bool zeno_files_write(const char *path, const char *text, int line, int col) {
    return zeno_file_done(zeno_file_put(path, text, "wb"), line, col);
}

static bool zeno_files_append(const char *path, const char *text, int line, int col) {
    return zeno_file_done(zeno_file_put(path, text, "ab"), line, col);
}

static bool zeno_files_remove(const char *path, int line, int col) {
    return zeno_file_done(zeno_file_remove(path), line, col);
}

static bool zeno_files_read_bytes(const char *path, int line, int col, zeno_list **result) {
    return zeno_file_done(zeno_file_read_bytes(path, result), line, col);
}

static bool zeno_files_write_bytes(const char *path, zeno_list *bytes, int line, int col) {
    return zeno_file_done(zeno_file_put_bytes(path, bytes), line, col);
}

#endif /* ZENO_FIRMWARE */

/* ------------------------------------- The keyboard and the command line
 *
 * `input()` reads one line of standard input: the keyboard, or a file
 * that was piped in. `program.arguments()` gives the words the program
 * was started with. Both come from the C library, so a board gets them
 * from whatever its C library reads: a serial line, as a rule. */

/* A line that is being read grows by a byte at a time, and nobody knows
 * how long it will be. `line` is where it begins, `used` how many bytes
 * it has, and `room` how many it has room for. */
#ifdef ZENO_NO_COLLECTOR
/* With no collector the line grows in the text room, which is a stack:
 * each byte goes on top of the one before, so the line is in one piece
 * and takes exactly its own length. */
static void zeno_line_add(char **line, size_t *used, size_t *room, char c) {
    char *top = zeno_alloc_text(1);
    if (*line == NULL) *line = top;
#ifdef ZENO_HEAP
    /* A text room that grows is a chain of rooms. If this byte had to
     * start the next room, the line so far moves there, to stay in one
     * piece. (What it leaves behind is given back with the statement.) */
    if (top != *line + *used) {
        zeno_text_top = zeno_text_place(top);
        char *moved = zeno_alloc_text(*used + 1);
        memcpy(moved, *line, *used);
        *line = moved;
        top = moved + *used;
    }
#endif /* ZENO_HEAP */
    *top = c;
    (*used)++;
    (void)room;
}
#else /* ZENO_NO_COLLECTOR */
/* With a collector the line is a block. When it is full it moves to a
 * block twice the size, and the collector takes the old one. Doubling
 * keeps the copying small: all the moves of a line together copy fewer
 * bytes than the line is long. */
static void zeno_line_add(char **line, size_t *used, size_t *room, char c) {
    if (*used == *room) {
        *room = *room == 0 ? 64 : *room * 2;
        char *more = zeno_alloc_text(*room);
        if (*used > 0) memcpy(more, *line, *used);
        *line = more;
    }
    (*line)[(*used)++] = c;
}
#endif /* ZENO_NO_COLLECTOR */

/* `input()`, `input("Name: ")`: the next line, without its line end,
 * or NULL (which is `none`) when there are no more lines. A "\r" just
 * before the "\n" goes with it, as in `lines()`. A zero byte is left
 * out, because text ends at one. */
static const char *zeno_input(const char *question) {
    if (question != NULL) {
        zeno_out(question, strlen(question));
        zeno_out_now(); /* on the screen before the program waits */
    }
    char *line = NULL;
    size_t used = 0;
    size_t room = 0;
    bool carriage = false; /* a "\r" is held back until the next byte is seen */
    bool got = false;      /* was there anything at all, even an empty line? */
    for (;;) {
        int c = zeno_typed();
        if (c == '\n') {
            got = true;
            break;
        }
        if (carriage) {
            zeno_line_add(&line, &used, &room, '\r'); /* it was not before a "\n": it stays */
            carriage = false;
        }
        if (c < 0) break;
        got = true;
        if (c == '\r') {
            carriage = true;
        } else if (c != '\0') {
            zeno_line_add(&line, &used, &room, (char)c);
        }
    }
    if (!got) return NULL;
    zeno_line_add(&line, &used, &room, '\0');
    return line;
}

/* What `main` was given, kept for `program.arguments()`. */
static int zeno_argc = 0;
static char **zeno_argv = NULL;

static void zeno_program_start(int argc, char **argv) {
    zeno_argc = argc;
    zeno_argv = argv;
}

/* On Windows the words that `main` is given have been through the
 * machine's "code page", an older way of writing text that holds a few
 * hundred characters: which ones depends on the country the machine was
 * set up for. A word in Tamil on a machine set up for English arrives as
 * question marks. Windows itself keeps the command line whole, two bytes
 * or four to a character (UTF-16), and will hand it over and cut it into
 * words. Each is turned into UTF-8 here, which is what Zeno text is.
 *
 * The functions are declared by hand for the reason `Sleep` is, above.
 * 65001 is Windows' number for UTF-8. The one that cuts the line into
 * words lives in a library that Visual Studio's linker has to be told
 * of, which the `#pragma` does. gcc on Windows links it unasked. */
#ifdef _WIN32
#ifdef _MSC_VER
#pragma comment(lib, "shell32")
#endif
__declspec(dllimport) wchar_t *__stdcall GetCommandLineW(void);
__declspec(dllimport) wchar_t **__stdcall CommandLineToArgvW(const wchar_t *line, int *count);
__declspec(dllimport) void *__stdcall LocalFree(void *memory);
__declspec(dllimport) int __stdcall WideCharToMultiByte(unsigned int page, unsigned long flags, const wchar_t *wide,
                                                        int wide_length, char *bytes, int room, const char *instead,
                                                        int *used_instead);
#endif

/* `program.arguments()`: a new list of the words after the program's
 * own name. */
static zeno_list *zeno_program_arguments(void) {
    zeno_list *words = zeno_list_new(0);
#ifdef _WIN32
    int count = 0;
    wchar_t **wide = CommandLineToArgvW(GetCommandLineW(), &count);
    if (wide != NULL) {
        for (int i = 1; i < count; i++) {
            /* Asked with no room, it says how much room the word needs,
             * the zero at its end included. */
            int room = WideCharToMultiByte(65001, 0, wide[i], -1, NULL, 0, NULL, NULL);
            if (room < 1) room = 1;
            char word[room];
            word[0] = '\0';
            WideCharToMultiByte(65001, 0, wide[i], -1, word, room, NULL, NULL);
            zeno_list_append(words, (zeno_slot){.s = zeno_piece(word, strlen(word))});
        }
        LocalFree(wide);
        return words;
    }
    /* Windows could not say: `main`'s own words are better than none. */
#endif
    for (int i = 1; i < zeno_argc; i++) {
        zeno_list_append(words, (zeno_slot){.s = zeno_piece(zeno_argv[i], strlen(zeno_argv[i]))});
    }
    return words;
}

/* `program.exit(code)`: the program ends here, and whatever started it
 * is given `code`. On a computer that is C's `exit`, which sends what
 * was printed first, and runs what was asked to run at the end (the
 * memory report). */
static void zeno_program_exit(int64_t code, int line, int col) {
#ifndef ZENO_MINIMAL
    if (code < 0 || code > 255) {
        zeno_fail("ValueError", zeno_join(2, "a program ends with a number from 0 to 255, not ", zeno_str_int(code)), line,
                  col);
    }
#endif /* ZENO_MINIMAL */
    zeno_stop((int)code);
}

#ifdef ZENO_RESTART_PIECE
/* `restart()` (decision 87.2): the board starts again as from its reset
 * pin, and the call never returns. A board's header does it, with the
 * line `#define ZENO_BOARD_RESTARTS` and zeno_board_restart(). The
 * simulated board has one life: it says so, unless the bench reads the
 * board, and the program ends here with 0, as `program.exit(0)` ends it.
 * This piece is written only into a program that calls it. */
#ifdef ZENO_BOARD
#ifndef ZENO_BOARD_RESTARTS
#error "this program calls `restart()`, and the board's header does not say how to start the board again: #define ZENO_BOARD_RESTARTS and write zeno_board_restart (docs/board.md)"
#define zeno_board_restart() ((void)0) /* the one error, and none after it */
#endif /* ZENO_BOARD_RESTARTS */
ZENO_NORETURN static void zeno_restart(void) {
    zeno_out_now(); /* what was printed goes first */
    zeno_board_restart();
    for (;;) {
    }
}
#else /* ZENO_BOARD */
ZENO_NORETURN static void zeno_restart(void) {
#ifdef ZENO_BENCH
    zeno_stop(0); /* the bench reads the board: nothing is printed */
#endif /* ZENO_BENCH */
    printf("restart: the simulated board has one life, so the program ends here\n");
    zeno_stop(0);
}
#endif /* ZENO_BOARD */

#endif /* ZENO_RESTART_PIECE */
#ifdef ZENO_WATCHDOG_PIECE
/* ------------------------------------------------------------ The watchdog
 *
 * `watchdog(400 ms)` starts the board's watchdog: from then on the board
 * starts again, as from its reset pin, when that long passes with no
 * feed. `dog.feed()` begins the time again. A board has one, so a
 * second call sets its time, feeds it, and gives the same; nothing stops
 * it (decision 88.1). A board's header gives it with the line
 * `#define ZENO_BOARD_WATCHDOG_LONGEST n`, the longest time it counts in
 * microseconds, and zeno_board_watchdog_start(microseconds) and
 * zeno_board_watchdog_feed(). The simulated board's counts to the end of
 * the clock. This piece is written only into a program that has one. */
#ifdef ZENO_BOARD
#ifndef ZENO_BOARD_WATCHDOG_LONGEST
#error "this program starts a watchdog, and the board's header does not say how: #define ZENO_BOARD_WATCHDOG_LONGEST and write zeno_board_watchdog_start and zeno_board_watchdog_feed (docs/board.md)"
#define ZENO_BOARD_WATCHDOG_LONGEST 1 /* the one error, and none after it */
#define zeno_board_watchdog_start(microseconds) ((void)(microseconds))
#define zeno_board_watchdog_feed() ((void)0)
#endif /* ZENO_BOARD_WATCHDOG_LONGEST */
#define ZENO_WATCHDOG_LONGEST ((int64_t)ZENO_BOARD_WATCHDOG_LONGEST)
static int64_t zeno_watchdog_time = 0;
#else /* ZENO_BOARD */
#define ZENO_WATCHDOG_LONGEST ((int64_t)4611686018427387903)
#endif /* ZENO_BOARD */

/* The time is counted in whole microseconds, rounded up as a sleep is,
 * and never below one. The value is the board's one watchdog: 0. */
static int64_t zeno_watchdog(double seconds, int line, int col) {
#ifndef ZENO_MINIMAL
#ifdef ZENO_BOARD
    if (!(seconds > 0.0 && seconds * 1e6 <= (double)ZENO_WATCHDOG_LONGEST)) {
        zeno_fail("ValueError",
                  zeno_join(4, "a watchdog's time must be above 0 s and at most ",
                            zeno_str_quantity((double)ZENO_WATCHDOG_LONGEST / 1e6, "s"), " on this board, not ",
                            zeno_str_quantity(seconds * 1000.0, "ms")),
                  line, col);
    }
#else
    /* The simulated board's counts to the end of the clock. */
    if (!(seconds > 0.0)) {
        zeno_fail("ValueError",
                  zeno_join(2, "a watchdog's time must be above 0 s, not ", zeno_str_quantity(seconds * 1000.0, "ms")),
                  line, col);
    }
#endif /* ZENO_BOARD */
#endif /* ZENO_MINIMAL */
    double whole = ceil(seconds * 1e6 - 1e-6);
    zeno_watchdog_time = !(whole >= 1.0) ? 1 : whole < (double)ZENO_WATCHDOG_LONGEST ? (int64_t)whole : ZENO_WATCHDOG_LONGEST;
#ifdef ZENO_BOARD
    zeno_board_watchdog_start((uint64_t)zeno_watchdog_time);
#else
    zeno_watchdog_begin();
#endif /* ZENO_BOARD */
    return 0;
}

static void zeno_watchdog_feed(int64_t dog) {
    (void)dog;
#ifdef ZENO_BOARD
    zeno_board_watchdog_feed();
#else
    if (zeno_watchdog_late()) zeno_watchdog_bite(); /* a late feed bites instead */
    zeno_watchdog_begin();
#endif /* ZENO_BOARD */
}

/* A watchdog as `print` shows it: `Watchdog(400 ms)`. */
static const char *zeno_str_watchdog(int64_t dog) {
    (void)dog;
    return zeno_join(3, "Watchdog(", zeno_str_quantity((double)zeno_watchdog_time / 1000.0, "ms"), ")");
}

#endif /* ZENO_WATCHDOG_PIECE */
#ifdef ZENO_FILES_LIST
/* ------------------------------------------------------------ A folder's names
 *
 * `files.list(folder)` (decision 59.20). It has a twin in builtins.rs, and
 * the two give the same answer and the same message in every case. This
 * piece is written only into a program that calls it (decision 56.19).
 *
 * A folder is read with the functions of the system: `opendir` where
 * there is POSIX (Linux, macOS), and on Windows the functions of
 * Microsoft's C library that take a name as bytes. Those turn a name into
 * bytes through the machine's code page, as `fopen` does, so a name that
 * `files.list` gives is one that `files.read` opens, and a file that
 * `files.write` made is listed by the name it was given (59.20). A name
 * that the code page cannot hold, made by another program, comes back
 * with question marks in it. A board has neither, and answers FileError,
 * as it does for a file it has no system to keep. */
#if defined(_WIN32)
#include <io.h>
#include <sys/stat.h>
#elif defined(__unix__) || defined(__APPLE__)
#include <dirent.h>
#endif

/* The names in a folder, sorted by their bytes, which for UTF-8 is the
 * order of the numbers of their characters. NULL when all went well, or
 * the message of the FileError. */
static const char *zeno_file_list(const char *folder, zeno_list **result) {
    zeno_list *names = zeno_list_new(0);
    bool good = true;
#if defined(_WIN32)
    /* `_findfirst64` is asked for every name in the folder: the folder,
     * a `/` and a `*`. With no folder at all, that would be a slash and
     * a star alone, the names at the top of the disk. */
    if (folder[0] == '\0') {
        zeno_list_drop(names);
        return zeno_join(3, "there is no folder `", folder, "`");
    }
    size_t size = strlen(folder);
    char pattern[size + 3];
    memcpy(pattern, folder, size);
    memcpy(pattern + size, "/*", 3);
    struct __finddata64_t found;
    intptr_t search = _findfirst64(pattern, &found);
    if (search == -1) {
        /* Something that is there and is not a folder that can be read,
         * or nothing at all. */
        struct _stat64 seen;
        bool there = _stat64(folder, &seen) == 0;
        zeno_list_drop(names);
        return there ? zeno_join(3, "cannot list the folder `", folder, "`") : zeno_join(3, "there is no folder `", folder, "`");
    }
    do {
        if (strcmp(found.name, ".") == 0 || strcmp(found.name, "..") == 0) continue;
        size_t length = strlen(found.name);
        if (!zeno_is_text((const unsigned char *)found.name, length)) {
            good = false;
            break;
        }
        zeno_list_append(names, (zeno_slot){.s = zeno_piece(found.name, length)});
    } while (_findnext64(search, &found) == 0);
    _findclose(search);
#elif defined(__unix__) || defined(__APPLE__)
    DIR *open = opendir(folder);
    if (open == NULL) {
        bool missing = errno == ENOENT;
        zeno_list_drop(names);
        return missing ? zeno_join(3, "there is no folder `", folder, "`") : zeno_join(3, "cannot list the folder `", folder, "`");
    }
    struct dirent *entry;
    while ((entry = readdir(open)) != NULL) {
        const char *name = entry->d_name;
        if (strcmp(name, ".") == 0 || strcmp(name, "..") == 0) continue;
        size_t length = strlen(name);
        if (!zeno_is_text((const unsigned char *)name, length)) {
            good = false;
            break;
        }
        zeno_list_append(names, (zeno_slot){.s = zeno_piece(name, length)});
    }
    (void)closedir(open);
#else
    good = false;
#endif
    if (!good) {
#ifdef ZENO_NO_COLLECTOR
        zeno_list_drop_text(names);
#endif /* ZENO_NO_COLLECTOR */
#if defined(_WIN32) || defined(__unix__) || defined(__APPLE__)
        return zeno_join(3, "the folder `", folder, "` holds a name that is not text");
#else
        return zeno_join(3, "cannot list the folder `", folder, "`");
#endif
    }
    zeno_list_sort(names, 2);
    *result = names;
    return NULL;
}

#ifndef ZENO_FIRMWARE

static zeno_list *zeno_files_list(const char *folder, int line, int col) {
    zeno_list *names = NULL;
    zeno_file_done(zeno_file_list(folder, &names), line, col);
    return names != NULL ? names : zeno_list_new(0);
}

#else /* ZENO_FIRMWARE */

static bool zeno_files_list(const char *folder, int line, int col, zeno_list **result) {
    return zeno_file_done(zeno_file_list(folder, result), line, col);
}

#endif /* ZENO_FIRMWARE */

#endif /* ZENO_FILES_LIST */
#ifdef ZENO_FILES_MAKE_FOLDER
/* ------------------------------------------------------------- Making a folder
 *
 * `files.make_folder(path)` (decision 59.21), with its twin in
 * builtins.rs. This piece is written only into a program that calls it
 * (decision 56.19). */
#if defined(_WIN32)
#include <direct.h>
#include <sys/stat.h>
#elif defined(__unix__) || defined(__APPLE__)
#include <sys/stat.h>
#endif

/* Is there a folder at `path`? On Windows the path goes through the
 * code page, as it does for `fopen` and `files.list` (59.20). */
static bool zeno_is_folder(const char *path) {
#if defined(_WIN32)
    struct _stat64 seen;
    return path[0] != '\0' && _stat64(path, &seen) == 0 && (seen.st_mode & _S_IFDIR) != 0;
#elif defined(__unix__) || defined(__APPLE__)
    struct stat seen;
    return stat(path, &seen) == 0 && S_ISDIR(seen.st_mode);
#else
    (void)path;
    return false;
#endif
}

/* The folder, and every folder above it that is not there yet. It worked
 * if there is a folder at `path` at the end, whatever stood in the way. */
static const char *zeno_file_make_folder(const char *path) {
#if defined(_WIN32) || defined(__unix__) || defined(__APPLE__)
    size_t size = strlen(path);
    char part[size + 1];
    for (size_t i = 1; i <= size; i++) {
        if (i < size && path[i] != '/' && path[i] != '\\') continue;
        memcpy(part, path, i);
        part[i] = '\0';
#if defined(_WIN32)
        (void)_mkdir(part);
#else
        (void)mkdir(part, 0777);
#endif
    }
#endif
    return zeno_is_folder(path) ? NULL : zeno_join(3, "cannot make the folder `", path, "`");
}

#ifndef ZENO_FIRMWARE

static void zeno_files_make_folder(const char *path, int line, int col) {
    zeno_file_done(zeno_file_make_folder(path), line, col);
}

#else /* ZENO_FIRMWARE */

static bool zeno_files_make_folder(const char *path, int line, int col) {
    return zeno_file_done(zeno_file_make_folder(path), line, col);
}

#endif /* ZENO_FIRMWARE */

#endif /* ZENO_FILES_MAKE_FOLDER */
#ifdef ZENO_FILES_PIECES
/* ---------------------------------------------------------- A file in pieces
 *
 * What a `files.Reader` and a `files.Writer` of library/files.zeno are made
 * of (decision 59.6): a file opened once, read a line or a few bytes at a
 * time, or written a piece at a time, and closed by the `release` of its
 * object. Each function has a twin in builtins.rs, with the same answers
 * and the same messages. This piece is written only into a program that
 * reads or writes a file in pieces (decision 56.19).
 *
 * The number a Zeno program keeps for the open file is the address of its
 * `FILE`, and only library/files.zeno ever holds it: no program can make
 * one up. A file is opened as bytes ("rb", "wb", "ab"), so that a line end
 * is what Zeno says it is (6.17) on every system. A board with no file
 * system cannot open one, and says FileError, as it does for `files.read`. */

static FILE *zeno_open_file(int64_t file) {
    return (FILE *)(intptr_t)file;
}

/* Open `path` to read (0), to write from empty (1), or to add to its end
 * (2). NULL when all went well, or the message of the FileError. */
static const char *zeno_file_handle_open(const char *path, int64_t how, int64_t *result) {
    FILE *file;
    if (how == 0) {
        int at = zeno_file_at(path);
        if (at == 0) return zeno_join(3, "there is no file `", path, "`");
        file = at == 1 ? fopen(path, "rb") : NULL;
        if (file == NULL) return zeno_join(3, "cannot read `", path, "`");
    } else {
        file = fopen(path, how == 2 ? "ab" : "wb");
        if (file == NULL) return zeno_join(3, "cannot write `", path, "`");
    }
    *result = (int64_t)(intptr_t)file;
    return NULL;
}

/* The next line, without its line end, or NULL (`none`) after the last.
 * A "\r" just before the "\n" goes with it, as in `lines()`; one anywhere
 * else stays. The line grows as `input()`'s does: in the text room with
 * no collector, so that one longer than the room stops with the room's
 * own message, and in a block that doubles with one. */
static const char *zeno_file_handle_line(int64_t handle, const char *path, const char **result) {
    FILE *file = zeno_open_file(handle);
    /* The end is where the file ends now: a stream remembers that it met
     * the end, and would give nothing written there since (59.6). */
    clearerr(file);
    char *line = NULL;
    size_t used = 0;
    size_t room = 0;
    bool carriage = false; /* a "\r" is held back until the next byte is seen */
    bool got = false;      /* was there anything at all, even an empty line? */
    for (;;) {
        int c = getc(file);
        if (c == '\n') {
            got = true;
            break;
        }
        if (carriage) {
            zeno_line_add(&line, &used, &room, '\r');
            carriage = false;
        }
        if (c == EOF) {
            if (ferror(file)) return zeno_join(3, "cannot read `", path, "`");
            break;
        }
        got = true;
        if (c == '\r') {
            carriage = true;
        } else {
            zeno_line_add(&line, &used, &room, (char)c);
        }
    }
    if (!got) {
        *result = NULL;
        return NULL;
    }
    if (!zeno_is_text((const unsigned char *)line, used)) return zeno_join(3, "`", path, "` does not hold text");
    zeno_line_add(&line, &used, &room, '\0');
    *result = line;
    return NULL;
}

/* Up to `count` bytes as a new list[u8]: fewer at the end, none after it.
 * The list has room for what is left of the file, and no more, so a large
 * count asks for no more memory than the file holds. */
static const char *zeno_file_handle_bytes(int64_t handle, const char *path, int64_t count, zeno_list **result) {
    FILE *file = zeno_open_file(handle);
    int64_t want = count < 0 ? 0 : count;
    clearerr(file);
    long here = ftell(file);
    if (here >= 0 && fseek(file, 0, SEEK_END) == 0) {
        long end = ftell(file);
        if (fseek(file, here, SEEK_SET) != 0) return zeno_join(3, "cannot read `", path, "`");
        if (end >= here && (int64_t)(end - here) < want) want = (int64_t)(end - here);
    }
    zeno_list *bytes = zeno_bytes_new(want);
    size_t got = want > 0 ? fread(bytes->items, 1, (size_t)want, file) : 0;
    if (got < (size_t)want && ferror(file)) {
        zeno_list_drop(bytes);
        return zeno_join(3, "cannot read `", path, "`");
    }
    bytes->len = (int64_t)got;
    *result = bytes;
    return NULL;
}

/* Bytes handed to the system before giving back: a full disk is an error
 * at the `write` that met it, and the close loses nothing (59.6). */
static const char *zeno_file_handle_put(int64_t handle, const char *path, const void *data, size_t size) {
    FILE *file = zeno_open_file(handle);
    bool good = (size == 0 || fwrite(data, 1, size, file) == size) && fflush(file) == 0;
    return good ? NULL : zeno_join(3, "cannot write `", path, "`");
}

/* `files.handle_close(file)`: called once, by `release`. */
static void zeno_files_handle_close(int64_t handle) {
    (void)fclose(zeno_open_file(handle));
}

#ifndef ZENO_FIRMWARE

static int64_t zeno_files_handle_open(const char *path, int64_t how, int line, int col) {
    int64_t file = 0;
    zeno_file_done(zeno_file_handle_open(path, how, &file), line, col);
    return file;
}

static const char *zeno_files_handle_line(int64_t file, const char *path, int line, int col) {
    const char *text = NULL;
    zeno_file_done(zeno_file_handle_line(file, path, &text), line, col);
    return text;
}

static zeno_list *zeno_files_handle_bytes(int64_t file, const char *path, int64_t count, int line, int col) {
    zeno_list *bytes = NULL;
    zeno_file_done(zeno_file_handle_bytes(file, path, count, &bytes), line, col);
    return bytes != NULL ? bytes : zeno_bytes_new(0);
}

static void zeno_files_handle_write(int64_t file, const char *path, const char *text, int line, int col) {
    zeno_file_done(zeno_file_handle_put(file, path, text, strlen(text)), line, col);
}

static void zeno_files_handle_write_bytes(int64_t file, const char *path, zeno_list *bytes, int line, int col) {
    zeno_file_done(zeno_file_handle_put(file, path, bytes->items, (size_t)bytes->len), line, col);
}

#else /* ZENO_FIRMWARE */

static bool zeno_files_handle_open(const char *path, int64_t how, int line, int col, int64_t *result) {
    return zeno_file_done(zeno_file_handle_open(path, how, result), line, col);
}

static bool zeno_files_handle_line(int64_t file, const char *path, int line, int col, const char **result) {
    return zeno_file_done(zeno_file_handle_line(file, path, result), line, col);
}

static bool zeno_files_handle_bytes(int64_t file, const char *path, int64_t count, int line, int col, zeno_list **result) {
    return zeno_file_done(zeno_file_handle_bytes(file, path, count, result), line, col);
}

static bool zeno_files_handle_write(int64_t file, const char *path, const char *text, int line, int col) {
    return zeno_file_done(zeno_file_handle_put(file, path, text, strlen(text)), line, col);
}

static bool zeno_files_handle_write_bytes(int64_t file, const char *path, zeno_list *bytes, int line, int col) {
    return zeno_file_done(zeno_file_handle_put(file, path, bytes->items, (size_t)bytes->len), line, col);
}

#endif /* ZENO_FIRMWARE */

#endif /* ZENO_FILES_PIECES */
/* `program.environment(name)`: a copy of what the environment says,
 * or NULL, which is `none`. The copy is the program's to keep: the
 * environment's own text can change under it. */
static const char *zeno_program_environment(const char *name) {
#ifdef _WIN32
    /* On Windows `getenv` hands a value over in the machine's code page,
     * as `main` does the command line (above): a word in Tamil arrives
     * as question marks. Windows itself keeps the environment whole, in
     * UTF-16, so it is asked, and the answer is turned into UTF-8. The
     * functions are declared by hand for the reason `Sleep` is, and
     * here, so that a build that keeps only the functions a program
     * uses keeps them with this one. */
    __declspec(dllimport) int __stdcall MultiByteToWideChar(unsigned int page, unsigned long flags, const char *bytes,
                                                        int length, wchar_t *wide, int room);
    __declspec(dllimport) unsigned long __stdcall GetEnvironmentVariableW(const wchar_t *name, wchar_t *value,
                                                                      unsigned long room);
    __declspec(dllimport) int __stdcall WideCharToMultiByte(unsigned int page, unsigned long flags, const wchar_t *wide,
                                                        int wide_length, char *bytes, int room, const char *instead,
                                                        int *used_instead);
    int name_room = MultiByteToWideChar(65001, 0, name, -1, NULL, 0);
    if (name_room > 0) {
        wchar_t wide_name[name_room];
        MultiByteToWideChar(65001, 0, name, -1, wide_name, name_room);
        /* Asked with no room, it says how much room the value needs,
         * the zero at its end included, or 0: there is no such name. */
        unsigned long room = GetEnvironmentVariableW(wide_name, NULL, 0);
        if (room == 0) return NULL;
        wchar_t wide[room];
        wide[0] = 0;
        if (GetEnvironmentVariableW(wide_name, wide, room) >= room) return NULL;
        int bytes = WideCharToMultiByte(65001, 0, wide, -1, NULL, 0, NULL, NULL);
        if (bytes < 1) bytes = 1;
        char text[bytes];
        text[0] = '\0';
        WideCharToMultiByte(65001, 0, wide, -1, text, bytes, NULL, NULL);
        return zeno_copy(text, strlen(text));
    }
#endif
    const char *value = getenv(name);
    if (value == NULL) return NULL;
    return zeno_copy(value, strlen(value));
}

/* `program.warn(text)`: one line on the error stream, after what was
 * printed so far, so that the two keep their order on a screen. */
static void zeno_program_warn(const char *text) {
    zeno_say(text, strlen(text));
    zeno_say("\n", 1);
}

/* --------------------------------------------------- Values that may be none
 *
 * `str or none` and the other kinds that are already pointers need no extra
 * room: the pointer is NULL when there is nothing. A number or a bool has no
 * spare value to mean "nothing", so it travels with a flag beside it.
 */

typedef struct {
    bool present;
    int64_t value;
} zeno_opt_int;

typedef struct {
    bool present;
    double value;
} zeno_opt_float;

typedef struct {
    bool present;
    bool value;
} zeno_opt_bool;

/* What `find` found: a position, or `none` where the runtime answered -1. */
static zeno_opt_int zeno_found(int64_t at) {
    return (zeno_opt_int){at >= 0, at >= 0 ? at : 0};
}

/* A list gives every item one slot, which is too small for a number and its
 * flag together. So in a list, a number that may be `none` is kept as a
 * pointer: NULL for `none`, or the address of a copy of the number. */

static void *zeno_box_int(zeno_opt_int value) {
    if (!value.present) return NULL;
    int64_t *box = (int64_t *)zeno_alloc_text(sizeof(int64_t));
    *box = value.value;
    return box;
}

static zeno_opt_int zeno_unbox_int(const void *box) {
    return box == NULL ? (zeno_opt_int){false, 0} : (zeno_opt_int){true, *(const int64_t *)box};
}

static void *zeno_box_float(zeno_opt_float value) {
    if (!value.present) return NULL;
    double *box = (double *)zeno_alloc_text(sizeof(double));
    *box = value.value;
    return box;
}

static zeno_opt_float zeno_unbox_float(const void *box) {
    return box == NULL ? (zeno_opt_float){false, 0.0} : (zeno_opt_float){true, *(const double *)box};
}

static void *zeno_box_bool(zeno_opt_bool value) {
    if (!value.present) return NULL;
    bool *box = (bool *)zeno_alloc_text(sizeof(bool));
    *box = value.value;
    return box;
}

static zeno_opt_bool zeno_unbox_bool(const void *box) {
    return box == NULL ? (zeno_opt_bool){false, false} : (zeno_opt_bool){true, *(const bool *)box};
}
#ifdef ZENO_FLOAT_READ

/* `float.read(text)` (113): what `float(text)` gives, or `none`. */
static bool zeno_float_read_at(const char *text, double *result) {
    return zeno_read_float(text, result);
}

static zeno_opt_float zeno_float_read(const char *text) {
    double x = 0;
    bool read = zeno_float_read_at(text, &x);
    return (zeno_opt_float){read, x};
}
#endif /* ZENO_FLOAT_READ */
#ifdef ZENO_FLOAT_BITS

/* `f32.bits(x)`, `f32.from_bits(n)`, `float.bits(x)` and
 * `float.from_bits(n)` (120): a number as the bits IEEE 754 keeps it in,
 * and back, through `memcpy`, which is the one way C promises. Every NaN's
 * bits are the one quiet NaN, as in every engine (120.3). */
static int64_t zeno_f32_bits(float x) {
    uint32_t n;
    if (x != x) return INT64_C(0x7fc00000);
    memcpy(&n, &x, sizeof n);
    return (int64_t)n;
}

static float zeno_f32_from_bits(int64_t n) {
    uint32_t bits = (uint32_t)n;
    float x;
    memcpy(&x, &bits, sizeof x);
    return x;
}

static uint64_t zeno_float_bits(double x) {
    uint64_t n;
    if (x != x) return UINT64_C(0x7ff8000000000000);
    memcpy(&n, &x, sizeof n);
    return n;
}

static double zeno_float_from_bits(uint64_t n) {
    double x;
    memcpy(&x, &n, sizeof x);
    return x;
}
#endif /* ZENO_FLOAT_BITS */
#ifdef ZENO_INT_READ

/* `int.read(text)` and `int.read(text, base = 16)` (113): the number, or
 * `false` where `int( )` would raise a ValueError, and for a base worked
 * out as the program runs that is not 2, 10 or 16. Base 10 is what
 * `int(text)` reads; the others are read as `int(text, base = 16)` reads
 * them, by the piece ZENO_INT_BASE, which a program that reads an int this
 * way has too. */
static bool zeno_int_read_at(const char *text, int64_t base, int64_t *result) {
    if (base == 10) return zeno_read_int(text, result);
    if (base != 2 && base != 16) return false;
    return zeno_read_int_base(text, base, result);
}

static zeno_opt_int zeno_int_read(const char *text, int64_t base) {
    int64_t n = 0;
    bool read = zeno_int_read_at(text, base, &n);
    return (zeno_opt_int){read, n};
}
#endif /* ZENO_INT_READ */

/* -------------------------------------------------------------------- Dicts
 *
 * A dict keeps its keys in one list and its values in another, side by
 * side, in the order the keys were put in: values->items[i] belongs to
 * keys->items[i]. That order is what a loop walks and what `print` shows.
 *
 * Finding a key by walking the list would take longer the bigger the dict
 * got. So beside the two lists there is an index: a table of positions
 * with at least twice as many places as there are keys. A key's hash (a
 * number worked out from the key) says where in the table to start
 * looking. From there the search steps forward until it meets the key or
 * an empty place. With the table at most half full that is a step or two
 * on average, whether the dict holds ten keys or ten thousand.
 *
 *     keys     "Ada"   "Alan"   "Grace"
 *     values    36      41       45
 *     index    [0, 3, 0, 0, 1, 0, 2, 0]     a place holds position + 1,
 *                                           and 0 means "empty"
 *
 * The dict knows what its keys and its values are ('s' text, 'i' whole
 * number, 'f' float, 'b' bool), so it can compare and show them itself.
 *
 * With no collector the dict has a copy of its own of every key and
 * value that is text, like a list of text, and frees them when it ends
 * (zeno_dict_drop). A value arrives already copied by whoever stores it,
 * exactly as an item arrives at a list. A key is copied here, and only
 * when it is new: storing under a key the dict already has needs no
 * second copy. */

typedef struct {
    zeno_list *keys;
    zeno_list *values;
    int64_t *index; /* position + 1 of a key in `keys`, or 0 for an empty place */
    int64_t room;   /* how many places `index` has: 0, or a power of two */
    char key_kind;
    char value_kind;
} zeno_dict;

static zeno_dict *zeno_dict_new(int key_kind, int value_kind) {
    zeno_dict *dict = (zeno_dict *)zeno_alloc(sizeof(zeno_dict));
    dict->keys = zeno_list_new(0);
    dict->values = zeno_list_new(0);
    dict->index = NULL;
    dict->room = 0;
    dict->key_kind = (char)key_kind;
    dict->value_kind = (char)value_kind;
    return dict;
}

/* `[:]` is made before the place it arrives at has said what it will
 * hold. This is that place saying so. */
static zeno_dict *zeno_dict_kinds(zeno_dict *dict, int key_kind, int value_kind) {
    dict->key_kind = (char)key_kind;
    dict->value_kind = (char)value_kind;
    return dict;
}

static uint64_t zeno_dict_hash(const zeno_dict *dict, zeno_slot key) {
    if (dict->key_kind == 's') {
        /* FNV-1a: fold in one byte at a time, multiplying by a prime in
         * between so that every byte ends up changing every bit. */
        uint64_t hash = UINT64_C(14695981039346656037);
        for (const unsigned char *p = (const unsigned char *)key.s; *p != '\0'; p++) {
            hash = (hash ^ *p) * UINT64_C(1099511628211);
        }
        return hash;
    }
    /* Whole numbers are often 1, 2, 3 or multiples of something. One
     * multiplication by a big odd number spreads them over the table. */
    uint64_t hash = (uint64_t)key.i * UINT64_C(0x9E3779B97F4A7C15);
    return hash ^ (hash >> 32);
}

static bool zeno_dict_same_key(const zeno_dict *dict, zeno_slot a, zeno_slot b) {
    return dict->key_kind == 's' ? strcmp(a.s, b.s) == 0 : a.i == b.i;
}

/* The place in the index that holds `key`, or the empty place where it
 * would go. The index must have room (it is never full, so this ends). */
static int64_t zeno_dict_place(const zeno_dict *dict, zeno_slot key) {
    uint64_t mask = (uint64_t)dict->room - 1;
    uint64_t place = zeno_dict_hash(dict, key) & mask;
    while (dict->index[place] != 0 &&
           !zeno_dict_same_key(dict, dict->keys->items[dict->index[place] - 1], key)) {
        place = (place + 1) & mask;
    }
    return (int64_t)place;
}

/* Where `key` is in the two lists, or -1 if the dict does not have it. */
static int64_t zeno_dict_find(zeno_dict *dict, zeno_slot key) {
    if (dict->room == 0) return -1;
    return dict->index[zeno_dict_place(dict, key)] - 1;
}

/* Write the index again from the list of keys, with `room` places. */
static void zeno_dict_index(zeno_dict *dict, int64_t room) {
    if (room != dict->room) {
        zeno_free(dict->index);
        dict->index = (int64_t *)zeno_alloc((size_t)room * sizeof(int64_t));
        dict->room = room;
    }
    if (room > 0) memset(dict->index, 0, (size_t)room * sizeof(int64_t));
    for (int64_t i = 0; i < dict->keys->len; i++) {
        dict->index[zeno_dict_place(dict, dict->keys->items[i])] = i + 1;
    }
}

/* `dict[key] = value`. A key the dict has gets the new value and stays
 * where it is in the order. A new key goes at the end. */
static void zeno_dict_set(zeno_dict *dict, zeno_slot key, zeno_slot value) {
    int64_t at = zeno_dict_find(dict, key);
    if (at >= 0) {
#ifdef ZENO_NO_COLLECTOR
        if (dict->value_kind == 's') zeno_text_drop(dict->values->items[at].s);
#endif /* ZENO_NO_COLLECTOR */
        dict->values->items[at] = value;
        return;
    }
#ifdef ZENO_NO_COLLECTOR
    if (dict->key_kind == 's') key.s = zeno_text_keep(key.s);
#endif /* ZENO_NO_COLLECTOR */
    zeno_list_append(dict->keys, key);
    zeno_list_append(dict->values, value);
    if (dict->keys->len * 2 > dict->room) {
        /* More than half full: twice the places, and every key finds
         * its place again. */
        zeno_dict_index(dict, dict->room == 0 ? 8 : dict->room * 2);
    } else {
        dict->index[zeno_dict_place(dict, key)] = dict->keys->len;
    }
}

/* `["Ada": 36, "Alan": 41]`: `count` keys, each followed by its value. */
static zeno_dict *zeno_dict_of(int key_kind, int value_kind, int count, ...) {
    zeno_dict *dict = zeno_dict_new(key_kind, value_kind);
    va_list entries;
    va_start(entries, count);
    for (int i = 0; i < count; i++) {
        zeno_slot key = va_arg(entries, zeno_slot);
        zeno_slot value = va_arg(entries, zeno_slot);
        zeno_dict_set(dict, key, value);
    }
    va_end(entries);
    return dict;
}

/* One key or value as `print` shows it inside a dict. */
static const char *zeno_dict_show(char kind, zeno_slot item) {
    switch (kind) {
    case 's': return zeno_repr_str(item.s);
    case 'f': return zeno_str_float(item.f);
    case 'b': return zeno_str_bool(item.b);
    default: return zeno_str_int(item.i);
    }
}

ZENO_NORETURN static void zeno_dict_no_key(zeno_dict *dict, zeno_slot key, int line, int col) {
    zeno_fail("KeyError", zeno_join(2, "this dict has no key ", zeno_dict_show(dict->key_kind, key)), line, col);
}

/* `dict[key]`. Asking for a key that is not there is a KeyError, as a
 * position that is not in a list is an IndexError. */
static zeno_slot zeno_dict_at(zeno_dict *dict, zeno_slot key, int line, int col) {
    int64_t at = zeno_dict_find(dict, key);
#ifndef ZENO_MINIMAL
    if (at < 0) zeno_dict_no_key(dict, key, line, col);
#endif /* ZENO_MINIMAL */
    return dict->values->items[at];
}

/* The value at a position that zeno_dict_find gave, and a slot of zeros
 * where it gave -1. `dict.get(key)` is built from the two. */
static zeno_slot zeno_dict_value(zeno_dict *dict, int64_t at) {
    zeno_slot nothing;
    memset(&nothing, 0, sizeof nothing);
    return at < 0 ? nothing : dict->values->items[at];
}

/* `dict.get(key, instead)`. */
static zeno_slot zeno_dict_get(zeno_dict *dict, zeno_slot key, zeno_slot instead) {
    int64_t at = zeno_dict_find(dict, key);
    return at < 0 ? instead : dict->values->items[at];
}

/* `dict.get(key)` where the values are numbers or bools: the value and a
 * flag that says whether there was one. */
static zeno_opt_int zeno_dict_get_int(zeno_dict *dict, zeno_slot key) {
    int64_t at = zeno_dict_find(dict, key);
    return at < 0 ? (zeno_opt_int){false, 0} : (zeno_opt_int){true, dict->values->items[at].i};
}

static zeno_opt_float zeno_dict_get_float(zeno_dict *dict, zeno_slot key) {
    int64_t at = zeno_dict_find(dict, key);
    return at < 0 ? (zeno_opt_float){false, 0.0} : (zeno_opt_float){true, dict->values->items[at].f};
}

static zeno_opt_bool zeno_dict_get_bool(zeno_dict *dict, zeno_slot key) {
    int64_t at = zeno_dict_find(dict, key);
    return at < 0 ? (zeno_opt_bool){false, false} : (zeno_opt_bool){true, dict->values->items[at].b};
}

/* The same where the values are text: NULL is `none`. */
static const char *zeno_dict_get_str(zeno_dict *dict, zeno_slot key) {
    int64_t at = zeno_dict_find(dict, key);
    return at < 0 ? NULL : dict->values->items[at].s;
}

/* `dict.pop(key)`: the key and its value leave the dict, and the value is
 * the answer. Everything after them moves down one place, so the index
 * is written again. With no collector the value's text now belongs to
 * whoever asked (the compiled program wraps this in zeno_text_take). */
static zeno_slot zeno_dict_pop(zeno_dict *dict, zeno_slot key, int line, int col) {
    int64_t at = zeno_dict_find(dict, key);
#ifndef ZENO_MINIMAL
    if (at < 0) zeno_dict_no_key(dict, key, line, col);
#endif /* ZENO_MINIMAL */
    zeno_slot gone = zeno_list_pop_at(dict->keys, at, line, col);
    zeno_slot value = zeno_list_pop_at(dict->values, at, line, col);
#ifdef ZENO_NO_COLLECTOR
    if (dict->key_kind == 's') zeno_text_drop(gone.s);
#else /* ZENO_NO_COLLECTOR */
    (void)gone;
#endif /* ZENO_NO_COLLECTOR */
    zeno_dict_index(dict, dict->room);
    return value;
}

/* `dict.keys()` and `dict.values()`: a new list, which is the caller's.
 * It is also what a `for` loop over a dict walks, so the body of the
 * loop can add to the dict or take from it without confusing the loop. */
static zeno_list *zeno_dict_keys(zeno_dict *dict) {
    zeno_list *keys = zeno_list_copy(dict->keys);
#ifdef ZENO_NO_COLLECTOR
    if (dict->key_kind == 's') zeno_list_keep_text(keys);
#endif /* ZENO_NO_COLLECTOR */
    return keys;
}

static zeno_list *zeno_dict_values(zeno_dict *dict) {
    zeno_list *values = zeno_list_copy(dict->values);
#ifdef ZENO_NO_COLLECTOR
    if (dict->value_kind == 's') zeno_list_keep_text(values);
#endif /* ZENO_NO_COLLECTOR */
    return values;
}

/* `dict.clear()`: the dict holds nothing, and keeps its room. */
static void zeno_dict_clear(zeno_dict *dict) {
#ifdef ZENO_NO_COLLECTOR
    for (int64_t i = 0; i < dict->keys->len; i++) {
        if (dict->key_kind == 's') zeno_text_drop(dict->keys->items[i].s);
        if (dict->value_kind == 's') zeno_text_drop(dict->values->items[i].s);
    }
#endif /* ZENO_NO_COLLECTOR */
    zeno_list_clear(dict->keys);
    zeno_list_clear(dict->values);
    if (dict->room > 0) memset(dict->index, 0, (size_t)dict->room * sizeof(int64_t));
}

/* The end of a dict that has one owner: its owner's block is over, or its
 * owner was given another. NULL means the owner had already given the
 * dict away, and there is nothing to do. */
static void zeno_dict_drop(zeno_dict *dict) {
    if (dict == NULL) return;
    zeno_dict_clear(dict);
    zeno_list_drop(dict->keys);
    zeno_list_drop(dict->values);
    zeno_free(dict->index);
    zeno_free(dict);
}

/* A dict as `print` shows it, which is also how it is written:
 * `["Ada": 36, "Alan": 41]`, and `[:]` when it holds nothing. */
static const char *zeno_dict_str_with(zeno_dict *dict, const char *(*show)(zeno_slot));

static const char *zeno_dict_str(zeno_dict *dict) {
    return zeno_dict_str_with(dict, NULL);
}

/* The same for a dict whose values the runtime cannot show by itself:
 * a list, an object, another dict. `show` is a function the compiler
 * wrote that shows one of them. */
static const char *zeno_dict_str_with(zeno_dict *dict, const char *(*show)(zeno_slot)) {
    if (dict->keys->len == 0) return "[:]";
#ifdef ZENO_NO_COLLECTOR
    size_t start = zeno_text_top;
#endif /* ZENO_NO_COLLECTOR */
    const char *text = "[";
    for (int64_t i = 0; i < dict->keys->len; i++) {
        text = zeno_join(3, text, i > 0 ? ", " : "", zeno_dict_show(dict->key_kind, dict->keys->items[i]));
        zeno_slot value = dict->values->items[i];
        text = zeno_join(3, text, ": ", show != NULL ? show(value) : zeno_dict_show(dict->value_kind, value));
#ifdef ZENO_NO_COLLECTOR
        text = zeno_text_settle(start, text);
#endif /* ZENO_NO_COLLECTOR */
    }
    text = zeno_join(2, text, "]");
#ifdef ZENO_NO_COLLECTOR
    text = zeno_text_settle(start, text);
#endif /* ZENO_NO_COLLECTOR */
    return text;
}

/* Two dicts are equal when they have the same keys with the same values.
 * The order the keys were put in does not count. */
static bool zeno_dict_eq_with(zeno_dict *a, zeno_dict *b, bool (*same_value)(zeno_slot, zeno_slot));

static bool zeno_dict_eq(zeno_dict *a, zeno_dict *b) {
    return zeno_dict_eq_with(a, b, NULL);
}

/* The same for values the runtime cannot compare by itself: `same_value`
 * is a function the compiler wrote that compares two of them. */
static bool zeno_dict_eq_with(zeno_dict *a, zeno_dict *b, bool (*same_value)(zeno_slot, zeno_slot)) {
    if (a->keys->len != b->keys->len) return false;
    for (int64_t i = 0; i < a->keys->len; i++) {
        int64_t at = zeno_dict_find(b, a->keys->items[i]);
        if (at < 0) return false;
        zeno_slot x = a->values->items[i];
        zeno_slot y = b->values->items[at];
        bool same;
        if (same_value != NULL) {
            if (!same_value(x, y)) return false;
            continue;
        }
        switch (a->value_kind) {
        case 's': same = strcmp(x.s, y.s) == 0; break;
        case 'f': same = x.f == y.f; break;
        case 'b': same = x.b == y.b; break;
        default: same = x.i == y.i; break;
        }
        if (!same) return false;
    }
    return true;
}

/* A variable that other code can change may have become `none` again since
 * it was checked. These look once more before the value is used. */
#ifndef ZENO_MINIMAL
ZENO_NORETURN static void zeno_gone(int line, int col) {
    zeno_bug("this was checked with `is not none`, but it has been set to `none` since", line, col);
}
#endif /* ZENO_MINIMAL */

static void *zeno_still(const void *pointer, int line, int col) {
#ifndef ZENO_MINIMAL
    if (pointer == NULL) zeno_gone(line, col);
#endif /* ZENO_MINIMAL */
    return (void *)pointer;
}

static int64_t zeno_still_int(zeno_opt_int value, int line, int col) {
#ifndef ZENO_MINIMAL
    if (!value.present) zeno_gone(line, col);
#endif /* ZENO_MINIMAL */
    return value.value;
}

static double zeno_still_float(zeno_opt_float value, int line, int col) {
#ifndef ZENO_MINIMAL
    if (!value.present) zeno_gone(line, col);
#endif /* ZENO_MINIMAL */
    return value.value;
}

static bool zeno_still_bool(zeno_opt_bool value, int line, int col) {
#ifndef ZENO_MINIMAL
    if (!value.present) zeno_gone(line, col);
#endif /* ZENO_MINIMAL */
    return value.value;
}
#ifdef ZENO_JSON_WRITE

/* `json.write(value)` in a build (decision 97). The compiler writes one
 * function for each type that is written, which goes over the value
 * twice: first it only counts the bytes (`out` is NULL), then it writes
 * them into text of that size, taken once. Each of these gives how many
 * bytes it wrote, or would write. */

static bool zeno_json_bad;
static double zeno_json_bad_number;

static char *zeno_json_after(char *out, int64_t n) {
    return out == NULL ? NULL : out + n;
}

static int64_t zeno_json_put(char *out, const char *text, int64_t length) {
    if (out != NULL) memcpy(out, text, (size_t)length);
    return length;
}

static int64_t zeno_json_put_words(char *out, const char *text) {
    return zeno_json_put(out, text, (int64_t)strlen(text));
}

static int64_t zeno_json_put_bool(char *out, bool b) {
    return b ? zeno_json_put(out, "true", 4) : zeno_json_put(out, "false", 5);
}

static int64_t zeno_json_put_int(char *out, int64_t n) {
    char buffer[24];
    char *end = buffer + sizeof buffer, *p = end;
    uint64_t u = n < 0 ? 0 - (uint64_t)n : (uint64_t)n;
    do {
        *--p = (char)('0' + u % 10);
        u /= 10;
    } while (u != 0);
    if (n < 0) *--p = '-';
    return zeno_json_put(out, p, (int64_t)(end - p));
}

/* An inf or a NaN has no JSON to be. The first one met is kept, and
 * `zeno_json_room` says so once the counting is done. */
static int64_t zeno_json_unwritten(double x) {
    if (!zeno_json_bad) {
        zeno_json_bad = true;
        zeno_json_bad_number = x;
    }
    return 0;
}

static int64_t zeno_json_put_float(char *out, double x) {
    char buffer[64];
    if (x != x || x == INFINITY || x == -INFINITY) return zeno_json_unwritten(x);
    return zeno_json_put_words(out, zeno_float_text(x, buffer));
}

static int64_t zeno_json_put_f32(char *out, float x) {
    char buffer[64];
    if (x != x || x == INFINITY || x == -INFINITY) return zeno_json_unwritten(x);
    return zeno_json_put_words(out, zeno_f32_text(x, buffer));
}

/* Text in quotes, with `"`, `\` and the control characters marked, and
 * all else as it is. */
static int64_t zeno_json_put_text(char *out, const char *text) {
    static const char hex[] = "0123456789abcdef";
    int64_t n = zeno_json_put(out, "\"", 1);
    for (const unsigned char *c = (const unsigned char *)text; *c != 0; c++) {
        char *at = zeno_json_after(out, n);
        switch (*c) {
        case '"': n += zeno_json_put(at, "\\\"", 2); break;
        case '\\': n += zeno_json_put(at, "\\\\", 2); break;
        case '\n': n += zeno_json_put(at, "\\n", 2); break;
        case '\r': n += zeno_json_put(at, "\\r", 2); break;
        case '\t': n += zeno_json_put(at, "\\t", 2); break;
        default:
            if (*c < 0x20) {
                char marked[6] = {'\\', 'u', '0', '0', hex[*c >> 4], hex[*c & 15]};
                n += zeno_json_put(at, marked, 6);
            } else {
                n += zeno_json_put(at, (const char *)c, 1);
            }
        }
    }
    return n + zeno_json_put(zeno_json_after(out, n), "\"", 1);
}

/* A list, each item by the function the compiler wrote for its type. */
static int64_t zeno_json_put_list(char *out, zeno_list *list, int64_t (*item)(char *, zeno_slot)) {
    int64_t n = zeno_json_put(out, "[", 1);
    for (int64_t i = 0; i < list->len; i++) {
        if (i > 0) n += zeno_json_put(zeno_json_after(out, n), ",", 1);
        n += item(zeno_json_after(out, n), list->items[i]);
    }
    return n + zeno_json_put(zeno_json_after(out, n), "]", 1);
}

/* A list of bytes, which keeps one byte an item. */
static int64_t zeno_json_put_bytes(char *out, zeno_list *list) {
    int64_t n = zeno_json_put(out, "[", 1);
    for (int64_t i = 0; i < list->len; i++) {
        if (i > 0) n += zeno_json_put(zeno_json_after(out, n), ",", 1);
        n += zeno_json_put_int(zeno_json_after(out, n), ZENO_BYTES(list)[i]);
    }
    return n + zeno_json_put(zeno_json_after(out, n), "]", 1);
}

/* A list of sized numbers each kept at its size (113): `code` says which,
 * as zeno_small_slot is told. */
static int64_t zeno_json_put_small(char *out, zeno_list *list, int code) {
    int64_t n = zeno_json_put(out, "[", 1);
    for (int64_t i = 0; i < list->len; i++) {
        if (i > 0) n += zeno_json_put(zeno_json_after(out, n), ",", 1);
        char *at = zeno_json_after(out, n);
        switch (code) {
        case 3:
            n += zeno_json_put_int(at, ((int8_t *)list->items)[i]);
            break;
        case 4:
            n += zeno_json_put_int(at, ((uint16_t *)list->items)[i]);
            break;
        case 5:
            n += zeno_json_put_int(at, ((int16_t *)list->items)[i]);
            break;
        case 6:
            n += zeno_json_put_int(at, ((uint32_t *)list->items)[i]);
            break;
        case 7:
            n += zeno_json_put_int(at, ((int32_t *)list->items)[i]);
            break;
#ifdef ZENO_SMALL_BOOL
        case 9:
            n += zeno_json_put_bool(at, ((bool *)list->items)[i]);
            break;
#endif /* ZENO_SMALL_BOOL */
        default:
            n += zeno_json_put_f32(at, ((float *)list->items)[i]);
            break;
        }
    }
    return n + zeno_json_put(zeno_json_after(out, n), "]", 1);
}

/* A key of a dict. JSON's keys are text: any other is written as the
 * text `print` shows for it. */
static int64_t zeno_json_put_key(char *out, char kind, zeno_slot key) {
    char buffer[64];
    switch (kind) {
    case 's': return zeno_json_put_text(out, key.s);
    case 'f': return zeno_json_put_text(out, zeno_float_text(key.f, buffer));
    case 'b': return zeno_json_put_text(out, key.b ? "true" : "false");
    default: {
        int64_t n = zeno_json_put(out, "\"", 1);
        n += zeno_json_put_int(zeno_json_after(out, n), key.i);
        return n + zeno_json_put(zeno_json_after(out, n), "\"", 1);
    }
    }
}

/* A dict, as JSON's object: each key, then its value by the function the
 * compiler wrote for the type of the values. */
static int64_t zeno_json_put_dict(char *out, zeno_dict *dict, int64_t (*value)(char *, zeno_slot)) {
    int64_t n = zeno_json_put(out, "{", 1);
    for (int64_t i = 0; i < dict->keys->len; i++) {
        if (i > 0) n += zeno_json_put(zeno_json_after(out, n), ",", 1);
        n += zeno_json_put_key(zeno_json_after(out, n), dict->key_kind, dict->keys->items[i]);
        n += zeno_json_put(zeno_json_after(out, n), ":", 1);
        n += value(zeno_json_after(out, n), dict->values->items[i]);
    }
    return n + zeno_json_put(zeno_json_after(out, n), "}", 1);
}

/* An object met again while it is written: it holds itself (audit
 * STDLIB-14). Noted, as a number JSON cannot write is, and reported once
 * the bytes are counted. */
static bool zeno_json_ringed;

static void zeno_json_begin(void) {
    zeno_json_bad = false;
    zeno_json_ringed = false;
}

/* Note that an object met again holds itself; nothing is written. */
static int64_t zeno_json_ring(void) {
    zeno_json_ringed = true;
    return 0;
}

/* The text, once the bytes are counted: taken once, at its size. */
static char *zeno_json_room(int64_t length, int line, int col) {
    if (zeno_json_ringed) {
        zeno_json_ringed = false;
        zeno_json_bad = false;
        zeno_fail("ValueError", "JSON has no way to write an object that holds itself", line, col);
    }
    if (zeno_json_bad) {
        zeno_json_bad = false;
        zeno_fail("ValueError", zeno_join(2, "JSON has no way to write ", zeno_str_float(zeno_json_bad_number)), line, col);
    }
    char *text = zeno_alloc_text((size_t)length + 1);
    text[length] = '\0';
    return text;
}
#endif /* ZENO_JSON_WRITE */
#ifdef ZENO_PATH
/* The objects being shown, compared or written as JSON (`what` says
 * which), from the first one in: an object that holds itself, through any
 * number of others, is met again on the way. It is shown as `Name(...)`,
 * two such are equal where the way back meets the same pair, and JSON
 * reports it, in place of a show or a test that never ends (audit
 * STDLIB-14). The first steps are kept, ZENO_WAY_ROOM of them: a ring
 * longer than that is not seen. True when (a, b) is on the way; else it is
 * put on, and zeno_path_out takes it off. */
#ifndef ZENO_WAY_ROOM
#define ZENO_WAY_ROOM 256
#endif
static struct { const void *a, *b; int what; } zeno_path[ZENO_WAY_ROOM];
static int zeno_path_depth = 0;

static bool zeno_path_in(int what, const void *a, const void *b) {
    int kept = zeno_path_depth < ZENO_WAY_ROOM ? zeno_path_depth : ZENO_WAY_ROOM;
    for (int i = 0; i < kept; i++) {
        if (zeno_path[i].what == what && zeno_path[i].a == a && zeno_path[i].b == b) return true;
    }
    if (zeno_path_depth < ZENO_WAY_ROOM) {
        zeno_path[zeno_path_depth].a = a;
        zeno_path[zeno_path_depth].b = b;
        zeno_path[zeno_path_depth].what = what;
    }
    zeno_path_depth++;
    return false;
}

static void zeno_path_out(void) {
    zeno_path_depth--;
}
#endif /* ZENO_PATH */

/* ----------------------------------------------------- Functions as values
 *
 * A function held in a variable is a pointer to one of these. `code` is the
 * C function to run. It is stored as the plainest kind of function pointer
 * and turned back into its real type at each call, where the compiler
 * knows what that type is.
 *
 * A function written inside another one can use the variables around it.
 * Those are stored straight after this header, in a struct the compiler
 * writes for that function, and the function receives a pointer to its own
 * struct as a hidden first argument.
 */

typedef void (*zeno_code)(void);

typedef struct zeno_closure {
    zeno_code code;
    const char *name; /* for `print`; empty when the function has no name */
#ifdef ZENO_NO_COLLECTOR
    /* What frees the block this is in. NULL for a function of the program,
     * which is not in a block. */
    void (*drop)(struct zeno_closure *);
#endif /* ZENO_NO_COLLECTOR */
} zeno_closure;

#ifdef ZENO_NO_COLLECTOR

/* With no collector a function value has one owner, which calls this when
 * it is done with it. A function that was written where a value goes is in
 * a block, and says how to free it. A function of the program is not, and
 * is left alone. */
static void zeno_closure_drop(zeno_closure *function) {
    if (function == NULL || function->drop == NULL) return;
    function->drop(function);
}

/* The `drop` of a function value that keeps no text. */
static void zeno_closure_release(zeno_closure *function) {
    zeno_free(function);
}

#endif /* ZENO_NO_COLLECTOR */

static const char *zeno_show_function(zeno_closure *function) {
    if (function->name[0] == '\0') return "<function>";
    return zeno_join(3, "<function ", function->name, ">");
}

/* ------------------------------------------------------------- The program */
