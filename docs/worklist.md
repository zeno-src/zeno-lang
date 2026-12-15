# A list of jobs worked through by a task: `examples/worklist/`

[`examples/worklist/`](../examples/worklist/) keeps a charger's jobs in
a list at the top of the file and works through them one step at a
time from a task: it takes the next job out of the waiting list,
finishes it, and puts it back at the end when a step failed, twice at
most. A firmware program keeps its state this way, in a `let` at the
top of the file, and does its work in functions. It is new in 0.53
(decision 114).

```text
zeno run examples/worklist/main.zeno                                      # on a computer
zeno test examples/worklist
zeno build --board boards/lm3s6965evb examples/worklist/main.zeno
python3 tools/board.py --only examples/worklist --board lm3s6965evb       # on QEMU
```

## The files

| file | what it is |
|---|---|
| `worklist.zeno` | the module: the classes `Job` and `Work`, and `empty`, `add`, `idle`, `take_next`, `finish` and `step` |
| `main.zeno` | four jobs in a `let` at the top of the file, a task that calls `worklist.step` each millisecond, and what was done |
| `tests.zeno` | a job taken out, worked through and done; a job whose step fails put back, twice at most; two jobs in a row |
| `zeno.package` | `package worklist` |

## What it uses

- **A function changes what it was lent.** `take_next(work)` takes a
  job out of `work.waiting` and gives `work.current` a new value;
  `finish(work, ok)` takes the job out of `work.current` with `take`
  and puts it in a list. `work` is a parameter with no `take`: the
  function was lent the list of jobs, and changes what it holds. With
  no collector that was the owner's alone before 0.53. Now the call
  answers for it: `worklist.step(charger)` is held where it is written
  as `charger.waiting.pop(0)` would be there
  ([`one-owner.md`](one-owner.md#only-the-owner-takes-an-item-out)).
- **A `let` at the top of the file, reached from a task.** `tick`, the
  task's function, names `charger` and passes it on. Nothing is looking
  into `charger` when it does: no loop walks its jobs, and the line has
  looked at nothing else of it.
- **What is still refused.** The tests call `worklist.step(work)` once
  a line: in `assert worklist.step(work) == 7 and worklist.step(work)
  == 8` the second call changes `work` after the first has looked at
  it on the same line, which is refused as a `pop()` there would be.
  And a call of `step` inside `for job in charger.waiting` is refused:
  the loop is still looking at the jobs.

## On the board

`tools/board.py` builds it for QEMU's LM3S6965 board with no collector
and holds it to one thing: it prints what `zeno run` prints, three
failed steps and the jobs done and failed. Its tests also pass with
`zeno test examples/worklist --build --no-collector --memory`, with no
block left at the end.
