# Part BN: a list of bools at one byte an item (0.76.0)

Written on 2026-12-23, after the code was read. Decisions chapter 137,
branch `next-0.76.0` on top of `next-0.75.0`.

**Why this part.** A firmware program keeps many bools in a list: which
cells are balancing, which channels are on, a sieve, the seen flags of
a scan. In C and LLVM each took a slot of eight bytes, eight times what
C's `bool` takes; `missing.md` has listed it since 0.52. Set aside in
0.74 as too wide for one part, it turned out to fit: the lists of sized
numbers of chapter 113 already keep items at their size, through one
family of runtime functions stamped for each type.

## Settled

1. **A `list[bool]`, a `list[bool, N]` and a `table[bool]` are a kind
   of sized list**, `Small::Bool`, beside `i8` to `f32`: a C `bool`
   an item. *Why that family:* its functions move items by their size
   and are stamped for each type; a bool is one more type for them, and
   every place that handles one of them handles it.
2. **A bool travels to and from the runtime as the `int64_t` 0 or 1**,
   as the other sized numbers do, and is a bool again once read (in
   LLVM a `trunc` to `i1`). *Why not `bool` in the signatures:* C
   passes a `bool` through `...` as an int, and LLVM would have to mark
   every call `zeroext`; one way for every type is simpler to check.
3. **Where one meets a list of slots** (`+`, `==`), the runtime's
   function that reads an item of either kind reads it as a bool, and
   `==` compares bools.
4. **JSON writes it as `true` and `false`**; a table of bools is a row
   of `bool` in flash.
5. **Not now:** eight bools in a byte. A bit each would need a read and
   a mask at every index, and a `list[bool]` lends a pointer to an item
   (`for` and lending), which a bit cannot have.

## Builds and checks

`tools/targets/edge-list-bool.zeno` in every engine and build, with no
collector too, the 14 targets and both QEMU boards; a C test that the
program is the interpreter's and keeps a byte an item; the piece test
of `ZENO_SMALL_BOOL`; `same.py` against 0.75, where only programs with
a list of bools may write other C.
