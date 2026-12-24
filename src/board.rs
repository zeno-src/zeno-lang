//! The board a Zeno program runs on when it runs on a computer: a
//! simulated one. It has 64 pins, and an LED on pin 13.
//!
//! A real board switches a pin by writing to a register. This one keeps
//! each pin's level in an array and prints a line when a level changes,
//! which is what a logic analyser clipped to the pin would show:
//!
//! ```text
//! led on
//! led off
//! pin 7 on
//! ```
//!
//! `zeno run` uses this file. A compiled program uses the same board
//! written in C, at the end of `runtime.c`, and there it can be swapped
//! for a real one (see `docs/board.md`).

/// How many pins the simulated board has. They are numbered from 0.
pub const PINS: i64 = 64;

/// How many serial ports the simulated board has. Every one of them is
/// the terminal (decision 46.6).
pub const SERIALS: i64 = 4;

/// How many bytes of storage the simulated board keeps (decision 80).
pub const STORAGE_BYTES: i64 = 65_536;

/// How many I2C buses the simulated board has: 0 to 3. Nothing is on
/// them (decision 81.2).
pub const I2C_BUSES: i64 = 4;

/// The words of a mistake of a test with the bench's I2C devices
/// (decision 81.3): `[case, bus, address, given, asked]`.
pub fn bench_i2c_words([case, bus, address, given, asked]: [i64; 5]) -> String {
    let device = format!("the bench's device at 0x{address:02x} on I2C bus {bus}");
    match case {
        0 => format!("{device} gave {given} {}, and {asked} {} asked for", bytes(given), if asked == 1 { "was" } else { "were" }),
        1 => format!("{device} is a function of the test, and has no registers to read"),
        2 => format!("there is no device of the bench at 0x{address:02x} on I2C bus {bus}"),
        _ => format!("{device} must hold at least one byte"),
    }
}

/// How many SPI buses the simulated board has: 0 to 3. Nothing is on
/// them (decision 82.2).
pub const SPI_BUSES: i64 = 4;

/// The words of a mistake of a test with the bench's SPI devices
/// (decision 82.3): `[case, bus, pin, given, asked]`. For two selected at
/// once, `given` is the other pin.
pub fn bench_spi_words([case, bus, pin, given, asked]: [i64; 5]) -> String {
    match case {
        0 => format!(
            "the bench's device on pin {pin} of SPI bus {bus} gave {given} {} back, and {asked} {} sent",
            bytes(given),
            if asked == 1 { "was" } else { "were" }
        ),
        _ => format!(
            "the bench's devices on pins {pin} and {given} of SPI bus {bus} are both selected: on a board that is two chips \
             driving one wire"
        ),
    }
}

/// The words of a mistake of the bench's end of a serial port (decision
/// 86.2): a write to the port from inside the function that answers it,
/// and a read with nothing to read, which would wait for ever.
pub fn bench_serial_words([case, port]: [i64; 2]) -> String {
    match case {
        0 => format!(
            "a write to serial port {port} from inside the function that answers it: give the bytes back from the \
             function, or send them with `bench.serial_receive`"
        ),
        _ => format!(
            "read_byte() on serial port {port} would wait for ever: the bench has no byte for it. Ask `has_byte()` \
             first, or send bytes with `bench.serial_receive`"
        ),
    }
}

/// The line the simulated board prints for a call of an SPI bus: the
/// bytes sent, then those that came back (decision 82.2). `back` is none
/// for a `write`, which lets them go; `read` says how many 255s were
/// sent. Past 16 bytes the rest is a count.
/// An I2C bus value: its number in bits 0 to 7, the speed it was set to
/// in thousandths of a hertz from bit 8, as `zeno_i2c_value` in
/// runtime.c makes it (decision 84.2).
pub fn i2c_value(number: i64, hertz: f64) -> i64 {
    number | (milli(hertz, (1 << 55) - 1) << 8)
}

/// An SPI bus value: its number in bits 0 to 7, its mode in 8 and 9, the
/// speed in thousandths of a hertz from bit 10 (decision 84.2).
pub fn spi_value(number: i64, hertz: f64, mode: i64) -> i64 {
    number | (mode << 8) | (milli(hertz, (1 << 53) - 1) << 10)
}

/// A speed in thousandths of a hertz, rounded, and at most `most`, as
/// runtime.c works it out.
fn milli(hertz: f64, most: i64) -> i64 {
    let milli = hertz * 1000.0 + 0.5;
    if milli >= most as f64 { most } else { milli as i64 }
}

/// "100 kHz", "12.5 MHz": a speed from thousandths of a hertz, with no
/// more digits than it has, as runtime.c writes it.
fn speed_text(milli: i64) -> String {
    let (scale, digits, unit) = match milli {
        1_000_000_000.. => (1_000_000_000, 9, "MHz"),
        1_000_000.. => (1_000_000, 6, "kHz"),
        _ => (1_000, 3, "Hz"),
    };
    let (whole, mut part, mut digits) = (milli / scale, milli % scale, digits);
    if part == 0 {
        return format!("{whole} {unit}");
    }
    while part % 10 == 0 {
        part /= 10;
        digits -= 1;
    }
    format!("{whole}.{part:0digits$} {unit}")
}

pub fn spi_line(bus: i64, sent: &[u8], read: bool, back: Option<&[u8]>) -> String {
    let shown = |bytes: &[u8]| {
        if bytes.is_empty() {
            return " nothing".to_string();
        }
        let mut text: String = bytes.iter().take(16).map(|byte| format!(" {byte:02x}")).collect();
        if bytes.len() > 16 {
            text += &format!(" and {} more", bytes.len() - 16);
        }
        text
    };
    // A read of nothing is shown as a transfer of nothing.
    let mut line = match read && !sent.is_empty() {
        true => format!("spi {bus}: {} {} of ff", sent.len(), bytes(sent.len() as i64)),
        false => format!("spi {bus}:{}", shown(sent)),
    };
    if let Some(back) = back {
        line += &format!(", back{}", shown(back));
    }
    line
}

fn bytes(count: i64) -> &'static str {
    if count == 1 { "byte" } else { "bytes" }
}

/// The line the simulated board prints for a transfer on an I2C bus: what
/// was sent to the device, what was asked of it, and what it answered,
/// or that it did not (decision 81.2). `writes` and `reads` say which
/// halves the call has; with neither the address alone was sent.
pub fn i2c_line(bus: i64, address: i64, writes: Option<&[u8]>, reads: bool, answer: Option<&[u8]>) -> String {
    let bytes = |bytes: &[u8]| bytes.iter().map(|byte| format!(" {byte:02x}")).collect::<String>();
    let mut line = format!("i2c {bus}");
    if let Some(sent) = writes {
        line += &format!(" to 0x{address:02x}");
        if !sent.is_empty() {
            line += &format!(":{}", bytes(sent));
        }
    }
    if reads {
        line += &format!("{} from 0x{address:02x}", if writes.is_some() { ", then" } else { "" });
    }
    if writes.is_none() && !reads {
        line += &format!(" at 0x{address:02x}");
    }
    match answer {
        Some(got) if reads => line + &format!(":{}", bytes(got)),
        Some(_) => line,
        None => line + ", no answer",
    }
}

/// How many bits the converter of the simulated board counts with, and
/// the voltage its largest count stands for (decision 47.3).
pub const ANALOG_BITS: u32 = 12;
pub const ANALOG_REFERENCE: f64 = 3.3;

/// The largest count of the converter.
pub const fn analog_max() -> i64 {
    (1 << ANALOG_BITS) - 1
}

/// The edges an interrupt counts, as the board layer numbers them. Both
/// together are either edge.
pub const RISING: u8 = 1;
pub const FALLING: u8 = 2;

/// How many tickers a program can make on the simulated board
/// (decision 49.5).
pub const TICKERS: usize = 16;

/// How many encoders the simulated board follows (decision 91).
pub const ENCODERS: usize = 4;

/// Where an encoder's two pins are, in the order of a turn to the
/// right: both high, A low, both low, B low (decision 91).
pub fn encoder_place(a: bool, b: bool) -> u8 {
    match (a, b) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    }
}

/// The step from one place to the next: one on is +1, one back is -1;
/// both pins changed (two places) and nothing changed are no step.
pub fn encoder_step(before: u8, now: u8) -> i64 {
    match (now + 4 - before) % 4 {
        1 => 1,
        3 => -1,
        _ => 0,
    }
}

/// An encoder the board follows: its pins A and B, where they were at
/// the last change, and the steps since the program last took them.
struct Followed {
    a: i64,
    b: i64,
    place: u8,
    steps: i64,
}

/// The pin the LED is on. 13 is where an Arduino Uno has its LED, which
/// makes it the number most people have already met.
pub const LED: i64 = 13;

/// The level of every pin. All of them start low. And what was last
/// written to each register, by its address. A register nobody has
/// written to reads as 0.
pub struct Board {
    /// For each pin that makes a PWM signal: its frequency in hertz and
    /// the share of the time it is on. Both 0 for every other pin.
    pwm: [(f64, f64); PINS as usize],
    /// For each ticker the program has made: its period, and when its
    /// next tick is due, both in milliseconds of the clock `now` reads.
    tickers: Vec<(f64, f64)>,
    /// For each pin, which of its edges are counted (1 rising, 2
    /// falling, 3 either, 0 none), and how many have come since the
    /// program last took them.
    watched: [u8; PINS as usize],
    edges: [i64; PINS as usize],
    levels: [bool; PINS as usize],
    registers: std::collections::HashMap<i64, i64>,
    /// For each analog pin the bench set (decision 78): the count its
    /// converter gives from then on, or -1 to read by its level.
    counts: [i64; PINS as usize],
    /// What pulls each input: a level the bench held goes back to it on
    /// `bench.reset()` (audit boards-8).
    pulls: [Pull; PINS as usize],
    /// The storage (decision 80), from the first `storage( )` on.
    storage: Option<Kept>,
    /// How many times each pin was driven from low to high: the bench
    /// asks, to know a device's select was raised (decision 82.3).
    rises: [i64; PINS as usize],
    /// What each I2C bus, then each SPI bus, was last opened as: the bus
    /// value, which holds its speed and mode (decision 84.2).
    buses: [[Option<i64>; 4]; 2],
    /// The encoders the program made, in the order it made them
    /// (decision 91).
    encoders: Vec<Followed>,
}

/// The bytes of the simulated board's storage, 255 where nothing was
/// written, and the file named in the environment as `ZENO_STORAGE`, if
/// one is, where they are kept from one run to the next.
struct Kept {
    bytes: Vec<u8>,
    file: Option<std::ffi::OsString>,
}

impl Board {
    pub fn new() -> Board {
        Board { pwm: [(0.0, 0.0); PINS as usize], tickers: Vec::new(), watched: [0; PINS as usize], edges: [0; PINS as usize], levels: [false; PINS as usize], registers: std::collections::HashMap::new(), counts: [-1; PINS as usize], pulls: [Pull::Nothing; PINS as usize], storage: None, rises: [0; PINS as usize], buses: [[None; 4]; 2], encoders: Vec::new() }
    }

    /// `spi(0, 1 MHz)` opens the bus as the value says, and that is no
    /// line of its own (decision 84.2).
    pub fn bus_open(&mut self, spi: bool, value: i64) {
        self.buses[usize::from(spi)][(value & 255) as usize] = Some(value);
    }

    /// A call through a bus value: if the bus was last opened otherwise,
    /// it is opened again as this value says, and the simulated board
    /// says so, `spi 0: now 1 MHz, mode 3` (decision 84.2).
    pub fn bus_use(&mut self, spi: bool, value: i64) -> Option<String> {
        let number = value & 255;
        let now = &mut self.buses[usize::from(spi)][number as usize];
        if *now == Some(value) {
            return None;
        }
        let again = now.is_some();
        *now = Some(value);
        if !again {
            return None;
        }
        Some(match spi {
            true => format!("spi {number}: now {}, mode {}", speed_text(value >> 10), (value >> 8) & 3),
            false => format!("i2c {number}: now {}", speed_text(value >> 8)),
        })
    }

    /// What the register at `address` holds.
    pub fn register_read(&self, address: i64) -> i64 {
        self.registers.get(&address).copied().unwrap_or(0)
    }

    /// Write to the register at `address`. Gives back the line to print.
    /// `digits` is how many hex digits the register is wide.
    ///
    /// Every write prints, also one that changes nothing. A pin that is
    /// driven high twice is still high, but on real hardware a write to
    /// a register is an event: the same byte written twice to a serial
    /// port is two bytes sent.
    pub fn register_write(&mut self, address: i64, value: i64, digits: usize) -> String {
        self.registers.insert(address, value);
        format!("register 0x{address:08x} = 0x{value:0digits$x}")
    }

    /// Make the pin an input. It is not driven, so what it reads is what
    /// holds it: a pull-up reads high, a pull-down low, and a pin nothing
    /// pulls keeps the level it had. Nothing is printed: the lines are
    /// what the program drives, and a pull is not driven (decision 45.5).
    pub fn input(&mut self, pin: i64, pull: Pull) {
        self.pulls[pin as usize] = pull;
        match pull {
            Pull::Up => self.levels[pin as usize] = true,
            Pull::Down => self.levels[pin as usize] = false,
            Pull::Nothing => {}
        }
    }

    /// Count these edges of the pin from now on, starting from none.
    pub fn interrupt(&mut self, pin: i64, edge: u8) {
        self.watched[pin as usize] = edge;
        self.edges[pin as usize] = 0;
    }

    /// Is the pin one of an encoder's two pins?
    pub fn is_encoder_pin(&self, pin: i64) -> bool {
        self.encoders.iter().any(|one| one.a == pin || one.b == pin)
    }

    /// Does the pin count its edges with `interrupt( )`?
    pub fn counts_edges(&self, pin: i64) -> bool {
        self.watched[pin as usize] != 0
    }

    /// Follow these two pins as an encoder from now on, starting from
    /// no step: which of the board's encoders it is, or what is wrong
    /// with it, for a ValueError (decision 91).
    pub fn encoder(&mut self, a: i64, b: i64) -> Result<i64, String> {
        if a == b {
            return Err(format!("an encoder needs two pins, and pin {a} is given twice"));
        }
        for pin in [a, b] {
            if self.is_encoder_pin(pin) {
                return Err(format!("pin {pin} is already one of an encoder's two pins"));
            }
            if self.counts_edges(pin) {
                return Err(format!("pin {pin} counts its edges with interrupt( ), so it cannot be one of an encoder's two pins"));
            }
        }
        if self.encoders.len() == ENCODERS {
            return Err(format!("this board keeps {ENCODERS} encoders, and this would be one more. Make each encoder once, outside any loop"));
        }
        let place = encoder_place(self.levels[a as usize], self.levels[b as usize]);
        self.encoders.push(Followed { a, b, place, steps: 0 });
        Ok(self.encoders.len() as i64 - 1)
    }

    /// The steps of the encoder since this was last asked: taken, so
    /// the count starts again from none.
    pub fn encoder_steps(&mut self, which: i64) -> i64 {
        self.encoders.get_mut(which as usize).map_or(0, |one| std::mem::take(&mut one.steps))
    }

    /// A pin changed: each encoder it is one of takes its step.
    fn encoders_see(&mut self, pin: i64) {
        let levels = &self.levels;
        for one in self.encoders.iter_mut().filter(|one| one.a == pin || one.b == pin) {
            let now = encoder_place(levels[one.a as usize], levels[one.b as usize]);
            one.steps += encoder_step(one.place, now);
            one.place = now;
        }
    }

    /// The edges counted on the pin since this was last asked. They are
    /// taken: the count starts again from none.
    pub fn edges(&mut self, pin: i64) -> i64 {
        std::mem::take(&mut self.edges[pin as usize])
    }

    /// A new ticker with that period, whose first tick is one period
    /// from `now`. `None` when the board keeps no more (decision 49.5).
    pub fn ticker(&mut self, period: f64, now: f64) -> Option<i64> {
        if self.tickers.len() == TICKERS {
            return None;
        }
        self.tickers.push((period, now + period));
        Some(self.tickers.len() as i64 - 1)
    }

    /// How long from `now` until the ticker's next tick, in
    /// milliseconds. Zero or below when it has come.
    pub fn ticker_left(&self, ticker: i64, now: f64) -> f64 {
        self.tickers[ticker as usize].1 - now
    }

    /// The ticks that have come by `now` and were not yet taken. They
    /// are taken: the next tick due is the first one after `now`.
    pub fn ticker_ticks(&mut self, ticker: i64, now: f64) -> i64 {
        let (period, due) = self.tickers[ticker as usize];
        if now < due {
            return 0;
        }
        let ticks = ((now - due) / period).floor() + 1.0;
        self.tickers[ticker as usize].1 = due + ticks * period;
        ticks as i64
    }

    /// Start the ticker's period again: its next tick is one period
    /// from `now`, and what had come is forgotten.
    pub fn ticker_restart(&mut self, ticker: i64, now: f64) {
        let period = self.tickers[ticker as usize].0;
        self.tickers[ticker as usize].1 = now + period;
    }

    /// Open the storage: the first time, its bytes are 255, and the
    /// named file's where there is one. What is wrong with the file, if
    /// anything is: the words of a `FileError`.
    pub fn storage_open(&mut self) -> Result<(), String> {
        if self.storage.is_some() {
            return Ok(());
        }
        let mut bytes = vec![255u8; STORAGE_BYTES as usize];
        // A page in the browser has no files: the bytes last for the run.
        let file = if cfg!(target_arch = "wasm32") { None } else { std::env::var_os("ZENO_STORAGE").filter(|name| !name.is_empty()) };
        let kept = Kept { bytes: Vec::new(), file: file.clone() };
        self.storage = Some(kept);
        if let Some(name) = &file {
            match std::fs::read(name) {
                Ok(read) => {
                    let n = read.len().min(bytes.len());
                    bytes[..n].copy_from_slice(&read[..n]);
                }
                // Not there: all 255, and made at the first write.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(format!("cannot read `{}`, the file named in ZENO_STORAGE", name.to_string_lossy())),
            }
        }
        self.storage.as_mut().expect("just made").bytes = bytes;
        Ok(())
    }

    /// `count` bytes of the storage from `at` on, all inside.
    pub fn storage_read(&self, at: usize, count: usize) -> Vec<u8> {
        self.storage.as_ref().map_or_else(|| vec![255; count], |kept| kept.bytes[at..at + count].to_vec())
    }

    /// Write the bytes from `at` on. Only the runs of them that differ
    /// from what is there are written, and each is a line to print, as
    /// a logic analyser on the chip's bus would show it; none with a
    /// bench (78.3). Each run goes to the named file at once; the words
    /// of a `FileError` when one could not, after every run is written.
    pub fn storage_write(&mut self, at: usize, given: &[u8]) -> (Vec<String>, Option<String>) {
        let (runs, wrong) = self.storage_runs(at, given);
        let lines = if bench_on() {
            Vec::new()
        } else {
            runs.into_iter()
                .map(|(from, to)| {
                    let shown: Vec<String> = given[from..to].iter().map(|byte| format!(" {byte:02x}")).collect();
                    format!("storage {} ={}", at + from, shown.concat())
                })
                .collect()
        };
        (lines, wrong)
    }

    /// Every byte of the first `size` is 255 again: writes of 255, of
    /// only the bytes that differ, as for `write`, and a line of its own
    /// when any did (none with a bench).
    pub fn storage_erase(&mut self, size: usize) -> (Option<String>, Option<String>) {
        let (runs, wrong) = self.storage_runs(0, &vec![255; size]);
        ((!runs.is_empty() && !bench_on()).then(|| format!("storage 0 to {} erased", size - 1)), wrong)
    }

    /// Write the runs of `given` that differ from what is there, and say
    /// where each was in `given`, with the first `FileError` if any.
    fn storage_runs(&mut self, at: usize, given: &[u8]) -> (Vec<(usize, usize)>, Option<String>) {
        let mut runs = Vec::new();
        let mut wrong = None;
        let mut run: Option<usize> = None;
        for i in 0..=given.len() {
            let differs = i < given.len() && self.storage_read(at + i, 1)[0] != given[i];
            match (differs, run) {
                (true, None) => run = Some(i),
                (false, Some(from)) => {
                    if let Err(why) = self.storage_put(at + from, &given[from..i]) {
                        wrong.get_or_insert(why);
                    }
                    runs.push((from, i));
                    run = None;
                }
                _ => {}
            }
        }
        (runs, wrong)
    }

    /// The bytes go in at `at`, and to the named file at their place. A
    /// file shorter than `at` is first made longer with 255.
    fn storage_put(&mut self, at: usize, bytes: &[u8]) -> Result<(), String> {
        let Some(kept) = self.storage.as_mut() else { return Ok(()) };
        kept.bytes[at..at + bytes.len()].copy_from_slice(bytes);
        let Some(name) = kept.file.clone() else { return Ok(()) };
        let wrong = || format!("cannot write `{}`, the file named in ZENO_STORAGE", name.to_string_lossy());
        use std::io::{Seek, SeekFrom, Write};
        let mut file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&name).map_err(|_| wrong())?;
        let end = file.seek(SeekFrom::End(0)).map_err(|_| wrong())? as usize;
        if end < at {
            file.write_all(&vec![255u8; at - end]).map_err(|_| wrong())?;
        }
        file.seek(SeekFrom::Start(at as u64)).map_err(|_| wrong())?;
        file.write_all(bytes).map_err(|_| wrong())?;
        Ok(())
    }

    /// The frequency the pin's PWM signal was made with, in hertz.
    pub fn pwm_hertz(&self, pin: i64) -> f64 {
        self.pwm[pin as usize].0
    }

    /// Make the pin's PWM signal this: so many hertz, on for this share
    /// of the time. A pin that was driven high goes low first, since the
    /// timer has it now: that line is given back, if there is one. And
    /// whether the signal changed, which is when the board prints it. A
    /// signal that is off all the time is the same at every frequency.
    pub fn pwm(&mut self, pin: i64, hertz: f64, duty: f64) -> (Option<String>, bool) {
        let low = self.write(pin, false);
        let (old_hertz, old_duty) = self.pwm[pin as usize];
        self.pwm[pin as usize] = (hertz, duty);
        // With a bench nothing is printed: the bench reads the pins.
        (low, !bench_on() && (duty != old_duty || (duty > 0.0 && hertz != old_hertz)))
    }

    /// What the converter counts on the pin. Nothing is wired to the
    /// simulated board, so a pin that is high reads the whole reference
    /// and one that is low reads nothing (decision 47.4).
    pub fn analog_read(&self, pin: i64) -> i64 {
        match self.counts[pin as usize] {
            -1 if self.levels[pin as usize] => analog_max(),
            -1 => 0,
            count => count,
        }
    }

    // ------------------------------------------------------------ The bench
    //
    // What `import bench` can do to the board from outside (decision 78).
    // Only library/bench.zeno can call these.

    /// The converter of the pin gives this count from now on; -1 lets
    /// it read by the pin's level again.
    pub fn bench_count(&mut self, pin: i64, count: i64) {
        self.counts[pin as usize] = count;
    }

    /// The outside holds the pin at this level. A watched edge is
    /// counted as when the program drives the pin; no line is printed,
    /// since the program did not drive it.
    pub fn bench_hold(&mut self, pin: i64, level: bool) {
        if self.levels[pin as usize] == level {
            return;
        }
        self.levels[pin as usize] = level;
        if self.watched[pin as usize] & (if level { RISING } else { FALLING }) != 0 {
            self.edges[pin as usize] += 1;
        }
        self.encoders_see(pin);
    }

    /// The share of the time the pin's PWM signal is on, or `None` for
    /// a pin that was never made a PWM pin.
    pub fn bench_duty(&self, pin: i64) -> Option<f64> {
        let (hertz, duty) = self.pwm[pin as usize];
        (hertz > 0.0).then_some(duty)
    }

    /// What the bench set is undone: every analog pin reads by its level
    /// again. A level it held on a pulled input goes back to the pull,
    /// which drives the pin; on any other pin it stays, as a pin nothing
    /// drives keeps the level it had (audit boards-8).
    pub fn bench_reset(&mut self) {
        self.counts = [-1; PINS as usize];
        for (pin, pull) in self.pulls.iter().enumerate() {
            match pull {
                Pull::Up => self.levels[pin] = true,
                Pull::Down => self.levels[pin] = false,
                Pull::Nothing => {}
            }
        }
    }

    /// How many times the pin went from low to high (82.3).
    pub fn rises(&self, pin: i64) -> i64 {
        self.rises[pin as usize]
    }

    /// Is the pin high?
    pub fn read(&self, pin: i64) -> bool {
        self.levels[pin as usize]
    }

    /// Drive the pin high or low. Gives back the line to print when the
    /// level changed, and nothing when the pin was already there.
    pub fn write(&mut self, pin: i64, level: bool) -> Option<String> {
        if self.levels[pin as usize] == level {
            return None;
        }
        self.levels[pin as usize] = level;
        if level {
            self.rises[pin as usize] += 1;
        }
        // Nothing is wired to the simulated board, so the only edges
        // an interrupt can count are the ones the program drives
        // (decision 50.5).
        if self.watched[pin as usize] & (if level { RISING } else { FALLING }) != 0 {
            self.edges[pin as usize] += 1;
        }
        self.encoders_see(pin);
        // With a bench nothing is printed: the bench reads the pins
        // (decision 78.3).
        (!bench_on()).then(|| format!("{} {}", name(pin), if level { "on" } else { "off" }))
    }
}

/// What holds an input pin when nothing drives it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pull {
    Nothing,
    Up,
    Down,
}

/// What a pin is called in the lines the board prints.
pub fn name(pin: i64) -> String {
    if pin == LED { "led".to_string() } else { format!("pin {pin}") }
}

thread_local! {
    /// The clock of the bench, in whole microseconds, or `None` when the
    /// program has no bench (decision 78.2). It is set where the program
    /// starts, before its first line, from whether it imports `bench`,
    /// and only goes forward.
    static BENCH_CLOCK: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

/// Does the program import `bench`? Then its clock is the bench's from
/// its first line (decision 78.2).
pub fn has_bench(program: &crate::ast::Program) -> bool {
    program.modules.iter().any(|file| file.path == "library/bench.zeno")
}

/// The clock is the bench's from now on, at 0, or the computer's again.
/// Called where a program starts to run, on the thread that runs it,
/// so the watchdog is off there too.
pub fn bench_clock(on: bool) {
    BENCH_CLOCK.with(|clock| clock.set(on.then_some(0)));
    WATCHDOG.with(|dog| dog.set(None));
}

/// The simulated board's watchdog (decision 88): its time, and the
/// moment it bites if it is not fed before, in whole microseconds of
/// the clock `now_micros` reads, and with the bench the times it bit
/// that the program has not taken. None until the program starts it.
#[derive(Clone, Copy)]
struct Dog {
    time: i64,
    due: i64,
    bitten: i64,
}

thread_local! {
    static WATCHDOG: std::cell::Cell<Option<Dog>> = const { std::cell::Cell::new(None) };
}

/// The longest time the simulated board's watchdog counts, in
/// microseconds: the clock's own end (decision 88.1).
pub const WATCHDOG_LONGEST: i64 = 4_611_686_018_427_387_903;

/// `watchdog(time)`: started, or its time set again, and fed.
pub fn watchdog_start(time: i64) {
    WATCHDOG.with(|dog| {
        let bitten = dog.get().map_or(0, |started| started.bitten);
        dog.set(Some(Dog { time, due: now_micros().saturating_add(time), bitten }));
    });
}

/// `dog.feed()`: the time begins again from now.
pub fn watchdog_feed() {
    WATCHDOG.with(|dog| {
        if let Some(mut started) = dog.get() {
            started.due = now_micros().saturating_add(started.time);
            dog.set(Some(started));
        }
    });
}

/// When the simulated board's watchdog bites, if it does within
/// `micros` from now: so many microseconds from now, 0 when it is late
/// already (decision 88.2). None when it is not started, is fed in time,
/// or the bench counts its bites instead.
pub fn watchdog_bites_within(micros: i64) -> Option<i64> {
    if bench_on() {
        return None;
    }
    let started = WATCHDOG.with(|dog| dog.get())?;
    let left = started.due.saturating_sub(now_micros());
    (left <= micros).then_some(left.max(0))
}

/// The watchdog's time in microseconds, or 0 before it is started.
pub fn watchdog_time() -> i64 {
    WATCHDOG.with(|dog| dog.get().map_or(0, |started| started.time))
}

/// A time in seconds as the whole microseconds the bench's clock moves
/// by: rounded up, so that nothing is short, after a millionth of a
/// microsecond is taken off, so that `3 us`, a hair over three once in
/// seconds, is three. Not past 2^62.
pub fn bench_micros(seconds: f64) -> i64 {
    (seconds * 1e6 - 1e-6).ceil().clamp(0.0, 4611686018427387904.0) as i64
}

/// What the simulated board prints at `restart()` (decision 87.2), as a
/// board's own line, beside `led on`. The same words are in runtime.c.
pub const RESTART_LINE: &str = "restart: the simulated board has one life, so the program ends here";

/// Does the running program have a bench?
pub fn bench_on() -> bool {
    BENCH_CLOCK.with(|clock| clock.get().is_some())
}

/// Moves the bench's clock on by `micros`, and says whether there is
/// one: with a bench, a sleep or a wait moves it and returns at once.
/// A watchdog that is not fed bites once for each of its times that the
/// clock passes, and begins its time again at the last (decision 88.3).
pub fn bench_advance(micros: i64) -> bool {
    let Some(now) = BENCH_CLOCK.with(|clock| clock.get()) else {
        return false;
    };
    let now = now.saturating_add(micros.max(0));
    BENCH_CLOCK.with(|clock| clock.set(Some(now)));
    WATCHDOG.with(|dog| {
        if let Some(mut started) = dog.get() {
            if now >= started.due {
                let bites = (now - started.due) / started.time + 1;
                started.bitten = started.bitten.saturating_add(bites);
                started.due = started.due.saturating_add(bites.saturating_mul(started.time));
                dog.set(Some(started));
            }
        }
    });
    true
}

/// `bench.watchdog_bites()`: the times the watchdog bit since this was
/// last asked, taken (decision 88.3).
pub fn bench_watchdog_bites() -> i64 {
    WATCHDOG.with(|dog| match dog.get() {
        Some(mut started) => {
            let bitten = started.bitten;
            started.bitten = 0;
            dog.set(Some(started));
            bitten
        }
        None => 0,
    })
}

/// A clock that only goes forward, in milliseconds. Only the difference
/// between two readings means anything. With a bench it is the bench's.
pub fn now() -> f64 {
    if let Some(micros) = BENCH_CLOCK.with(|clock| clock.get()) {
        return micros as f64 / 1000.0;
    }
    machine_now()
}

/// The clock of `now` in whole microseconds: the bench's as it is, so
/// that no microsecond is lost to a double.
pub fn now_micros() -> i64 {
    if let Some(micros) = BENCH_CLOCK.with(|clock| clock.get()) {
        return micros;
    }
    (machine_now() * 1000.0) as i64
}

#[cfg(not(target_arch = "wasm32"))]
fn machine_now() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// In a browser the clock is the page's.
#[cfg(target_arch = "wasm32")]
fn machine_now() -> f64 {
    crate::web_host::now()
}
