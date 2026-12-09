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
}

impl Board {
    pub fn new() -> Board {
        Board { pwm: [(0.0, 0.0); PINS as usize], tickers: Vec::new(), watched: [0; PINS as usize], edges: [0; PINS as usize], levels: [false; PINS as usize], registers: std::collections::HashMap::new(), counts: [-1; PINS as usize] }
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
    }

    /// The share of the time the pin's PWM signal is on, or `None` for
    /// a pin that was never made a PWM pin.
    pub fn bench_duty(&self, pin: i64) -> Option<f64> {
        let (hertz, duty) = self.pwm[pin as usize];
        (hertz > 0.0).then_some(duty)
    }

    /// What the bench set is undone: every analog pin reads by its level
    /// again. The levels it held stay where they are, as a pin nothing
    /// drives keeps the level it had.
    pub fn bench_reset(&mut self) {
        self.counts = [-1; PINS as usize];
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
        // Nothing is wired to the simulated board, so the only edges
        // an interrupt can count are the ones the program drives
        // (decision 50.5).
        if self.watched[pin as usize] & (if level { RISING } else { FALLING }) != 0 {
            self.edges[pin as usize] += 1;
        }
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
/// Called where a program starts to run, on the thread that runs it.
pub fn bench_clock(on: bool) {
    BENCH_CLOCK.with(|clock| clock.set(on.then_some(0)));
}

/// A time in seconds as the whole microseconds the bench's clock moves
/// by: rounded up, so that nothing is short, after a millionth of a
/// microsecond is taken off, so that `3 us`, a hair over three once in
/// seconds, is three. Not past 2^62.
pub fn bench_micros(seconds: f64) -> i64 {
    (seconds * 1e6 - 1e-6).ceil().clamp(0.0, 4611686018427387904.0) as i64
}

/// Does the running program have a bench?
pub fn bench_on() -> bool {
    BENCH_CLOCK.with(|clock| clock.get().is_some())
}

/// Moves the bench's clock on by `micros`, and says whether there is
/// one: with a bench, a sleep or a wait moves it and returns at once.
pub fn bench_advance(micros: i64) -> bool {
    BENCH_CLOCK.with(|clock| match clock.get() {
        Some(now) => {
            clock.set(Some(now.saturating_add(micros.max(0))));
            true
        }
        None => false,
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
