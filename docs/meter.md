# A Modbus master: `examples/meter/`

[`examples/meter/`](../examples/meter/) is the other side of
[`modbus.md`](modbus.md): a Modbus RTU **master** on the LM3S6965
board. Every 100 ms it asks the meter at station 7, on UART1, for its
four reading registers (volts, amps, energy), prints them, and writes
the trip register once the current is above 5 A. A reply that does not
come within 50 ms, comes with a wrong check, or refuses is counted and
asked for again, twice.

```text
zeno build --board boards/lm3s6965evb examples/meter/main.zeno
python3 tools/board.py --only examples/meter --board lm3s6965evb    # on QEMU, with a meter
zeno test examples/meter                                             # the meter on the bench
zeno check --board boards/lm3s6965evb examples/meter/main.zeno       # no ARM tools needed
```

## The files

| file | what it is |
|---|---|
| `link.zeno` | the exchange: `ask`, the tasks `listen` and `exchanges`, `outcome`, `reply`, the check `crc16` |
| `main.zeno` | the master: three tries to a round, the reading printed, the trip written once |
| `tests.zeno` | the exchange on a computer, with the meter played by the bench |

## Why the exchange is a task of its own

A master sends a request, then waits for one of two things: the whole
reply, or 50 ms with no whole reply. The bytes come when they come: all
at once, one at a time, some and then no more, more than were asked for.
So two tasks do the waiting, and the one that asks does none of it:

- `listen` gathers every byte that comes on the line into `reply`:
  `wait until line.has_byte()`, then `read_byte()`.
- `exchanges` waits until something is asked, sends it, and
  `wait until whole(reply) or time.now() - sent > 50 ms`. Then it
  judges what came (`Answered`, `Silent`, `Broken`, `Refused`) and
  says it is no longer `asking`.
- `master` in `main.zeno` only says what to ask (`link.ask(3, 0, 4)`),
  `wait until not link.asking`, and reads `link.outcome`.

Nothing waits a fixed time for a byte, and nothing is lost while the
master prints: the line is listened to the whole time. The same three
tasks run on the board, under the bench in a test, and on a computer.

## The meter on the bench

On a computer every serial port is the terminal, which serves a slave
but not a master. In `tests.zeno` the bench plays the meter
([`bench.md`](bench.md#the-other-end-of-a-serial-port)):

```text
bench.serial_function(1, meter)       # each request is given to `meter`, and its answer comes back
bench.serial_function(1, nobody)      # an answer of [] is silence
tasks.after(30 ms, late)              # `late` sends the reply with bench.serial_receive
```

The tests ask once each: an answer, silence (50 ms by the bench's
clock, and the request was sent once), a refusal, a reply that comes
after 30 ms and is in time, a broken check, and the trip register's
write answered by its echo. A task of the test stops `tasks.run()`
once nothing is asked, since a run with only conditions waiting goes
on for ever, as it would on the board.

## On QEMU

`tools/board.py` builds `main.zeno` for `boards/lm3s6965evb`, puts
UART1 on a socket (`-serial unix:...`) and plays the meter there from a
script of what to do with each request: answer, say nothing, break the
check, refuse, answer a byte at a time, answer with two bytes of noise
after. It works out from the script what the master must print, and
holds it to that, and to a right check on every request:

```text
0: 230.5 V 1.25 A 123456 Wh
1: 229.8 V 1.31 A 123457 Wh
2: 230.1 V 1.40 A 123459 Wh
3: 229.0 V 2.50 A 123460 Wh
4: 228.7 V 6.12 A 123470 Wh
4: tripped
5: 228.0 V 0.30 A 123471 Wh
6: 231.1 V 0.00 A 123471 Wh
7: lost (Silent)
8: 240.0 V 655.35 A 4000000000 Wh
9: 230.5 V 1.25 A 123456 Wh
10: 229.8 V 1.31 A 123457 Wh
11: 230.1 V 1.40 A 123459 Wh
silent 4, broken 1, refused 1
done
```

Nothing in the tool waits a fixed time: the master's 50 ms are the
board's clock, and the tool answers as requests come.

## Exercises

1. Make the master ask two meters, at stations 7 and 8, in turn. What
   in `link.zeno` has to know the station, and what does not?
2. Add a test in which the meter answers with the reply of another
   station. Which outcome is it, and should it be?
3. Count, in `main.zeno`, the rounds that were lost in a row, and stop
   asking for a second after three of them.
