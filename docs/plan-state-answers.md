# Part G: the builder's answers

Read on next-0.16.0 (e856c39). Nothing built.

## 1. Where "owned" is decided, and what asks something else

- `EnumInfo.owned` is set in two places, both `carries && self.one_owner`:
  the declaration (checker.rs ~4570) and the copy of a generic enum
  (~12540). `Types::owned_enum` (~518) says the same for the emitters
  (emit_c.rs ~1304 fills `Drops.owned` from it).
- **Both are set before the cases' field types are worked out** (the
  slots are read later, ~4660). So "plain" cannot be decided where
  `owned` is today. It has to be decided after every enum of the file
  has its cases, as a fixed point: an enum is plain when every field is
  a number, bool, quantity or a plain enum, and it does not reach
  itself (`Chain[T]` stays a block). `owned` becomes a `Cell<bool>` or
  is set in a second pass; anything that turns a `Ty` into a `Kind`
  before then must not run (to check while building).
- What follows from `owned` falls out by itself: `is_owned()` (~1475),
  `Kind::Owned` (~672), moves and `lent`, the top-of-file rule (~6112:
  "a function cannot give a top-of-file variable a new value" is asked
  as `variable.ty.is_owned()`), `or none` (Optional is owned if what is
  in it is), lists owning items (`owns_items`), `take`, the "cannot
  carry an owned value yet" refusal (~4676).
- **Three places ask `carries`, not `owned`**, and need to ask "is a
  block" instead:
  - `borrowable()` (~13026): a parameter of a carrying enum is a look
    or a `take`. A plain one must be a copy, like an `int`, or a
    parameter of it could never be kept or returned.
  - `kept_as()` (~6917): what a task keeps, and its starting value. A
    plain enum can be kept, starting at its first case if that case is
    bare; otherwise refused, saying why.
  - The emitters' `Drops.owned` (from `owned_enum`), which decides what
    is freed.
- The fault of point 2 is in the message path of `takes_out` (~7279,
  message ~7472): `State.Off` is an `ExprKind::Field` whose object is
  the enum's name, and it is classed as a field taken out of an object.
  The mend: a field whose object is a `Ty::Enum` (a case, not a value)
  is a fresh value, never a look. Small, alone, first.

## 2. Layout today, and what by value needs

- **One layout in every C build** (with a collector, no collector,
  `--firmware`, `--minimal`): `struct z_X { int tag; union {...} as; }`
  held by address, `z_X *` everywhere (`c_type` ~1933, `is_pointer`
  ~1973). A bare case is a static, `&zeno_case_X_Y`; a carrying case
  comes from `zeno_new_X_Y` (a block from the collector or the pool);
  `zeno_show_X`, `zeno_same_X`, `zeno_drop_X` take the address. `or
  none` is NULL. In a list or dict an item is a `zeno_slot` (8 bytes:
  i, f, b, s, p), so an enum is its address there.
- **`--llvm`**: the same, `ptr` (emit_llvm.rs ~1599), 19 places name
  `Kind::Enum`.
- **By value would need**, per backend (C and LLVM; `lower.rs` has 3
  places, none about layout):
  - the type: the struct itself, passed and returned by value;
  - a bare case: `(z_X){.tag = n}` instead of `&zeno_case_`;
  - a carrying case: a compound literal instead of `zeno_new_`;
  - `match` and the helpers: `.tag`, `.as` instead of `->`;
    show/same take the value; no drop at all;
  - `or none`: tag `-1` means none, so no flag and no block;
  - a field of an object: the struct inside the object;
  - a list or dict item: a slot is 8 bytes, so the value is boxed, one
    block per item owned by the list, as `int or none` items are
    boxed today (`zeno_box_`). See 6.
  - It is not one place: emit_c.rs names `Kind::Enum` 29 times and
    `is_pointer` decides much. I would ask `by_value(name)` at each of
    those rather than add a new `Kind`.

## 3. Collector builds too, or only no collector?

**Recommend one layout in every build.** Two layouts means two code
paths in emit_c and emit_llvm for good, and every enum test twice.
Printed output does not change; only the C and IR do.

Programs of same.py with an enum whose cases carry only plain values:
**13 of 510** (examples/tour, tools/targets values, edge-dict-owned,
edge-generic-owned, edge-json, edge-order-2, edge-enum-numbers, book
03-tour#4, 12-enums#4, #5, #10, 13-none#12, #13), plus up to 3 that
use a generic enum with plain types (edge-bounds, edge-generic-enum,
19-generics#11/#12, per use). Every C and LLVM way of those differs;
`zeno run`, `join` and `bytecode` do not.

## 4. Interpreter, VM, targets

Cannot be told apart. A case is `Value::Case(Rc<CaseValue>)`, fields
a plain `Vec` (no `RefCell`), nothing can change a case's field in
place, `==` compares tag and fields, and `is` is only for `none`
(checker ~12889). The 13 targets build immutable objects the same way.
Nothing to change in those 15 runtimes.

## 5. `mohm` and the `math.clamp` hint

- A unit is a row in `units.rs` (checker, interpreter, VM, C, LLVM)
  **and** a row in each of the 13 target runtimes (rs, py, js, ts,
  php, lua, rb, go, java, cs, kt, dart, cpp), which know names for
  conversions. 14 rows, docs, a test. Keep `ohm` the base (`mohm` at
  1e-3) so no program that uses ohm changes. `made` goes through the
  plain unit, so `A * mohm` gives V with no new row.
- One thing to rule: `mohm` and `Mohm` differ only in one letter's
  case (milli and mega). SI writes them so; but "unambiguous" may
  prefer that only one of them reads as a unit. I'd keep SI.
- The hint: the "is not defined" path (~8585) already maps other
  languages' names. A name that a library module of Zeno's declares at
  the top (math, files, random, tasks: their sources are in
  library.rs) gives "`clamp` is not defined. `math` has one: `import
  math`, then `math.clamp(...)`". Small. Native modules (time, board,
  program) would need their own short list; I'd leave those out.

## 6. Lists

With no collector, `list[State]` holds one block per carrying item
and the list owns them. By value does not change that: an item is a
slot of 8 bytes, so it is boxed. It stops the item from having an
owner of its own (the list owns its box, and a value taken out of it
is a copy), which is what point 1 of the program needs. Items in place
(a list of structs) is the second large piece; leave it out.
