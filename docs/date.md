# The module `date`: the day, the hour, and the seconds between

A logger writes when each reading came, a meter keeps the day its
count was last cleared, a message carries the seconds since 1970. The
module `date` turns a day and an hour into those seconds and back,
names the day of the week, and reads and writes the text of a date.

```zeno
import date

let stamp = date.Stamp(2026, 12, 14, 8, 15, 2)
print(stamp.text(), stamp.day_name(), stamp.weekday())
print(stamp.seconds(), stamp.days())

let later = date.from_seconds(stamp.seconds() + 90 * 60)
print(later.text())

let read = date.read("2027-02-28T23:59:59Z")
if read is not none {
    print(date.from_seconds(read.seconds() + 1).text())
}
print(date.read("2027-02-29"), date.leap(2028), date.days_in(2028, 2))
```

```
2026-12-14 08:15:02 Monday 1
1797236102 20801
2026-12-14 09:45:02
2027-03-01 00:00:00
none true 29
```

It is written in Zeno, in whole numbers and nothing else, as `hash` and
`order` are ([`library-in-zeno.md`](library-in-zeno.md)). So it runs
the same in `zeno run`, in every build, on a board with no float unit,
and in every language `zeno build --target` writes. The reasons for
each choice are in chapter 109 of [`decisions.md`](decisions.md).

## A stamp

`date.Stamp(year, month, day, hour, minute, second)` is a day and an
hour of it, as a clock on the wall says them: no time zone, no summer
time, whole seconds. All but the year may be left out: `date.Stamp(2026)`
is the first second of 2026.

| Name | What it gives |
|---|---|
| `stamp.real()` | whether it is a day a calendar shows, of the years 1 to 9999, and an hour a clock shows |
| `stamp.seconds()` | the seconds from the start of 1970 to it: below 0 before it |
| `stamp.days()` | the whole days from 1970-01-01 to its day |
| `stamp.weekday()` | the day of the week as ISO 8601 counts it: 1 is Monday, 7 is Sunday |
| `stamp.day_name()` | `"Monday"` to `"Sunday"` |
| `stamp.text()` | `"2026-12-14 08:15:02"` |
| `date.from_seconds(count)` | the stamp `count` seconds from the start of 1970: always real for the years 1 to 9999 |
| `date.read(text)` | the stamp a text writes, or none |
| `date.now()` | the stamp of this second by the computer's clock, in UTC, or none where no clock knows the date (since 0.77) |
| `date.leap(year)` | whether the year has a 29th of February |
| `date.days_in(year, month)` | how many days the month has |

Seconds are counted as Unix counts them, and so do most file systems
and messages: from 1970-01-01 00:00:00, 86,400 to a day, no leap
seconds. A count of a
year near 9999 is more than 32 bits hold; an `int` holds it.

## What is past its place is carried

Nothing in `date` raises. A stamp whose month, day, hour, minute or
second is past its place is carried into the next, as a spreadsheet
and C's `timegm` carry it:

```zeno
let carried = date.Stamp(2026, 12, 32, 0, 90)
print(carried.real(), carried.text())
let moment = date.from_seconds(carried.seconds())
print(moment.real(), moment.text())
```

```
false 2026-12-32 00:90:00
true 2027-01-01 01:30:00
```

So adding to a date is a sum of seconds, or of days: a week on is
`date.from_seconds(stamp.seconds() + 7 * 86400)`, and the same day of
next month is `date.Stamp(stamp.year, stamp.month + 1, stamp.day)`,
carried to the next month where that one is shorter.

Nothing raises for a date, real or not; a stamp so far out that its
count of seconds does not fit an `int` (a year past 292 billion, or a
field near the end of an `int`) stops with an `OverflowError`, as any
sum too big does. `real()` and `from_seconds` take any `int`.

`text()` writes the numbers as they are, real or not. **Ask `real()`
of a stamp that came from outside** (a chip, a message, a file) before
trusting it. `date.read` and the clock chip of
[`clock-chip.md`](clock-chip.md) only give real ones.

## Text

`date.read` takes exactly four shapes, the ones ISO 8601 and RFC 3339
share and a log or a message writes:

```
2026-12-14 08:15:02
2026-12-14T08:15:02
2026-12-14T08:15:02Z
2026-12-14
```

Anything else is none: another shape, a time zone other than `Z`, a
day or an hour that is not real (`2026-02-29`, `24:00:00`), a year
before 1. `text()` writes the first shape, and `date.read(stamp.text())`
is the stamp again for every real one.

## On a board

`import date` alone adds nothing to the flash: what a program does not
call is left out of it. The month's lengths are a `table[u8]` of
twelve, in flash; the names of the days are a choice in `day_name()`,
not a list made when the module is imported. With no collector a stamp
is an object of the pool, given back as any is, and `text()` is a text
of nineteen bytes.

As an object with one owner, a stamp is not taken out of a field, nor
returned from a parameter that is only looked at
([`no-collector.md`](no-collector.md)). `stamp.copy()` is a stamp of
its own that may go anywhere ([`copy.md`](copy.md)). A record, a list
or a field may also keep the count of seconds, an `int`, and make a
stamp from it with `date.from_seconds` where one is shown:

```zeno
class Reading {
    taken: int
    value: int
}

let reading = Reading(date.Stamp(2026, 12, 14, 8, 15).seconds(), 512)
print(date.from_seconds(reading.taken).text(), reading.value)
```

`date` has no clock of its own. A board learns the date from a clock
chip ([`clock-chip.md`](clock-chip.md)), from a message, or from a
person, so on a board `date.now()` is none, unless the board's header
gives `zeno_board_wall()` and `ZENO_BOARD_WALL`, the seconds since 1970
by a clock that knows them. In a page made by `zeno build --web` (and in
the playground) `date.now()` is none too, for now.

## Today

Since 0.77 `date.now()` gives the stamp of this second by the
computer's clock (chapter 138 of [`decisions.md`](decisions.md)), in
`zeno run`, every build and every target:

```zeno
import date

let now = date.now()
if now is not none {
    print(now.text(), now.day_name())
}
```

It is UTC, as Unix counts seconds: no time zone and no summer time,
which `date` does not have yet. It is none where the program runs on a
board, or on a chip with no system under it, which keeps no date. Two
calls in the same second give the same stamp; for how long something
took, `time.now()` is the clock that only goes forward.

## How it was tried

`tools/dates.py` writes `tools/targets/library-date.zeno`: 142
counts of seconds (the edges of 1970, of 1900, of 32 bits, of the leap
days of 2000, 2024 and 2100, of the years 1 and 9999, and some of every
age),
28 texts, and 60 stamps carried, each with what Python's `datetime`
says of it, and every day from 1900 to 2199 one after the other. Every
engine, build and target runs it. `python3 tools/dates.py --every zeno`
builds a program that writes every day of the years 1 to 9999 and holds
each of the 3,652,059 lines to `datetime`'s; `cargo test` runs every
day of them in a C build too.

## Things to try

1. Print the day of the week you were born on.
2. How many seconds are there from now to the end of the year 2038,
   when a count in 32 signed bits ends?
3. `date.Stamp(2027, 1, 31)` and one month on: what does
   `date.Stamp(2027, 2, 31)` become once carried? Write `one_month_on`
   that stops at the last day of the month instead.
4. Write a program that reads a log's lines, each beginning with a
   date, and prints how long each step took.
