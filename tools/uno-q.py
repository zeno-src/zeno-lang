#!/usr/bin/env python3
"""Build the programs of examples/uno-q for the Arduino UNO Q, and run
each on a stand-in for its microcontroller.

    python3 tools/uno-q.py              # build, run and check all of them
    python3 tools/uno-q.py --show hello # only build and run this one, and show what it did

`boards/arduino-uno-q` is the STM32U585 on the UNO Q. QEMU has no
machine with that chip, so this file is the stand-in: the processor
(a Cortex-M33, emulated by Unicorn), the chip's flash and RAM, and the
few registers of the chip that the board's startup.c and board.h use,
each answering as the reference manual (RM0456) says it does:

  - the clocks (RCC) and the power controller (PWR) keep what is
    written to them, so that the end can say what was switched on;
  - a port of pins (GPIO) keeps its mode and its level, and the RGB
    LEDs on PH10 to PH15 are lit by a low pin that is an output: each
    time one lights or goes dark a line says so, with the time;
  - a serial port always has room to send, and what is sent to port 0
    (LPUART1, the one wired to the Linux side) is what the program
    printed. Port 0 hands in the bytes the test types, one by one;
  - DBGMCU_IDCODE says an STM32U585, revision 0x2001.

SysTick is modelled by what the program does, never by the time the
computer takes. The board sleeps (`wfi`) until its next millisecond, so
each `wfi` is taken as one millisecond gone by: the count startup.c
keeps is moved on by one there, and SysTick's count starts the
millisecond again. Between two, SysTick's count moves on 10
microseconds each time the program reads it, and stops at the end of
the millisecond. Once it has ended, the interrupt is waiting (ICSR
says so), and the millisecond is taken as at a `wfi`, so the clock
never steps back. A loop that reads the clock until a time inside a
millisecond ends.

What it shows is that the programs start, print, blink and read on the
chip's registers as the board's files mean them to. It does not show
that those registers do on the chip what the manual says: only the
board itself can (docs/board-uno-q.md).

This needs `arm-none-eabi-gcc` with its C library, and Unicorn:

    sudo apt-get install gcc-arm-none-eabi libnewlib-arm-none-eabi
    pip install unicorn
"""

import argparse
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
BOARD = REPO / "boards" / "arduino-uno-q"
ZENO = REPO / "target" / "release" / "zeno"

FLASH, FLASH_SIZE = 0x08000000, 2 * 1024 * 1024
RAM, RAM_SIZE = 0x20000000, 768 * 1024
PORTS, PORT_SIZE = 0x42020000, 0x400
UARTS = {0x46002400: 0, 0x40013800: 1, 0x40004800: 2}
IDCODE = 0xE0044000
# How far SysTick's count moves each time the program reads it: 40 of
# the 4000 of a millisecond, 10 microseconds.
STEP = 40
LEDS = ["LED3 red", "LED3 green", "LED3 blue", "LED4 red", "LED4 green", "LED4 blue"]

# Each program, how long it runs on the stand-in, what is typed to it,
# and what it must have done by then.
PROGRAMS = {
    "blink": ("examples/blink.zeno", 2100, b"",
              "[0 ms: LED3 green lit]\n[500 ms: LED3 green dark]\n[1000 ms: LED3 green lit]\n"
              "[1500 ms: LED3 green dark]\n[2000 ms: LED3 green lit]\n"),
    "hello": ("examples/uno-q/hello.zeno", 2100, b"",
              "Hello from Zeno on the UNO Q, 1\n[0 ms: LED3 green lit]\n"
              "Hello from Zeno on the UNO Q, 2\n[1000 ms: LED3 green dark]\n"
              "Hello from Zeno on the UNO Q, 3\n[2000 ms: LED3 green lit]\n"),
    "together": ("examples/uno-q/together.zeno", 1100, b"",
                 "[0 ms: LED3 green lit]\n[125 ms: LED3 green dark]\n[250 ms: LED3 green lit]\n"
                 "[375 ms: LED3 green dark]\n[500 ms: LED3 green lit]\n[625 ms: LED3 green dark]\n"
                 "[750 ms: LED3 green lit]\n[875 ms: LED3 green dark]\nrunning for 1 s\n"
                 "[1000 ms: LED3 green lit]\n"),
    "chip": ("examples/uno-q/chip.zeno", 100, b"",
             "device 1154 (0x482 is 1154), revision 8193\nan STM32U575 or U585: the right chip\n"),
    "console": ("examples/uno-q/console.zeno", 100, b"on\r\nstatus\noff\nstatus\nblink\n",
                "ready\n[0 ms: LED3 green lit]\nok\nthe led is on\n[0 ms: LED3 green dark]\nok\n"
                "the led is off\n`blink`? I know on, off and status\n"),
}


# A program built with `--stack 8192` (decision 99.8): the stack's room
# is the first 8,192 bytes of the RAM, so the first word of the image,
# the stack pointer the processor starts with, is their end; and the
# program reads its room and how deep it went. The stand-in has no
# fault for a stack past its room: only the chip has.
STACK = """import memory

function deep(n: int) -> int {
    if n == 0 {
        return 0
    }
    let x = deep(n - 1)
    return (x * x + n) % 1000
}

print(deep(20))
let most = memory.stack_most()
print(f"stack {memory.stack_size()}")
if most is not none and most > 0 and most < 8192 {
    print("its depth read")
}
"""


# The six readings, built with no `--stack` and the largest `--pool`
# that builds: the board starts, its stack is the least room the link
# allows (8,192 bytes) or a few bytes more, and its deepest is under it.
# Past `_heap_end` `_sbrk` says no, and the floor is the end of the
# variables (decision 99.5).
READINGS = """import memory
let kept: list[u8] = [1, 2, 3]
print(len(kept))
print(f"pool {memory.pool_taken()} of {memory.pool_size()}")
print(f"stack {memory.stack_most()} of {memory.stack_size()}")
"""


def builds(source, scratch, words):
    """Whether `zeno build --board` makes an image of it."""
    result = subprocess.run([str(ZENO), "build", "--board", str(BOARD), *words, str(REPO / source)],
                            cwd=scratch, capture_output=True, text=True)
    return result.returncode == 0


def build(source, scratch, words=()):
    """`zeno build --board` in a folder of its own: the image it made."""
    result = subprocess.run([str(ZENO), "build", "--board", str(BOARD), *words, str(REPO / source)],
                            cwd=scratch, capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit(f"{source} did not build:\n{result.stdout}{result.stderr}")
    return Path(scratch) / (Path(source).stem + ".elf")


def tool(name, *words):
    return subprocess.run([f"arm-none-eabi-{name}", *words], capture_output=True, check=True)


class Chip:
    """The STM32U585 as far as the board's files go."""

    def __init__(self, image, typed):
        self.kept = {}
        self.levels = {}
        self.printed = bytearray()
        self.typed = bytearray(typed)
        self.ms = 0
        self.count = 2000
        self.ended = False
        self.lit = [False] * len(LEDS)
        self.image = image

    def read(self, address):
        if address in (uart + 0x1C for uart in UARTS):  # ISR: room to send, sent, and something in on port 0
            waiting = address - 0x1C == 0x46002400 and self.typed
            return 0xC0 | (0x20 if waiting else 0)
        if address == 0x46002400 + 0x24:  # RDR of port 0
            return self.typed.pop(0) if self.typed else 0
        port, offset = self.pin_register(address)
        if port is not None and offset in (0x10, 0x14):  # IDR, ODR
            return self.levels.get(port, 0)
        if port is not None and offset == 0x00:  # MODER: every pin analog after a reset
            return self.kept.get(address, 0xFFFFFFFF)
        if address == IDCODE:
            return 0x20016482
        if address == 0xE000E018:  # SysTick's count: each look moves it on, to the end of the millisecond
            if self.count == 0:
                self.ended = True
                return 0
            self.count = max(self.count - STEP, 0)
            return self.count
        if address == 0xE000ED04:  # ICSR: once the count has ended, SysTick is waiting, and its millisecond is taken
            if self.ended:
                self.tick()
                return 1 << 26
            return 0
        return self.kept.get(address, 0)

    def write(self, address, value):
        if address - 0x28 in UARTS:  # TDR
            port = UARTS[address - 0x28]
            self.printed.extend(bytes([value & 0xFF]) if port == 0 else f"<port {port}: {value & 0xFF}>".encode())
            return
        port, offset = self.pin_register(address)
        if port is not None and offset == 0x18:  # BSRR
            level = self.levels.get(port, 0)
            self.levels[port] = (level | (value & 0xFFFF)) & ~(value >> 16)
        else:
            self.kept[address] = value
        if port == 7:
            self.watch_leds()

    @staticmethod
    def pin_register(address):
        if PORTS <= address < PORTS + 9 * PORT_SIZE:
            return (address - PORTS) // PORT_SIZE, (address - PORTS) % PORT_SIZE
        return None, None

    def watch_leds(self):
        mode = self.read(PORTS + 7 * PORT_SIZE)
        level = self.levels.get(7, 0)
        for at, name in enumerate(LEDS):
            bit = 10 + at
            lit = (mode >> (2 * bit)) & 3 == 1 and not level & (1 << bit)
            if lit != self.lit[at]:
                self.lit[at] = lit
                self.printed.extend(f"[{self.ms} ms: {name} {'lit' if lit else 'dark'}]\n".encode())


def run(elf, limit_ms, typed):
    from unicorn import Uc, UcError, UC_ARCH_ARM, UC_MODE_THUMB, UC_MODE_MCLASS, UC_HOOK_CODE
    from unicorn.arm_const import UC_CPU_ARM_CORTEX_M33, UC_ARM_REG_PC, UC_ARM_REG_SP

    with tempfile.NamedTemporaryFile(suffix=".bin") as flat:
        tool("objcopy", "-O", "binary", str(elf), flat.name)
        image = Path(flat.name).read_bytes()
    names = {}
    for line in tool("nm", str(elf)).stdout.decode().splitlines():
        words = line.split()
        if len(words) == 3:
            names[words[2]] = int(words[0], 16)
    sleeps = [int(line.split(":")[0], 16) for line in tool("objdump", "-d", str(elf)).stdout.decode().splitlines()
              if "\twfi" in line]

    chip = Chip(image, typed)
    uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
    uc.ctl_set_cpu_model(UC_CPU_ARM_CORTEX_M33)
    uc.mem_map(FLASH, FLASH_SIZE)
    uc.mem_write(FLASH, image)
    uc.mem_map(RAM, RAM_SIZE)
    for base, size in ((0x40000000, 0x10000000), (0xE0000000, 0x100000)):
        uc.mmio_map(base, size,
                    lambda uc, offset, size, base: chip.read(base + offset), base,
                    lambda uc, offset, size, value, base: chip.write(base + offset, value), base)

    milliseconds = names["milliseconds"]

    def tick():
        chip.ms += 1
        chip.count = 3999
        chip.ended = False
        count = struct.unpack("<Q", uc.mem_read(milliseconds, 8))[0]
        uc.mem_write(milliseconds, struct.pack("<Q", count + 1))
        if chip.ms >= limit_ms:
            uc.emu_stop()
    chip.tick = tick

    def a_millisecond(uc, address, size, data):
        tick()
        uc.reg_write(UC_ARM_REG_PC, (address + 2) | 1)

    for address in sleeps:
        uc.hook_add(UC_HOOK_CODE, a_millisecond, begin=address, end=address)

    stack, start = struct.unpack("<II", image[:8])
    uc.reg_write(UC_ARM_REG_SP, stack)
    try:
        uc.emu_start(start | 1, 0xFFFFFFFF, count=50_000_000)
    except UcError as error:
        chip.printed.extend(f"[stopped by a fault: {error} at {uc.reg_read(UC_ARM_REG_PC):#x}]\n".encode())
    return chip


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--show", help="only this program, shown")
    asked = parser.parse_args()
    wrong = 0
    with tempfile.TemporaryDirectory() as scratch:
        for name, (source, limit_ms, typed, wanted) in PROGRAMS.items():
            if asked.show and asked.show != name:
                continue
            elf = build(source, scratch)
            flash = sum(int(word) for word in tool("size", str(elf)).stdout.decode().splitlines()[1].split()[:2])
            chip = run(elf, limit_ms, typed)
            printed = chip.printed.decode("latin1")
            if asked.show:
                print(printed, end="")
                print(f"-- {chip.ms} ms; LPUART1 speed {chip.kept.get(0x4600240C, 0):#x}, "
                      f"PWR_SVMCR {chip.kept.get(0x46020810, 0):#x}, CPACR {chip.kept.get(0xE000ED88, 0):#x}")
            elif printed == wanted:
                print(f"{name}: right ({flash} bytes of flash)")
            else:
                wrong += 1
                print(f"{name}: WRONG\n--- wanted\n{wanted}--- got\n{printed}")
        if not asked.show or asked.show == "stack":
            source = Path(scratch) / "stack.zeno"
            source.write_text(STACK)
            elf = build(source, scratch, ["--stack", "8192"])
            with tempfile.NamedTemporaryFile(suffix=".bin") as flat:
                tool("objcopy", "-O", "binary", str(elf), flat.name)
                first = struct.unpack("<I", Path(flat.name).read_bytes()[:4])[0]
            printed = run(elf, 100, b"").printed.decode("latin1")
            wanted = "620\nstack 8192\nits depth read\n"
            if asked.show:
                print(printed, end="")
                print(f"-- the first stack pointer {first:#x}")
            elif first == RAM + 8192 and printed == wanted:
                print(f"stack: right (the first stack pointer {first:#x}, the end of the stack's room)")
            else:
                wrong += 1
                print(f"stack: WRONG (the first stack pointer {first:#x})\n--- wanted\n{wanted}--- got\n{printed}")
        if not asked.show or asked.show == "largest":
            source = Path(scratch) / "readings.zeno"
            source.write_text(READINGS)
            low, high = 8192, 262144
            while high - low > 8:
                middle = (low + high) // 16 * 8
                low, high = (middle, high) if builds(source, scratch, ["--pool", str(middle)]) else (low, middle)
            elf = build(source, scratch, ["--pool", str(low)])
            printed = run(elf, 100, b"").printed.decode("latin1")
            lines = printed.splitlines()
            stack = re.fullmatch(r"stack (\d+) of (\d+)", lines[-1]) if len(lines) == 3 else None
            if asked.show:
                print(printed, end="")
                print(f"-- --pool {low}")
            elif lines[:1] == ["3"] and lines[1].endswith(f" of {low}") and stack and 0 < int(stack[1]) < int(stack[2]) and 8192 <= int(stack[2]) < 8192 + 64:
                print(f"largest: right (--pool {low}, the largest that builds: the stack {stack[1]} deep of {stack[2]})")
            else:
                wrong += 1
                print(f"largest: WRONG (--pool {low}, the largest that builds)\n--- got\n{printed}")
    if wrong:
        sys.exit(f"{wrong} of {len(PROGRAMS) + 2} did not do what they should")


if __name__ == "__main__":
    main()
