#!/usr/bin/env python3
"""The module `date` held to Python's datetime.

    python3 tools/dates.py
        writes tools/targets/library-date.zeno: stamps, texts and carries
        picked with a fixed seed, each with what Python's datetime says of
        it, so that every engine and every target checks itself and
        prints "WRONG" where it differs.

    python3 tools/dates.py --every ZENO
        builds, with the compiler ZENO, a program that writes every day
        of the years 1 to 9999 and an hour of each, and holds each line
        to datetime's. Prints how many days were the same.
"""

import calendar
import datetime
import os
import random
import subprocess
import sys
import tempfile

SEED = 2026
EPOCH = datetime.datetime(1970, 1, 1)
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def line(moment):
    """What `one` in the program writes of a stamp."""
    seconds = (moment - EPOCH) // datetime.timedelta(seconds=1)
    days = (moment.date() - EPOCH.date()).days
    return (
        f"{moment.year:04}-{moment.month:02}-{moment.day:02} {moment.hour:02}:{moment.minute:02}:{moment.second:02}"
        f" {moment.isoweekday()} {seconds} {days} true {calendar.day_name[moment.weekday()]}"
    )


def checks():
    pick = random.Random(SEED)
    out = []
    # Seconds: the edges (the start, the end of the 1900s and of 2038's
    # 32 bits, the leap days of 2000, 2024 and 2100, the first and last
    # second of the years 1 and 9999), then some of every age.
    edges = [0, -1, 1, 86399, 86400, 951782399, 951782400, 951868800, 2147483647, 2147483648,
             4102444800, 4107542399, 4107542400, 253402300799, -62135596800, -2208988800,
             946684800, 1709164800, 1709251199, 1709251200, -86401, -62135596799]
    spread = [pick.choice([pick.randrange(-62135596800, 253402300800), pick.randrange(0, 4200000000),
                           pick.randrange(946684800, 4102444800)]) for _ in range(120)]
    for count in edges + spread:
        out.append(f'bad += check("seconds {count}", one({count}), "{line(EPOCH + datetime.timedelta(seconds=count))}")')
    # Texts read.
    texts = [("2026-12-14 08:15:02", "2026-12-14 08:15:02"), ("2026-12-14T08:15:02", "2026-12-14 08:15:02"),
             ("2026-12-14T08:15:02Z", "2026-12-14 08:15:02"), ("2026-12-14", "2026-12-14 00:00:00"),
             ("2026-02-29 00:00:00", "none"), ("2024-02-29 23:59:59", "2024-02-29 23:59:59"),
             ("2026-13-01", "none"), ("2026-00-10", "none"), ("2026-12-14 24:00:00", "none"),
             ("2026-12-14 08:60:00", "none"), ("2026-12-14 08:15:60", "none"), ("2026-12-14 08:15", "none"),
             ("2026/12/14", "none"), ("2026-12-14 08-15-02", "none"), ("", "none"), ("2026-12-14x08:15:02", "none"),
             ("2026-12-1a", "none"), ("+026-12-14", "none"), ("2026-12-14 08:15:02+05:30", "none"),
             ("0000-01-01", "none"), ("9999-12-31 23:59:59", "9999-12-31 23:59:59"), ("2026-12-14T08:15:02z", "none"),
             ("2026-12-14Z", "none"), ("2026-12- 4", "none"), ("2100-02-29", "none"), ("2000-02-29", "2000-02-29 00:00:00"),
             ("0001-01-01 00:00:00", "0001-01-01 00:00:00"), ("1970-01-01T00:00:00Z", "1970-01-01 00:00:00")]
    for written, wanted in texts:
        out.append(f'bad += check("read {written}", read("{written}"), "{wanted}")')
    # Carries: a stamp with numbers past their places is the moment
    # datetime reaches by adding them.
    for _ in range(60):
        y, mo, d = pick.randrange(1900, 2200), pick.randrange(-30, 40), pick.randrange(-400, 800)
        h, mi, s = pick.randrange(-100, 100), pick.randrange(-5000, 5000), pick.randrange(-100000, 100000)
        yy, mm = y + (mo - 1) // 12, (mo - 1) % 12 + 1
        moment = datetime.datetime(yy, mm, 1) + datetime.timedelta(days=d - 1, hours=h, minutes=mi, seconds=s)
        real = 1 <= mo <= 12 and 1 <= d <= calendar.monthrange(y, mo)[1] and 0 <= h < 24 and 0 <= mi < 60 and 0 <= s < 60
        wanted = f"{line(moment)} {'true' if real else 'false'} {calendar.monthrange(yy, mm)[1]}"
        out.append(f'bad += check("carried {y} {mo} {d} {h} {mi} {s}", carried(date.Stamp({y}, {mo}, {d}, {h}, {mi}, {s})), "{wanted}")')
    return out


PROGRAM = """# The module `date`, held to Python's datetime. Written by
# tools/dates.py (seed {seed}): do not change it by hand. Every engine and
# every target must print the same, and no line may say "WRONG".
strict

import date

# 1 when `got` is not what was wanted, and a line that says so.
function check(what: str, got: str, wanted: str) -> int {{
    if got == wanted {{
        return 0
    }}
    print(what, "WRONG:", got)
    return 1
}}

function said(stamp: date.Stamp) -> str {{
    return f"{{stamp.text()}} {{stamp.weekday()}} {{stamp.seconds()}} {{stamp.days()}} {{stamp.real()}} {{stamp.day_name()}}"
}}

function one(count: int) -> str {{
    return said(date.from_seconds(count))
}}

function read(written: str) -> str {{
    let stamp = date.read(written)
    return if stamp is none {{ "none" }} else {{ stamp.text() }}
}}

function carried(stamp: date.Stamp) -> str {{
    let moment = date.from_seconds(stamp.seconds())
    let month = stamp.month - 1
    return f"{{said(moment)}} {{stamp.real()}} {{date.days_in(stamp.year + month // 12, month % 12 + 1)}}"
}}

var bad = 0
{lines}

# Every day from 1900 to 2199: each one more than the last, real, the
# 1st only after a month's last day, the weekday one on.
var count = -1
var weekday = 0
let first = date.Stamp(1900).days()
let last = date.Stamp(2200).days()
for day in range(first, last) {{
    let stamp = date.from_seconds(day * 86400 + 3723)
    let next = if weekday == 7 {{ 1 }} else {{ weekday + 1 }}
    if stamp.days() != day or not stamp.real() or stamp.hour != 1 or stamp.minute != 2 or stamp.second != 3 {{
        bad += check(f"day {{day}}", stamp.text(), "")
    }} else if (stamp.day == 1) != (count <= 0) or (weekday != 0 and stamp.weekday() != next) {{
        bad += check(f"day {{day}}", stamp.text(), "")
    }}
    count = date.days_in(stamp.year, stamp.month) - stamp.day
    weekday = stamp.weekday()
}}
print({count}, "checks and", last - first, "days:", bad, "wrong")
"""


def write():
    lines = checks()
    text = PROGRAM.format(seed=SEED, lines="\n".join(lines), count=len(lines))
    path = os.path.join(HERE, "tools", "targets", "library-date.zeno")
    with open(path, "w") as file:
        file.write(text)
    print(f"{path}: {len(lines)} checks")


EVERY = """import date

let first = date.Stamp(1).days()
let last = date.Stamp(10000).days()
for day in range(first, last) {
    let hour = day % 86400
    let stamp = date.from_seconds(day * 86400 + hour)
    let back = date.Stamp(stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute, stamp.second)
    print(f"{stamp.text()} {stamp.weekday()} {back.seconds()} {back.days()} {back.real()} {back.day_name()}")
}
"""


def every(zeno):
    with tempfile.TemporaryDirectory() as folder:
        source = os.path.join(folder, "every.zeno")
        with open(source, "w") as file:
            file.write(EVERY)
        subprocess.run([zeno, "build", source], cwd=folder, check=True)
        ran = subprocess.run([os.path.join(folder, "every")], capture_output=True, text=True, check=True)
    got = ran.stdout.splitlines()
    day = datetime.datetime(1, 1, 1)
    same = 0
    for count, said in enumerate(got):
        moment = day + datetime.timedelta(days=count, seconds=((day - EPOCH).days + count) % 86400)
        if said == line(moment):
            same += 1
        elif count - same < 5:
            print("differs:", said, "|", line(moment))
    print(f"{same} of {len(got)} days the same as datetime; {(datetime.date(9999, 12, 31) - datetime.date(1, 1, 1)).days + 1} days in 1 to 9999")
    return same == len(got) == 3652059


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--every":
        sys.exit(0 if every(sys.argv[2]) else 1)
    elif len(sys.argv) == 1:
        write()
    else:
        sys.exit(__doc__)
