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
#define ZENO_POOL 32768
#endif

/* How many sizes there are. The largest holds 16 << 23 bytes, which is
 * more than a pool is likely to be. */
#ifndef ZENO_POOL_STEPS
#define ZENO_POOL_STEPS 24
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

/* The array. The second member is never used: it is there so that the C
 * compiler lines the array up for an int or a float. */
static union {
    char bytes[ZENO_POOL];
    uint64_t lined_up;
} zeno_pool;
static size_t zeno_pool_top = 0;
static zeno_spare *zeno_pool_spare[ZENO_POOL_STEPS];

static void zeno_pool_full(void) {
    zeno_sayf("error: the memory pool is full (ZENO_POOL is %d bytes)\n", (int)ZENO_POOL);
    zeno_stop(1);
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


/* Memory for a list, an object or an error. It starts as all zeros. */
static char *zeno_alloc(size_t size) {
    char *memory = zeno_alloc_raw(size);
    memset(memory, 0, (size_t)16 << ((zeno_head *)memory - 1)->step); /* the whole block */
    return memory;
}


/* Give a block back. `memory` is what zeno_alloc returned, or NULL, which
 * does nothing. The compiler writes one of these for each block, at the
 * line where its owner ends. If a block ever came here twice, the list of
 * spare blocks would hand it to two owners, so that is looked for. */
static void zeno_free(void *memory) {
    if (memory == NULL) return;
    zeno_spare *block = (zeno_spare *)((char *)memory - sizeof(zeno_head));
    if (block->head.asked == 0) {
        zeno_sayf("error: a block of memory was given back twice\n");
        zeno_stop(1);
    }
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
#ifndef ZENO_TEXT_ROOM
#define ZENO_TEXT_ROOM 1024
#endif
static char zeno_text_room[ZENO_TEXT_ROOM];
static size_t zeno_text_top = 0;

static char *zeno_alloc_text(size_t size) {
    if (size > (size_t)ZENO_TEXT_ROOM - zeno_text_top) {
        zeno_sayf("error: a statement built more text than there is room for (ZENO_TEXT_ROOM is %d bytes)\n",
                  (int)ZENO_TEXT_ROOM);
        zeno_stop(1);
    }
    char *text = zeno_text_room + zeno_text_top;
    zeno_text_top += size;
#ifdef ZENO_MEMORY_REPORT
    if (zeno_text_top > zeno_most_text) zeno_most_text = zeno_text_top;
#endif
    return text;
}

/* Where in the room `text` is, counted as `zeno_text_top` counts. */
static size_t zeno_text_place(const char *text) {
    return (size_t)(text - zeno_text_room);
}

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
static bool zeno_in_pool(const char *text) {
    return (uintptr_t)text - (uintptr_t)zeno_pool.bytes < (uintptr_t)ZENO_POOL;
}

static bool zeno_in_room(const char *text) {
    return (uintptr_t)text - (uintptr_t)zeno_text_room < (uintptr_t)ZENO_TEXT_ROOM;
}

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
    zeno_sayf("pool: %zu byte%s taken, in a pool of %d\n", zeno_pool_top, zeno_pool_top == 1 ? "" : "s", (int)ZENO_POOL);
    zeno_sayf("text: at most %zu byte%s in use at once, in a room of %d\n", zeno_most_text,
              zeno_most_text == 1 ? "" : "s", (int)ZENO_TEXT_ROOM);
}
#endif

/* The items of a list come from the pool like anything else. */
static char *zeno_alloc_rows(size_t size) {
    return zeno_alloc(size);
}


/* The items of a list, given room for `size` bytes, of which the first
 * `used` are kept. */
static char *zeno_rows_grow(char *rows, size_t used, size_t size) {
    char *moved = zeno_alloc_rows(size);
    if (used > 0) memcpy(moved, rows, used);
    zeno_free(rows);
    return moved;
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
    void (*drop)(void *); /* what frees `object`, when it is one */
} zeno_error;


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


static bool zeno_error_same(zeno_error *a, zeno_error *b) {
    return strcmp(a->kind, b->kind) == 0 && strcmp(a->message, b->message) == 0;
}

/* The error on its way to an `except`, and where it was raised. */
static zeno_error *zeno_raised = NULL;
static int zeno_raised_line = 0;
static int zeno_raised_col = 0;

/* Nobody caught it: print what `zeno run` prints, and stop. */
ZENO_NORETURN static void zeno_uncaught(void) {
    zeno_sayf("error: uncaught %s: %s\n --> %s:%d:%d\n", zeno_kind_shown(zeno_raised->kind), zeno_raised->message,
              zeno_file_of(zeno_raised_line), zeno_line_of(zeno_raised_line), zeno_raised_col);
    zeno_stop(1);
}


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
    zeno_raised_line = line;
    zeno_raised_col = col;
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


/* A mistake in the program itself, which `try` does not catch (see
 * decisions.md 4.1). The checker finds nearly all of these before the
 * program is built, so there is very little left to report here. */
ZENO_NORETURN static void zeno_bug(const char *message, int line, int col) {
    zeno_sayf("error: %s\n --> %s:%d:%d\n", message, zeno_file_of(line), zeno_line_of(line), col);
    zeno_stop(1);
}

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
    int64_t result;
    if (zeno_add_overflows(a, b, &result)) zeno_overflow(line, col);
    return result;
}

static int64_t zeno_sub(int64_t a, int64_t b, int line, int col) {
    int64_t result;
    if (zeno_sub_overflows(a, b, &result)) zeno_overflow(line, col);
    return result;
}

static int64_t zeno_mul(int64_t a, int64_t b, int line, int col) {
    int64_t result;
    if (zeno_mul_overflows(a, b, &result)) zeno_overflow(line, col);
    return result;
}

static int64_t zeno_neg(int64_t a, int line, int col) {
    return zeno_sub(0, a, line, col);
}

static int64_t zeno_abs(int64_t a, int line, int col) {
    return a < 0 ? zeno_neg(a, line, col) : a;
}

/* `//` rounds down. C rounds toward zero, so step down once more when the
 * signs differ and the division was not exact. */
static int64_t zeno_floordiv(int64_t a, int64_t b, int line, int col) {
    if (b == 0) zeno_by_zero(line, col);
    if (a == INT64_MIN && b == -1) zeno_overflow(line, col);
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
    if (b == 0) zeno_by_zero(line, col);
    if (b == -1) return 0; /* also avoids INT64_MIN % -1, which C leaves undefined */
    int64_t r = a % b;
    /* Signs first: a branch on them is almost always guessed right,
       while one on `r != 0` is not (decision 23.5). */
    if ((r ^ b) < 0 && r != 0) r += b;
    return r;
}

static int64_t zeno_pow(int64_t base, int64_t power, int line, int col) {
    if (power < 0) {
        zeno_fail("ValueError",
                  "a whole number cannot be raised to a negative power. Use a float, as in `2.0 ** -1`",
                  line, col);
    }
    /* These never overflow, however big the power, so answer them directly
     * instead of looping. */
    if (base == 1 || power == 0) return 1;
    if (base == 0) return 0;
    if (base == -1) return power % 2 == 0 ? 1 : -1;
    int64_t result = 1;
    for (int64_t i = 0; i < power; i++) result = zeno_mul(result, base, line, col);
    return result;
}

/* How many numbers `range(start, stop, step)` holds. */
static int64_t zeno_range_count(int64_t start, int64_t stop, int64_t step, int line, int col) {
    if (step == 0) zeno_fail("ValueError", "the step of a range cannot be 0", line, col);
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
    return floor(zeno_div(a, b, line, col));
}

static double zeno_mod_float(double a, double b, int line, int col) {
    if (b == 0.0) zeno_by_zero(line, col);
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
    char *piece = zeno_alloc(length + 1); /* wiped, so it ends in a zero */
    memcpy(piece, text, length);
    return piece;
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
static const char *zeno_radix(int64_t n, char kind) {
    char buffer[72];
    char *end = buffer + sizeof buffer;
    char *p = end;
    uint64_t size = n < 0 ? 0 - (uint64_t)n : (uint64_t)n;
    unsigned base = kind == 'b' ? 2 : 16;
    const char *symbols = kind == 'X' ? "0123456789ABCDEF" : "0123456789abcdef";
    do {
        *--p = symbols[size % base];
        size /= base;
    } while (size != 0);
    if (n < 0) *--p = '-';
    return zeno_copy(p, (size_t)(end - p));
}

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
    if (n < 0 || n > 63) {
        zeno_fail("ValueError",
                  zeno_join(3, "cannot shift by ", zeno_str_int(n), ". An int has 64 bits, so a shift is 0 to 63"),
                  line, col);
    }
}

/* `a << n` is `a` times two, `n` times, and like `*` it must fit. The
 * shift is done on the unsigned number, where C says what happens to the
 * bits that leave. Shifting back gives `a` again unless some did. */
static int64_t zeno_shl(int64_t a, int64_t n, int line, int col) {
    zeno_shift_count(n, line, col);
    int64_t shifted = (int64_t)((uint64_t)a << n);
    if ((shifted < 0 ? ~(~shifted >> n) : shifted >> n) != a) zeno_overflow(line, col);
    return shifted;
}

/* `a >> n` halves `a`, `n` times, rounding down as `//` does. C leaves
 * `>>` on a negative number to the compiler, so that case is done on the
 * number with every bit turned over, which is not negative. */
static int64_t zeno_shr(int64_t a, int64_t n, int line, int col) {
    zeno_shift_count(n, line, col);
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
    uint64_t result = a + b; /* with no sign C wraps round, to less than it began with */
    if (result < a) zeno_too_big_u64(line, col);
    return result;
}

static uint64_t zeno_sub_u64(uint64_t a, uint64_t b, int line, int col) {
    if (b > a) zeno_fail("OverflowError", "the result is below 0, and a u64 never is", line, col);
    return a - b;
}

static uint64_t zeno_mul_u64(uint64_t a, uint64_t b, int line, int col) {
    uint64_t result;
    if (zeno_mul_overflows_u64(a, b, &result)) zeno_too_big_u64(line, col);
    return result;
}

/* `//` and `%`: with no sign there is nothing to mend, only zero to
 * look out for. */
static uint64_t zeno_floordiv_u64(uint64_t a, uint64_t b, int line, int col) {
    if (b == 0) zeno_by_zero(line, col);
    return a / b;
}

static uint64_t zeno_mod_u64(uint64_t a, uint64_t b, int line, int col) {
    if (b == 0) zeno_by_zero(line, col);
    return a % b;
}

static uint64_t zeno_pow_u64(uint64_t base, uint64_t power, int line, int col) {
    if (power == 0) return 1;
    if (base < 2) return base;
    uint64_t result = 1;
    for (uint64_t i = 0; i < power; i++) result = zeno_mul_u64(result, base, line, col);
    return result;
}

/* `a << n` and `a >> n` on a u64. The count is an int or a u64; `count`
 * holds its bits, and `is_int` says which, for the message. */
static void zeno_shift_count_u64(uint64_t count, bool is_int, int line, int col) {
    if (count > 63) {
        const char *shown = is_int ? zeno_str_int((int64_t)count) : zeno_str_u64(count);
        zeno_fail("ValueError", zeno_join(3, "cannot shift by ", shown, ". A u64 has 64 bits, so a shift is 0 to 63"),
                  line, col);
    }
}

static uint64_t zeno_shl_u64(uint64_t a, uint64_t count, bool is_int, int line, int col) {
    zeno_shift_count_u64(count, is_int, line, col);
    if (((a << count) >> count) != a) zeno_too_big_u64(line, col);
    return a << count;
}

static uint64_t zeno_shr_u64(uint64_t a, uint64_t count, bool is_int, int line, int col) {
    zeno_shift_count_u64(count, is_int, line, col);
    return a >> count;
}

/* `u64.wrap(a << n)`: the bits that leave are let go. */
static uint64_t zeno_shl_wrap_u64(uint64_t a, uint64_t count, bool is_int, int line, int col) {
    zeno_shift_count_u64(count, is_int, line, col);
    return a << count;
}

/* `u64(n)` of an int: `n` itself unless it is below 0. */
static uint64_t zeno_u64(int64_t n, int line, int col) {
    if (n < 0) {
        zeno_fail("OverflowError", zeno_join(2, zeno_str_int(n), " does not fit in a u64 (0 to 18446744073709551615)"),
                  line, col);
    }
    return (uint64_t)n;
}

/* `int(x)` of a u64: `x` itself unless it is past the largest int. */
static int64_t zeno_int_u64(uint64_t x, int line, int col) {
    if (x > (uint64_t)INT64_MAX) {
        zeno_fail("OverflowError",
                  zeno_join(2, zeno_str_u64(x), " does not fit in an int (-9223372036854775808 to 9223372036854775807)"),
                  line, col);
    }
    return (int64_t)x;
}

static uint64_t zeno_min_u64(uint64_t a, uint64_t b) { return b < a ? b : a; }
static uint64_t zeno_max_u64(uint64_t a, uint64_t b) { return b > a ? b : a; }

/* `u8(n)`: `n` itself if the size can hold it. `size` is the size in
 * words, "a u8", for the message. A sized whole number is an ordinary
 * int64_t that has been through here, or through zeno_wrap. */
static int64_t zeno_fit(int64_t n, int64_t min, int64_t max, const char *size, int line, int col) {
    if (n < min || n > max) {
        zeno_fail("OverflowError",
                  zeno_join(8, zeno_str_int(n), " does not fit in ", size, " (", zeno_str_int(min), " to ",
                            zeno_str_int(max), ")"),
                  line, col);
    }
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

/* A logarithm is of a number above zero. `base` is 2 or 10, or 0 for
 * the natural one. */
static double zeno_log(double x, int base, int line, int col) {
    if (x <= 0.0) {
        zeno_fail("ValueError", zeno_join(2, "cannot take the logarithm of ", zeno_str_float(x)), line, col);
    }
    return base == 2 ? log2(x) : base == 10 ? log10(x) : log(x);
}

/* `asin` and `acos` are given the sine or cosine of some angle, which
 * lies from -1 to 1. */
static void zeno_ratio(const char *name, double x, int line, int col) {
    if (x < -1.0 || x > 1.0) {
        zeno_fail("ValueError",
                  zeno_join(4, "`", name, "` needs a number from -1 to 1, and this is ", zeno_str_float(x)), line, col);
    }
}

static double zeno_asin(double x, int line, int col) {
    zeno_ratio("asin", x, line, col);
    return asin(x);
}

static double zeno_acos(double x, int line, int col) {
    zeno_ratio("acos", x, line, col);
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
#include ZENO_BOARD
#else

#include <time.h>

#define ZENO_PINS 64

static bool zeno_levels[ZENO_PINS];

static bool zeno_board_read(int pin) {
    return zeno_levels[pin];
}





static void zeno_board_write(int pin, bool level) {
    /* A pin that is already there does not move, and shows nothing. */
    if (zeno_levels[pin] == level) return;
    zeno_levels[pin] = level;
    if (pin == ZENO_LED) {
        printf("led %s\n", level ? "on" : "off");
    } else {
        printf("pin %d %s\n", pin, level ? "on" : "off");
    }
}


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
    /* What has been printed so far should be seen before the wait, also
     * when the output goes to a file or another program. */
    fflush(stdout);
    Sleep((unsigned long)(seconds * 1000.0 + 0.5));
}

static double zeno_board_now(void) {
    int64_t count, counts_a_second;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&counts_a_second);
    return (double)count * 1000.0 / (double)counts_a_second;
}

#else

static void zeno_board_sleep(double seconds) {
    /* What has been printed so far should be seen before the wait, also
     * when the output goes to a file or another program. */
    fflush(stdout);
    struct timespec wait;
    wait.tv_sec = (time_t)seconds;
    wait.tv_nsec = (long)((seconds - (double)wait.tv_sec) * 1e9);
    nanosleep(&wait, NULL);
}

static double zeno_board_now(void) {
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
    int byte = fgetc(stdin);
    return byte == EOF ? -1 : byte;
}

ZENO_NORETURN static void zeno_stop(int status) {
    exit(status);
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
    if (count < 1) {
        zeno_bug(zeno_join(2, "`allocate` needs at least one item, and this asks for ", zeno_str_int(count)), line, col);
    }
    return zeno_alloc((size_t)count * size);
}

/* The other half: `free` gives the memory back, to the heap or the pool. */
static void zeno_release(void *memory) {
    zeno_free(memory);
}

/* `pin(7)`: the pin with that number, if the board has one. */
static int64_t zeno_pin(int64_t number, int line, int col) {
    if (number < 0 || number >= ZENO_PINS) {
        zeno_fail("ValueError",
                  zeno_join(4, "this board has no pin ", zeno_str_int(number), ". Its pins are 0 to ",
                            zeno_str_int(ZENO_PINS - 1)),
                  line, col);
    }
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

/* `int(x)` on a float drops the fraction. Infinity has no int to become. */
static int64_t zeno_int(double x, int line, int col) {
    if (x != x || x == INFINITY || x == -INFINITY) {
        zeno_fail("ValueError", zeno_join(3, "cannot turn ", zeno_str_float(x), " into an int"), line, col);
    }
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

static zeno_list *zeno_list_new(int64_t room) {
    zeno_list *list = (zeno_list *)zeno_alloc(sizeof(zeno_list));
    list->len = 0;
    list->room = room;
    list->items = room > 0 ? (zeno_slot *)zeno_alloc_rows((size_t)room * sizeof(zeno_slot)) : NULL;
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

static zeno_list *zeno_list_repeat(zeno_list *list, int64_t times, int line, int col) {
    zeno_repeat_check(times, line, col);
    zeno_list *repeated = zeno_list_new(times > 0 ? list->len * times : 0);
    for (int64_t t = 0; t < times; t++) {
        for (int64_t i = 0; i < list->len; i++) zeno_list_append(repeated, list->items[i]);
    }
    return repeated;
}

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
    if (list->len == 0) zeno_fail("IndexError", "cannot pop from an empty list", line, col);
    zeno_slot item = list->items[--list->len];
    /* Wipe the place it was in, or the collector would go on thinking the
     * list holds it. */
    memset(&list->items[list->len], 0, sizeof(zeno_slot));
    return item;
}

/* The three below need to know how to show or compare one item, which
 * depends on its kind. The compiler passes a small function that does. */

/* `text` is the newest thing in the text room, and everything else written
 * since `start` was only needed to build it. Slide it down to `start` and
 * give the rest back. Showing a list joins one item at a time; without
 * this, a list of a hundred items would leave a hundred half-built texts
 * in the room. */
static const char *zeno_text_settle(size_t start, const char *text) {
    size_t size = strlen(text) + 1;
    memmove(zeno_text_room + start, text, size);
    zeno_text_top = start + size;
    return zeno_text_room + start;
}

static const char *zeno_list_str(zeno_list *list, const char *(*show)(zeno_slot)) {
    size_t start = zeno_text_top;
    const char *text = "[";
    for (int64_t i = 0; i < list->len; i++) {
        text = zeno_join(3, text, i > 0 ? ", " : "", show(list->items[i]));
        text = zeno_text_settle(start, text);
    }
    text = zeno_join(2, text, "]");
    text = zeno_text_settle(start, text);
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
    if (at < 0 || at > list->len) {
        zeno_fail("IndexError",
                  zeno_join(4, "cannot insert at ", zeno_str_int(at), " in a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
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
    if (keys->len != list->len) {
        zeno_fail("ValueError", "the function given to `sort` changed how many items the list has", line, col);
    }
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
    if (from < 0 || *to < from || *to > length) {
        zeno_fail("IndexError",
                  zeno_join(8, "slice ", zeno_str_int(from), " to ", zeno_str_int(*to), " is out of range for a ",
                            what, " of length ", zeno_str_int(length)),
                  line, col);
    }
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
    zeno_fail("IndexError",
              zeno_join(4, "index ", zeno_str_int(i), " is out of range for a str of length ",
                        zeno_str_int(zeno_len(text))),
              line, col);
}

/* `for ch in text`, walked where the text is: the character that starts
 * at `p`, as a str. An ASCII one is in `zeno_ascii`, made once. Any other
 * is copied into a block. With a collector the block is left to it. With
 * no collector the loop holds the last such block in `*held` and frees it
 * when it makes the next one, or when the loop is over: whatever keeps
 * the character keeps a copy of its own. */
static const char *zeno_char_here(const char *p, const char **held) {
    if ((unsigned char)*p < 128) return zeno_ascii[(unsigned char)*p];
    zeno_text_drop(*held);
    *held = zeno_piece(p, zeno_char_size(p));
    return *held;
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
    for (int64_t i = 0; i < list->len; i++) total = zeno_add(total, list->items[i].i, line, col);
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
    for (int64_t i = 0; i < list->len; i++) total = zeno_add_u64(total, (uint64_t)list->items[i].i, line, col);
    return total;
}

static void zeno_list_not_empty(zeno_list *list, const char *name, int line, int col) {
    if (list->len == 0) zeno_fail("ValueError", zeno_join(3, "`", name, "` of nothing"), line, col);
}

static int64_t zeno_list_best_int(zeno_list *list, bool smallest, const char *name, int line, int col) {
    zeno_list_not_empty(list, name, line, col);
    int64_t best = list->items[0].i;
    for (int64_t i = 1; i < list->len; i++) {
        int64_t item = list->items[i].i;
        if (smallest ? item < best : item > best) best = item;
    }
    return best;
}

static uint64_t zeno_list_best_u64(zeno_list *list, bool smallest, const char *name, int line, int col) {
    zeno_list_not_empty(list, name, line, col);
    uint64_t best = (uint64_t)list->items[0].i;
    for (int64_t i = 1; i < list->len; i++) {
        uint64_t item = (uint64_t)list->items[i].i;
        if (smallest ? item < best : item > best) best = item;
    }
    return best;
}

static double zeno_list_best_float(zeno_list *list, bool smallest, const char *name, int line, int col) {
    zeno_list_not_empty(list, name, line, col);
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
    list->items = room > 0 ? (zeno_slot *)zeno_alloc_rows((size_t)room) : NULL;
    return list;
}

ZENO_NOINLINE static void zeno_bytes_grow(zeno_list *list) {
    int64_t room = list->room < 8 ? 8 : list->room * 2;
    list->items = (zeno_slot *)zeno_rows_grow((char *)list->items, (size_t)list->len, (size_t)room);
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

static zeno_list *zeno_bytes_repeat(zeno_list *list, int64_t times, int line, int col) {
    zeno_repeat_check(times, line, col);
    int64_t len = times > 0 ? list->len * times : 0;
    zeno_list *repeated = zeno_bytes_new(len);
    for (int64_t t = 0; t < times && list->len > 0; t++) {
        memcpy(ZENO_BYTES(repeated) + t * list->len, list->items, (size_t)list->len);
    }
    repeated->len = len;
    return repeated;
}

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

static int64_t zeno_bytes_pop(zeno_list *list, int line, int col) {
    if (list->len == 0) zeno_fail("IndexError", "cannot pop from an empty list", line, col);
    return ZENO_BYTES(list)[--list->len];
}

static int64_t zeno_bytes_pop_at(zeno_list *list, int64_t at, int line, int col) {
    int64_t item = *zeno_bytes_at(list, at, line, col);
    memmove(ZENO_BYTES(list) + at, ZENO_BYTES(list) + at + 1, (size_t)(list->len - at - 1));
    list->len--;
    return item;
}

static void zeno_bytes_insert(zeno_list *list, int64_t at, int64_t item, int line, int col) {
    if (at < 0 || at > list->len) {
        zeno_fail("IndexError",
                  zeno_join(4, "cannot insert at ", zeno_str_int(at), " in a list of length ",
                            zeno_str_int(list->len)),
                  line, col);
    }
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

static int64_t zeno_bytes_find(zeno_list *list, int64_t item) {
    if (item < 0 || item > 255 || list->len == 0) return -1;
    const uint8_t *at = memchr(list->items, (int)item, (size_t)list->len);
    return at == NULL ? -1 : (int64_t)(at - ZENO_BYTES(list));
}

static bool zeno_bytes_contains(zeno_list *list, int64_t item) {
    return zeno_bytes_find(list, item) >= 0;
}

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

/* No sum of bytes can overflow an int: a list would need more than
 * 2^55 of them. */
static int64_t zeno_bytes_sum(zeno_list *list) {
    int64_t total = 0;
    for (int64_t i = 0; i < list->len; i++) total += ZENO_BYTES(list)[i];
    return total;
}

static int64_t zeno_bytes_best(zeno_list *list, bool smallest, const char *name, int line, int col) {
    zeno_list_not_empty(list, name, line, col);
    int64_t best = ZENO_BYTES(list)[0];
    for (int64_t i = 1; i < list->len; i++) {
        int64_t item = ZENO_BYTES(list)[i];
        if (smallest ? item < best : item > best) best = item;
    }
    return best;
}

/* ------------------------------------------------------------ Serial ports
 *
 * `serial(1, 115200 baud)`, `port.write(text)`, `port.write_bytes(bytes)`
 * and `port.read_byte()`, over the three functions of the board layer
 * for a serial port (see "The board"). Only a program that makes a port
 * keeps this part. */


/* ------------------------------------------------------------- Analog pins
 *
 * `analog_pin(0)`, `sensor.voltage()`, `sensor.count()` and
 * `sensor.max_count`, over the two functions of the board layer for the
 * converter (see "The board"). Only a program that reads a voltage keeps
 * this part. */


/* ---------------------------------------------------------------- PWM pins
 *
 * `pwm_pin(9, 1 kHz)`, `lamp.duty(0.25)` and `servo.pulse(1500 us)`,
 * over the one function of the board layer for PWM (see "The board").
 * Only a program with a PWM pin keeps this part. */


/* ----------------------------------------------------------------- Tickers
 *
 * `ticker(10 ms)`, `beat.wait()`, `beat.ticks()` and `beat.restart()`.
 * They are kept on the board's clock and its sleep, so they ask the
 * board layer for nothing beyond its first four functions. Only a
 * program with a ticker keeps this part. */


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
    if (step == 0) zeno_fail("ValueError", "cannot split on an empty str", line, col);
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
    size_t step = strlen(old);
    const char *out = "";
    const char *start = text;
    if (step == 0) {
        /* An empty `old` is found between every two characters. */
        for (const char *p = text; *p != '\0'; p++) {
            if (((unsigned char)*p & 0xC0) != 0x80) out = zeno_join(2, out, new_text);
            out = zeno_join(2, out, zeno_copy(p, 1));
        }
        return zeno_join(2, out, new_text);
    }
    for (;;) {
        const char *found = strstr(start, old);
        if (found == NULL) return zeno_join(2, out, start);
        out = zeno_join(3, out, zeno_copy(start, (size_t)(found - start)), new_text);
        start = found + step;
    }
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
    if (zeno_len(text) != 1) {
        zeno_fail("ValueError",
                  zeno_join(2, "`code` needs a str of exactly one character, and this one has ",
                            zeno_str_int(zeno_len(text))),
                  line, col);
    }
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
    if (code < 1 || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)) {
        zeno_fail("ValueError", zeno_join(2, zeno_str_int(code), " is not the code of a character"), line, col);
    }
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

/* The three below do the work. Each gives back NULL when all went well,
 * or the message of the FileError. */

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


/* ------------------------------------- The keyboard and the command line
 *
 * `input()` reads one line of standard input: the keyboard, or a file
 * that was piped in. `program.arguments()` gives the words the program
 * was started with. Both come from the C library, so a board gets them
 * from whatever its C library reads: a serial line, as a rule. */

/* A line that is being read grows by a byte at a time, and nobody knows
 * how long it will be. `line` is where it begins, `used` how many bytes
 * it has, and `room` how many it has room for. */
/* With no collector the line grows in the text room, which is a stack:
 * each byte goes on top of the one before, so the line is in one piece
 * and takes exactly its own length. */
static void zeno_line_add(char **line, size_t *used, size_t *room, char c) {
    char *top = zeno_alloc_text(1);
    if (*line == NULL) *line = top;
    *top = c;
    (*used)++;
    (void)room;
}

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
    if (code < 0 || code > 255) {
        zeno_fail("ValueError", zeno_join(2, "a program ends with a number from 0 to 255, not ", zeno_str_int(code)), line,
                  col);
    }
    zeno_stop((int)code);
}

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
        if (dict->value_kind == 's') zeno_text_drop(dict->values->items[at].s);
        dict->values->items[at] = value;
        return;
    }
    if (dict->key_kind == 's') key.s = zeno_text_keep(key.s);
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
    if (at < 0) zeno_dict_no_key(dict, key, line, col);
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
    if (at < 0) zeno_dict_no_key(dict, key, line, col);
    zeno_slot gone = zeno_list_pop_at(dict->keys, at, line, col);
    zeno_slot value = zeno_list_pop_at(dict->values, at, line, col);
    if (dict->key_kind == 's') zeno_text_drop(gone.s);
    zeno_dict_index(dict, dict->room);
    return value;
}

/* `dict.keys()` and `dict.values()`: a new list, which is the caller's.
 * It is also what a `for` loop over a dict walks, so the body of the
 * loop can add to the dict or take from it without confusing the loop. */
static zeno_list *zeno_dict_keys(zeno_dict *dict) {
    zeno_list *keys = zeno_list_copy(dict->keys);
    if (dict->key_kind == 's') zeno_list_keep_text(keys);
    return keys;
}

static zeno_list *zeno_dict_values(zeno_dict *dict) {
    zeno_list *values = zeno_list_copy(dict->values);
    if (dict->value_kind == 's') zeno_list_keep_text(values);
    return values;
}

/* `dict.clear()`: the dict holds nothing, and keeps its room. */
static void zeno_dict_clear(zeno_dict *dict) {
    for (int64_t i = 0; i < dict->keys->len; i++) {
        if (dict->key_kind == 's') zeno_text_drop(dict->keys->items[i].s);
        if (dict->value_kind == 's') zeno_text_drop(dict->values->items[i].s);
    }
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
    size_t start = zeno_text_top;
    const char *text = "[";
    for (int64_t i = 0; i < dict->keys->len; i++) {
        text = zeno_join(3, text, i > 0 ? ", " : "", zeno_dict_show(dict->key_kind, dict->keys->items[i]));
        zeno_slot value = dict->values->items[i];
        text = zeno_join(3, text, ": ", show != NULL ? show(value) : zeno_dict_show(dict->value_kind, value));
        text = zeno_text_settle(start, text);
    }
    text = zeno_join(2, text, "]");
    text = zeno_text_settle(start, text);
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
ZENO_NORETURN static void zeno_gone(int line, int col) {
    zeno_bug("this was checked with `is not none`, but it has been set to `none` since", line, col);
}

static void *zeno_still(const void *pointer, int line, int col) {
    if (pointer == NULL) zeno_gone(line, col);
    return (void *)pointer;
}

static int64_t zeno_still_int(zeno_opt_int value, int line, int col) {
    if (!value.present) zeno_gone(line, col);
    return value.value;
}

static double zeno_still_float(zeno_opt_float value, int line, int col) {
    if (!value.present) zeno_gone(line, col);
    return value.value;
}

static bool zeno_still_bool(zeno_opt_bool value, int line, int col) {
    if (!value.present) zeno_gone(line, col);
    return value.value;
}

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
    /* What frees the block this is in. NULL for a function of the program,
     * which is not in a block. */
    void (*drop)(struct zeno_closure *);
} zeno_closure;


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


static const char *zeno_show_function(zeno_closure *function) {
    if (function->name[0] == '\0') return "<function>";
    return zeno_join(3, "<function ", function->name, ">");
}

/* ------------------------------------------------------------- The program */

typedef struct z_tasks_Waiting z_tasks_Waiting;
typedef struct z_tasks_Entry z_tasks_Entry;
typedef struct z_tasks_Task z_tasks_Task;
typedef struct z_tasks_Steps z_tasks_Steps;
typedef struct z_f_task z_f_task;

struct z_tasks_Waiting {
    int32_t zeno_class;
};
struct z_tasks_Entry {
    bool z_stopped;
    z_tasks_Waiting *z_waiting;
};
struct z_tasks_Task {
    int64_t z_number;
};
struct z_tasks_Steps {
    int32_t zeno_class;
    zeno_closure *z_step;
    double z_delay;
    double z_next;
    bool z_asks;
    bool z_over;
};
struct z_f_task {
    int64_t z_i;
    zeno_opt_int z_last;
    int64_t z_i_stop;
    int64_t z_at;
};
struct zeno_env_1 {
    zeno_closure base;
    z_f_task *z_made;
};

static zeno_list *z_tasks_entries;
static bool z_tasks_stopping;
static bool z_tasks_looping;
static int64_t z_tasks_running;

static z_tasks_Entry *zeno_new_tasks_Entry(bool z_stopped, z_tasks_Waiting *z_waiting);
static const char *zeno_show_tasks_Entry(z_tasks_Entry *self);
static bool zeno_same_tasks_Entry(z_tasks_Entry *a, z_tasks_Entry *b);
static void zeno_drop_tasks_Entry(z_tasks_Entry *self);
static void zeno_drop_any_tasks_Entry(void *object);
static z_tasks_Task *zeno_new_tasks_Task(int64_t z_number);
static const char *zeno_show_tasks_Task(z_tasks_Task *self);
static bool zeno_same_tasks_Task(z_tasks_Task *a, z_tasks_Task *b);
static void zeno_drop_tasks_Task(z_tasks_Task *self);
static void zeno_drop_any_tasks_Task(void *object);
static z_tasks_Steps *zeno_new_tasks_Steps(zeno_closure *z_step, double z_delay, double z_next, bool z_asks, bool z_over);
static const char *zeno_show_tasks_Steps(z_tasks_Steps *self);
static bool zeno_same_tasks_Steps(z_tasks_Steps *a, z_tasks_Steps *b);
static void zeno_drop_tasks_Steps(z_tasks_Steps *self);
static void zeno_drop_any_tasks_Steps(void *object);
static const char *zeno_text_opt_int(zeno_opt_int x);
static bool zeno_same_opt_int(zeno_opt_int a, zeno_opt_int b);
static z_f_task *zeno_new_f_task(int64_t z_i, zeno_opt_int z_last, int64_t z_i_stop, int64_t z_at);
static const char *zeno_show_f_task(z_f_task *self);
static bool zeno_same_f_task(z_f_task *a, z_f_task *b);
static void zeno_drop_f_task(z_f_task *self);
static void zeno_drop_any_f_task(void *object);
static bool z_tasks_Waiting_due(z_tasks_Waiting *a0, double a1);
static void z_tasks_Waiting_call(z_tasks_Waiting *a0, double a1);
static bool z_tasks_Waiting_once(z_tasks_Waiting *a0);
static void z_tasks_Waiting_start(z_tasks_Waiting *a0, double a1);
static bool z_tasks_Waiting_timed(z_tasks_Waiting *a0);
static double z_tasks_Waiting_at(z_tasks_Waiting *a0);
static bool z_tasks_Waiting_waits(z_tasks_Waiting *a0);
static const char *zeno_show_tasks_Waiting(z_tasks_Waiting *self);
static bool zeno_same_tasks_Waiting(z_tasks_Waiting *a, z_tasks_Waiting *b);
static void zeno_drop_tasks_Waiting(z_tasks_Waiting *self);
static void zeno_drop_any_tasks_Waiting(void *object);
static void z_tasks_Task_stop(z_tasks_Task *z_self);
static void z_tasks_Task_start(z_tasks_Task *z_self);
static void z_tasks_refuse(const char *z_message);
static z_tasks_Task *z_tasks_add(z_tasks_Waiting *z_waiting);
static void z_tasks_run(void);
static double z_tasks_holds(void);
static double z_tasks_asks(void);
static double z_tasks_over(void);
static bool z_tasks_Steps_due(z_tasks_Steps *z_self, double z_now);
static void z_tasks_Steps_call(z_tasks_Steps *z_self, double z_now);
static bool z_tasks_Steps_once(z_tasks_Steps *z_self);
static void z_tasks_Steps_start(z_tasks_Steps *z_self, double z_now);
static bool z_tasks_Steps_timed(z_tasks_Steps *z_self);
static double z_tasks_Steps_at(z_tasks_Steps *z_self);
static bool z_tasks_Steps_waits(z_tasks_Steps *z_self);
static double z_tasks_waited(double z_delay);
static z_tasks_Task *z_tasks_steps(zeno_closure *z_step);
static int64_t z_read(int64_t z_n);
static double z_f_task_step(z_f_task *z_self, double z_now, bool z_going);
static double zeno_fn_1(zeno_closure *zeno_self, double z_now, bool z_going);
static void zeno_fn_drop_1(zeno_closure *zeno_self);
static z_tasks_Task *z_f(void);
static void zeno_list_drop_1_tasks_Entry(zeno_list *list);

static z_tasks_Entry *zeno_new_tasks_Entry(bool z_stopped, z_tasks_Waiting *z_waiting) {
    z_tasks_Entry *self = (z_tasks_Entry *)zeno_alloc(sizeof(z_tasks_Entry));
    self->z_stopped = z_stopped;
    self->z_waiting = z_waiting;
    return self;
}

static const char *zeno_show_tasks_Entry(z_tasks_Entry *self) {
    return zeno_join(5, "Entry(stopped=", zeno_str_bool(self->z_stopped), ", waiting=", zeno_show_tasks_Waiting(self->z_waiting), ")");
}

static bool zeno_same_tasks_Entry(z_tasks_Entry *a, z_tasks_Entry *b) {
    return (a->z_stopped == b->z_stopped) && zeno_same_tasks_Waiting(a->z_waiting, b->z_waiting);
}

static void zeno_drop_tasks_Entry(z_tasks_Entry *self) {
    if (self == NULL) return;
    zeno_drop_tasks_Waiting(self->z_waiting);
    zeno_free(self);
}

static void zeno_drop_any_tasks_Entry(void *object) {
    zeno_drop_tasks_Entry((z_tasks_Entry *)object);
}

static z_tasks_Task *zeno_new_tasks_Task(int64_t z_number) {
    z_tasks_Task *self = (z_tasks_Task *)zeno_alloc(sizeof(z_tasks_Task));
    self->z_number = z_number;
    return self;
}

static const char *zeno_show_tasks_Task(z_tasks_Task *self) {
    return zeno_join(3, "Task(number=", zeno_str_int(self->z_number), ")");
}

static bool zeno_same_tasks_Task(z_tasks_Task *a, z_tasks_Task *b) {
    return (a->z_number == b->z_number);
}

static void zeno_drop_tasks_Task(z_tasks_Task *self) {
    if (self == NULL) return;
    zeno_free(self);
}

static void zeno_drop_any_tasks_Task(void *object) {
    zeno_drop_tasks_Task((z_tasks_Task *)object);
}

static z_tasks_Steps *zeno_new_tasks_Steps(zeno_closure *z_step, double z_delay, double z_next, bool z_asks, bool z_over) {
    z_tasks_Steps *self = (z_tasks_Steps *)zeno_alloc(sizeof(z_tasks_Steps));
    self->zeno_class = 1;
    self->z_step = z_step;
    self->z_delay = z_delay;
    self->z_next = z_next;
    self->z_asks = z_asks;
    self->z_over = z_over;
    return self;
}

static const char *zeno_show_tasks_Steps(z_tasks_Steps *self) {
    return zeno_join(11, "Steps(step=", zeno_show_function(self->z_step), ", delay=", zeno_str_quantity(self->z_delay, "ms"), ", next=", zeno_str_quantity(self->z_next, "ms"), ", asks=", zeno_str_bool(self->z_asks), ", over=", zeno_str_bool(self->z_over), ")");
}

static bool zeno_same_tasks_Steps(z_tasks_Steps *a, z_tasks_Steps *b) {
    return (a->z_step == b->z_step) && (a->z_delay == b->z_delay) && (a->z_next == b->z_next) && (a->z_asks == b->z_asks) && (a->z_over == b->z_over);
}

static void zeno_drop_tasks_Steps(z_tasks_Steps *self) {
    if (self == NULL) return;
    zeno_closure_drop(self->z_step);
    zeno_free(self);
}

static void zeno_drop_any_tasks_Steps(void *object) {
    zeno_drop_tasks_Steps((z_tasks_Steps *)object);
}

static const char *zeno_text_opt_int(zeno_opt_int x) {
    return x.present ? zeno_str_int(x.value) : "none";
}

static bool zeno_same_opt_int(zeno_opt_int a, zeno_opt_int b) {
    if (!(a.present) || !(b.present)) return (a.present) == (b.present);
    return (a.value == b.value);
}

static z_f_task *zeno_new_f_task(int64_t z_i, zeno_opt_int z_last, int64_t z_i_stop, int64_t z_at) {
    z_f_task *self = (z_f_task *)zeno_alloc(sizeof(z_f_task));
    self->z_i = z_i;
    self->z_last = z_last;
    self->z_i_stop = z_i_stop;
    self->z_at = z_at;
    return self;
}

static const char *zeno_show_f_task(z_f_task *self) {
    return zeno_join(9, "task(i=", zeno_str_int(self->z_i), ", last=", zeno_text_opt_int(self->z_last), ", i_stop=", zeno_str_int(self->z_i_stop), ", at=", zeno_str_int(self->z_at), ")");
}

static bool zeno_same_f_task(z_f_task *a, z_f_task *b) {
    return (a->z_i == b->z_i) && zeno_same_opt_int(a->z_last, b->z_last) && (a->z_i_stop == b->z_i_stop) && (a->z_at == b->z_at);
}

static void zeno_drop_f_task(z_f_task *self) {
    if (self == NULL) return;
    zeno_free(self);
}

static void zeno_drop_any_f_task(void *object) {
    zeno_drop_f_task((z_f_task *)object);
}

static bool z_tasks_Waiting_due(z_tasks_Waiting *a0, double a1) {
    switch (a0->zeno_class) {
    default: return z_tasks_Steps_due((z_tasks_Steps *)a0, a1);
    }
}

static void z_tasks_Waiting_call(z_tasks_Waiting *a0, double a1) {
    switch (a0->zeno_class) {
    default: z_tasks_Steps_call((z_tasks_Steps *)a0, a1); return;
    }
}

static bool z_tasks_Waiting_once(z_tasks_Waiting *a0) {
    switch (a0->zeno_class) {
    default: return z_tasks_Steps_once((z_tasks_Steps *)a0);
    }
}

static void z_tasks_Waiting_start(z_tasks_Waiting *a0, double a1) {
    switch (a0->zeno_class) {
    default: z_tasks_Steps_start((z_tasks_Steps *)a0, a1); return;
    }
}

static bool z_tasks_Waiting_timed(z_tasks_Waiting *a0) {
    switch (a0->zeno_class) {
    default: return z_tasks_Steps_timed((z_tasks_Steps *)a0);
    }
}

static double z_tasks_Waiting_at(z_tasks_Waiting *a0) {
    switch (a0->zeno_class) {
    default: return z_tasks_Steps_at((z_tasks_Steps *)a0);
    }
}

static bool z_tasks_Waiting_waits(z_tasks_Waiting *a0) {
    switch (a0->zeno_class) {
    default: return z_tasks_Steps_waits((z_tasks_Steps *)a0);
    }
}

static const char *zeno_show_tasks_Waiting(z_tasks_Waiting *self) {
    switch (self->zeno_class) {
    default: return zeno_show_tasks_Steps((z_tasks_Steps *)self);
    }
}

static bool zeno_same_tasks_Waiting(z_tasks_Waiting *a, z_tasks_Waiting *b) {
    if (a->zeno_class != b->zeno_class) return false;
    switch (a->zeno_class) {
    default: return zeno_same_tasks_Steps((z_tasks_Steps *)a, (z_tasks_Steps *)b);
    }
}

static void zeno_drop_tasks_Waiting(z_tasks_Waiting *self) {
    if (self == NULL) return;
    switch (self->zeno_class) {
    default: zeno_drop_tasks_Steps((z_tasks_Steps *)self); return;
    }
}

static void zeno_drop_any_tasks_Waiting(void *object) {
    zeno_drop_tasks_Waiting((z_tasks_Waiting *)object);
}

static void z_tasks_Task_stop(z_tasks_Task *z_self) {
    int64_t t2 = z_self->z_number;
    bool t1 = true;
    z_tasks_Entry *t3 = ((z_tasks_Entry *)(*zeno_list_at(z_tasks_entries, zeno_sub(t2, 1, 1000275, 17), 1000275, 9)).p);
    t3->z_stopped = t1;
}

static void z_tasks_Task_start(z_tasks_Task *z_self) {
    bool t4 = false;
    z_tasks_Entry *t5 = ((z_tasks_Entry *)(*zeno_list_at(z_tasks_entries, zeno_sub(z_self->z_number, 1, 1000284, 17), 1000284, 9)).p);
    t5->z_stopped = t4;
    z_tasks_Waiting *t6 = ((z_tasks_Entry *)(*zeno_list_at(z_tasks_entries, zeno_sub(z_self->z_number, 1, 1000285, 17), 1000285, 9)).p)->z_waiting;
    z_tasks_Waiting_start(t6, zeno_now());
}

static void z_tasks_refuse(const char *z_message) {
    size_t m1 = zeno_text_top;
    zeno_program_warn(zeno_join(2, "error: ", z_message));
    zeno_text_top = m1;
    zeno_program_exit(1, 1000294, 5);
}

static z_tasks_Task *z_tasks_add(z_tasks_Waiting *z_waiting) {
    z_tasks_Waiting *t7 = z_waiting;
    z_waiting = NULL;
    zeno_list_append(z_tasks_entries, (zeno_slot){.p = zeno_new_tasks_Entry(false, t7)});
    z_tasks_Task *t8 = zeno_new_tasks_Task(z_tasks_entries->len);
    zeno_drop_tasks_Waiting(z_waiting);
    return t8;
}

static void z_tasks_run(void) {
    if (z_tasks_running != 0) {
        z_tasks_refuse("`tasks.run()` was called inside a task. The loop is already running: return from the task, and the loop goes on");
    }
    z_tasks_looping = true;
    while (!z_tasks_stopping) {
        double z_now = zeno_now();
        int64_t z_count = z_tasks_entries->len;
        bool z_ran = false;
        int64_t z_at = 0;
        while ((z_at < z_count) && (!z_tasks_stopping)) {
            if ((!((z_tasks_Entry *)(*zeno_list_at(z_tasks_entries, z_at, 1000369, 20)).p)->z_stopped) && z_tasks_Waiting_due(((z_tasks_Entry *)(*zeno_list_at(z_tasks_entries, z_at, 1000369, 44)).p)->z_waiting, z_now)) {
                z_ran = true;
                if (z_tasks_Waiting_once(((z_tasks_Entry *)(*zeno_list_at(z_tasks_entries, z_at, 1000371, 20)).p)->z_waiting)) {
                    bool t9 = true;
                    z_tasks_Entry *t10 = ((z_tasks_Entry *)(*zeno_list_at(z_tasks_entries, z_at, 1000372, 21)).p);
                    t10->z_stopped = t9;
                }
                z_tasks_running = zeno_add(z_at, 1, 1000374, 27);
                z_tasks_Waiting_call(((z_tasks_Entry *)(*zeno_list_at(z_tasks_entries, z_at, 1000375, 17)).p)->z_waiting, z_now);
                z_tasks_running = 0;
            }
            z_at = zeno_add(z_at, 1, 1000378, 18);
        }
        if ((!z_ran) && (!z_tasks_stopping)) {
            bool z_waits = false;
            bool z_timed = false;
            bool z_edges = false;
            double z_soonest = 0.0;
            zeno_list *t11 = zeno_list_copy(z_tasks_entries);
            for (int64_t t12 = 0; t12 < t11->len; t12++) {
                z_tasks_Entry *z_entry = ((z_tasks_Entry *)t11->items[t12].p);
                if ((!z_entry->z_stopped) && z_tasks_Waiting_waits(z_entry->z_waiting)) {
                    z_waits = true;
                    if (z_tasks_Waiting_timed(z_entry->z_waiting)) {
                        if ((!z_timed) || (z_tasks_Waiting_at(z_entry->z_waiting) < z_soonest)) {
                            z_soonest = z_tasks_Waiting_at(z_entry->z_waiting);
                        }
                        z_timed = true;
                    } else {
                        z_edges = true;
                    }
                }
            }
            zeno_list_drop(t11);
            if (!z_waits) {
                z_tasks_stopping = true;
            } else {
                double z_pause = 1.0;
                if (z_timed) {
                    z_pause = (z_soonest - zeno_now());
                    if (z_edges && (z_pause > 1.0)) {
                        z_pause = 1.0;
                    }
                }
                if (z_pause > 0.0) {
                    zeno_sleep((z_pause / 1000.0));
                }
            }
        }
    }
    z_tasks_stopping = false;
    z_tasks_looping = false;
}

static double z_tasks_holds(void) {
    return 0.0;
}

static double z_tasks_asks(void) {
    return (-1.0);
}

static double z_tasks_over(void) {
    return (-2.0);
}

static bool z_tasks_Steps_due(z_tasks_Steps *z_self, double z_now) {
    if (z_self->z_over) {
        return false;
    }
    if (z_self->z_asks) {
        double t13 = ((double (*)(zeno_closure *, double, bool))z_self->z_step->code)(z_self->z_step, z_now, false);
        return (t13 == z_tasks_holds());
    }
    return (z_now >= z_self->z_next);
}

static void z_tasks_Steps_call(z_tasks_Steps *z_self, double z_now) {
    double z_answer = ((double (*)(zeno_closure *, double, bool))z_self->z_step->code)(z_self->z_step, z_now, true);
    if (z_answer == z_tasks_over()) {
        z_self->z_over = true;
    } else if (z_answer == z_tasks_asks()) {
        z_self->z_asks = true;
    } else {
        z_self->z_asks = false;
        z_self->z_delay = z_answer;
        double t14 = (zeno_now() + z_answer);
        z_self->z_next = t14;
    }
}

static bool z_tasks_Steps_once(z_tasks_Steps *z_self) {
    return false;
}

static void z_tasks_Steps_start(z_tasks_Steps *z_self, double z_now) {
    bool t15 = z_self->z_asks;
    if (!t15) {
        z_self->z_next = (z_now + z_self->z_delay);
    }
}

static bool z_tasks_Steps_timed(z_tasks_Steps *z_self) {
    bool t16 = z_self->z_asks;
    return (!t16);
}

static double z_tasks_Steps_at(z_tasks_Steps *z_self) {
    return z_self->z_next;
}

static bool z_tasks_Steps_waits(z_tasks_Steps *z_self) {
    bool t17 = z_self->z_over;
    return (!t17);
}

static double z_tasks_waited(double z_delay) {
    if (z_delay < 0.0) {
        size_t m2 = zeno_text_top;
        z_tasks_refuse(zeno_join(3, "a task function waited ", zeno_str_quantity(z_delay, "ms"), ", and a task cannot go on before it waits"));
        zeno_text_top = m2;
    }
    return z_delay;
}

static z_tasks_Task *z_tasks_steps(zeno_closure *z_step) {
    zeno_closure *t18 = z_step;
    z_step = NULL;
    z_tasks_Task *t19 = z_tasks_add(((z_tasks_Waiting *)zeno_new_tasks_Steps(t18, 0.0, zeno_now(), false, false)));
    zeno_closure_drop(z_step);
    return t19;
}

static int64_t z_read(int64_t z_n) {
    return zeno_mul(z_n, z_n, 3, 12);
}

static double z_f_task_step(z_f_task *z_self, double z_now, bool z_going) {
    while (true) {
        if (z_self->z_at == 0) {
            zeno_opt_int z_last = z_self->z_last;
            z_last = (zeno_opt_int){false, 0};
            z_self->z_last = z_last;
            z_self->z_i = 0;
            z_self->z_i_stop = 4;
            z_self->z_at = 1;
        } else if (z_self->z_at == 1) {
            zeno_opt_int z2_last = z_self->z_last;
            if (z_self->z_i < z_self->z_i_stop) {
                int64_t z_r = z_read(z_self->z_i);
                if (z2_last.present) {
                    size_t m3 = zeno_text_top;
                    zeno_print(1, zeno_str_int(zeno_sub(z_r, z2_last.value, 10, 19)));
                    zeno_text_top = m3;
                }
                z2_last = (zeno_opt_int){true, z_r};
                z_self->z_last = (zeno_opt_int){true, z2_last.value};
                z_self->z_at = 4;
            } else {
                z_self->z_at = 3;
            }
        } else if (z_self->z_at == 2) {
            z_self->z_i = zeno_add(z_self->z_i, 1, 7, 5);
            z_self->z_at = 1;
        } else if (z_self->z_at == 3) {
            z_self->z_at = 6;
        } else if (z_self->z_at == 4) {
            z_self->z_at = 5;
            return z_tasks_waited(1.0);
        } else if (z_self->z_at == 5) {
            z_self->z_at = 2;
        } else {
            return z_tasks_over();
        }
    }
    return z_tasks_over();
}

static double zeno_fn_1(zeno_closure *zeno_self, double z_now, bool z_going) {
    struct zeno_env_1 *env = (struct zeno_env_1 *)zeno_self;
    return z_f_task_step(env->z_made, z_now, z_going);
}

static void zeno_fn_drop_1(zeno_closure *zeno_self) {
    struct zeno_env_1 *env = (struct zeno_env_1 *)zeno_self;
    zeno_drop_f_task(env->z_made);
    zeno_free(env);
}

static z_tasks_Task *z_f(void) {
    z_f_task *z_made = zeno_new_f_task(0, (zeno_opt_int){false, 0}, 0, 0);
    struct zeno_env_1 *t20 = (struct zeno_env_1 *)zeno_alloc(sizeof(struct zeno_env_1));
    t20->base.code = (zeno_code)zeno_fn_1;
    t20->base.name = "";
    t20->base.drop = zeno_fn_drop_1;
    t20->z_made = z_made;
    z_made = NULL;
    z_tasks_Task *t21 = z_tasks_steps((&t20->base));
    zeno_drop_f_task(z_made);
    return t21;
}

static void zeno_list_drop_1_tasks_Entry(zeno_list *list) {
    if (list == NULL) return;
    for (int64_t i = 0; i < list->len; i++) zeno_drop_tasks_Entry(((z_tasks_Entry *)list->items[i].p));
    zeno_list_drop(list);
}


ZENO_NOINLINE static void zeno_program(void) {
    z_tasks_entries = zeno_list_new(0);
    z_tasks_stopping = false;
    z_tasks_looping = false;
    z_tasks_running = 0;
    zeno_drop_tasks_Task(z_f());
    z_tasks_run();
    zeno_list_drop_1_tasks_Entry(z_tasks_entries);
}

int main(void) {
#ifdef ZENO_MEMORY_REPORT
    atexit(zeno_memory_report);
#endif
    zeno_file = "/tmp/n/c.zeno";
    static const char *const modules[] = {"library/tasks.zeno"};
    zeno_modules = modules;
    zeno_program();
    return 0;
}
