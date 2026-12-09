#!/bin/sh
# Writes a Zeno program into the Arduino UNO Q's microcontroller and
# shows what it prints. It is typed on the board's Linux side (in
# `adb shell`, over ssh, or in the board's own terminal):
#
#     sh flash.sh hello.elf             write it, start it, show its lines
#     sh flash.sh blink.elf --quiet     write it and start it, and no more
#
# docs/board-uno-q.md has the steps from a computer. Arduino's sketch
# loader is written over; uploading any sketch from Arduino App Lab
# puts it back.

set -e
program=${1:?"which program? sh flash.sh hello.elf"}

# Arduino's router holds the serial wire to the microcontroller (it is
# /dev/ttyHS1 here); a Zeno program does not speak to it. The level
# shifters on that wire are switched on by a pin of this side (line 70
# of gpiochip1), which the router held.
sudo systemctl stop arduino-router 2>/dev/null || true
sudo gpioset -z -c gpiochip1 70=1 2>/dev/null \
    || sudo gpioset --mode=signal --background gpiochip1 70=1 2>/dev/null \
    || true
sudo stty -F /dev/ttyHS1 115200 raw -echo -crtscts

# The OpenOCD that comes on the board, as Arduino's own upload runs it:
# the microcontroller's debug pins are pins of this side.
/opt/openocd/bin/openocd -s /opt/openocd -s /opt/openocd/share/openocd/scripts -f openocd_gpiod.cfg \
    -c "reset_config srst_only srst_nogate srst_push_pull connect_assert_srst" \
    -c "init; reset halt; program $program verify; reset run; shutdown"

if [ "$2" = "--quiet" ]; then
    exit 0
fi
echo "What the program prints (Ctrl-C to stop):"
sudo cat /dev/ttyHS1
