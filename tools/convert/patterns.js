// kept: all
// A `/` that divides and a `/` that begins a pattern, told apart by the
// token before each.
const line = "volts=12 amps=3"
const half = 10 / 4 / 5
const found = /volts=(\d+)/.exec(line)
if (found) /amps=(\d+)/.test(line) && console.log("both")
const ratio = (Number(found[1]) / 3) / 2
console.log(half, found[1], ratio, line.replace(/=/g, ": "))
