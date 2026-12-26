//! Runs the original C driver and the Rust port against recording mocks and
//! compares everything that reaches the hardware: every SPI frame, reset edge,
//! BUSY sample and delay.
//!
//! Needs a C compiler (`cc`) and the `e-Paper` submodule. The Rust port uses
//! `Settings::STOCK`, so improved default settings don't affect these tests.

use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::OnceLock;

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{self, InputPin, OutputPin};
use embedded_hal::spi::{self, Operation, SpiDevice};
use rusty_waveshare_drivers::epd13in3k::protocol::{GRAY4_BUFFER_LEN, MONO_BUFFER_LEN};
use rusty_waveshare_drivers::epd13in3k::{Epd13in3k, Error, Interface, Region, Settings};

#[derive(Default)]
struct Recorder {
    trace: RefCell<String>,
    dc: Cell<bool>,
    busy: Cell<bool>,
}

impl Recorder {
    fn log(&self, line: std::fmt::Arguments) {
        writeln!(self.trace.borrow_mut(), "{line}").unwrap();
    }
}

struct Spi(Rc<Recorder>);
struct Dc(Rc<Recorder>);
struct Rst(Rc<Recorder>);
struct Busy(Rc<Recorder>);
struct Delay(Rc<Recorder>);

impl spi::ErrorType for Spi {
    type Error = Infallible;
}
impl digital::ErrorType for Dc {
    type Error = Infallible;
}
impl digital::ErrorType for Rst {
    type Error = Infallible;
}
impl digital::ErrorType for Busy {
    type Error = Infallible;
}

impl SpiDevice for Spi {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Infallible> {
        let mut line = String::from(if self.0.dc.get() { "data" } else { "command" });
        for operation in operations {
            let Operation::Write(bytes) = operation else {
                panic!("the driver should only write");
            };
            for byte in *bytes {
                write!(line, " {byte:02x}").unwrap();
            }
        }
        self.0.log(format_args!("{line}"));
        Ok(())
    }
}

impl OutputPin for Dc {
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.0.dc.set(false);
        Ok(())
    }
    fn set_high(&mut self) -> Result<(), Infallible> {
        self.0.dc.set(true);
        Ok(())
    }
}

impl OutputPin for Rst {
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.0.log(format_args!("reset 0"));
        Ok(())
    }
    fn set_high(&mut self) -> Result<(), Infallible> {
        self.0.log(format_args!("reset 1"));
        Ok(())
    }
}

impl InputPin for Busy {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        let busy = !self.0.busy.get();
        self.0.busy.set(busy);
        self.0.log(format_args!("busy {}", u8::from(busy)));
        Ok(busy)
    }
    fn is_low(&mut self) -> Result<bool, Infallible> {
        self.is_high().map(|high| !high)
    }
}

impl DelayNs for Delay {
    fn delay_ns(&mut self, _: u32) {
        panic!("the driver should use millisecond delays");
    }
    fn delay_ms(&mut self, ms: u32) {
        self.0.log(format_args!("delay {ms}"));
    }
}

type MockEpd = Epd13in3k<Spi, Dc, Rst, Busy, Delay>;
type MockResult = Result<(), Error<Infallible, Infallible>>;

fn mock_epd() -> (MockEpd, Rc<Recorder>) {
    let recorder = Rc::new(Recorder::default());
    let epd = Epd13in3k::new(Interface {
        spi: Spi(recorder.clone()),
        dc: Dc(recorder.clone()),
        rst: Rst(recorder.clone()),
        busy: Busy(recorder.clone()),
        delay: Delay(recorder.clone()),
    });
    (epd, recorder)
}

/// Compiles the C driver together with `tests/c_reference`, once.
fn c_reference() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let harness = root.join("tests/c_reference");
        let driver = root.join("e-Paper/RaspberryPi_JetsonNano/c/lib/e-Paper");
        let source = driver.join("EPD_13in3k.c");
        assert!(
            source.exists(),
            "C driver not found, run `git submodule update --init`"
        );
        let binary = Path::new(env!("CARGO_TARGET_TMPDIR")).join("epd13in3k_c_reference");
        let status = Command::new("cc")
            .arg("-I")
            .arg(&harness)
            .arg("-I")
            .arg(&driver)
            .arg(harness.join("main.c"))
            .arg(source)
            .arg("-o")
            .arg(&binary)
            .status()
            .expect("cannot run cc");
        assert!(status.success(), "cannot compile the C driver");
        binary
    })
}

fn image(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| (i * 31 + (i >> 8) * 17 + 7) as u8)
        .collect()
}

fn c_trace(scenario: &str) -> String {
    let output = Command::new(c_reference()).arg(scenario).output().unwrap();
    assert!(output.status.success(), "unknown C scenario {scenario}");
    let trace = String::from_utf8(output.stdout).unwrap();
    assert!(!trace.is_empty());
    trace
}

fn rust_trace(run: impl FnOnce(&mut MockEpd) -> MockResult) -> String {
    let (mut epd, recorder) = mock_epd();
    epd.settings = Settings::STOCK;
    run(&mut epd).unwrap();
    recorder.trace.take()
}

fn assert_same_trace(expected: &str, actual: &str) {
    for (index, (c, rust)) in expected.lines().zip(actual.lines()).enumerate() {
        assert_eq!(c, rust, "C (left) and Rust (right) differ at event {index}");
    }
    assert_eq!(expected.lines().count(), actual.lines().count());
}

fn assert_parity(scenario: &str, run: impl FnOnce(&mut MockEpd) -> MockResult) {
    assert_same_trace(&c_trace(scenario), &rust_trace(run));
}

#[test]
fn init() {
    assert_parity("init", |epd| epd.init());
}

#[test]
fn init_partial() {
    // The only 0x40 is the one that makes the controller swap its RAM planes.
    let c = c_trace("init_partial");
    assert_eq!(c.matches("data 40\n").count(), 1);
    let expected = c.replace("data 40\n", "data 00\n");
    assert_same_trace(&expected, &rust_trace(|epd| epd.init_partial()));
}

#[test]
fn init_gray4() {
    assert_parity("init_gray4", |epd| epd.init_gray4());
}

#[test]
fn clear() {
    assert_parity("clear", |epd| epd.clear());
}

#[test]
fn fill_base() {
    assert_parity("fill_base", |epd| epd.fill_base(0xA5));
}

#[test]
fn display() {
    assert_parity("display", |epd| epd.display(&image(MONO_BUFFER_LEN)));
}

#[test]
fn display_base() {
    assert_parity("display_base", |epd| {
        epd.display_base(&image(MONO_BUFFER_LEN))
    });
}

#[test]
fn display_gray4() {
    assert_parity("display_gray4", |epd| {
        epd.display_gray4(&image(GRAY4_BUFFER_LEN))
    });
}

#[test]
fn sleep() {
    assert_parity("sleep", |epd| epd.sleep());
}

fn display_partial(epd: &mut MockEpd, region: Region) -> MockResult {
    epd.display_partial(&image(region.buffer_len().unwrap()), region)
}

/// Splits off what the Rust driver does after the refresh, but the C driver
/// doesn't: writing the region to the other RAM plane.
fn split_partial(trace: &str) -> (&str, &str) {
    let ram2 = trace.rfind("command 26\n").expect("RAM 2 is written");
    let cursor = trace[..ram2].rfind("command 4e\n").expect("cursor is set");
    trace.split_at(cursor)
}

/// The cursor position and the image, as sent with the given RAM command.
fn ram_write<'a>(trace: &'a str, command: &str) -> (&'a str, &'a str) {
    let start = trace.find("command 4e\n").unwrap();
    let (cursor, rest) = trace[start..].split_once(command).unwrap();
    let end = rest.find("command").unwrap_or(rest.len());
    (cursor, &rest[..end])
}

fn assert_partial_parity(c: &str, rust: &str) {
    let (refresh, after) = split_partial(rust);
    assert_same_trace(c, refresh);
    assert!(ram_write(refresh, "command 24\n") == ram_write(after, "command 26\n"));
}

#[test]
fn partial_demo() {
    let rust = rust_trace(|epd| display_partial(epd, Region::new(10, 150, 200, 50)));
    assert_partial_parity(&c_trace("partial_demo"), &rust);
}

/// Covers every combination of edge offsets.
#[test]
fn partial_alignments() {
    let c = c_trace("partial_alignments");
    // Each update starts by setting the window.
    let mut updates = c.split_inclusive("command 44\n").skip(1);
    for x in 500..516 {
        for width in 1..=24 {
            let rust = rust_trace(|epd| display_partial(epd, Region::new(x, 300, width, 2)));
            let update = updates.next().unwrap();
            let update = update.strip_suffix("command 44\n").unwrap_or(update);
            assert_partial_parity(&format!("command 44\n{update}"), &rust);
        }
    }
    assert_eq!(updates.next(), None);
}

/// The C driver only sends 16064 of the 81600 bytes, due to a 16-bit overflow.
#[test]
fn partial_full_screen_is_complete() {
    let rust = rust_trace(|epd| display_partial(epd, Region::new(0, 0, 960, 680)));
    let (refresh, after) = split_partial(&rust);
    let (_, sent) = ram_write(refresh, "command 24\n");
    assert_eq!(sent.lines().count(), MONO_BUFFER_LEN);
    assert!(ram_write(refresh, "command 24\n") == ram_write(after, "command 26\n"));

    let c = c_trace("partial_full_screen");
    let (_, sent_by_c) = ram_write(&c, "command 24\n");
    assert_eq!(sent_by_c.lines().count(), MONO_BUFFER_LEN % 65_536);
    assert!(sent.starts_with(sent_by_c));
}

#[test]
fn invalid_input_is_rejected_before_any_traffic() {
    let (mut epd, recorder) = mock_epd();
    assert_eq!(
        epd.display(&[0; 10]),
        Err(Error::BufferSize {
            expected: MONO_BUFFER_LEN,
            actual: 10
        })
    );
    assert_eq!(
        epd.display_partial(&[], Region::new(960, 0, 8, 1)),
        Err(Error::InvalidRegion)
    );
    assert!(recorder.trace.borrow().is_empty());
}

#[test]
fn busy_timeout_stops_the_driver() {
    let (mut epd, _) = mock_epd();
    epd.settings.busy_timeout_ms = Some(0);
    assert_eq!(epd.clear(), Err(Error::BusyTimeout));
}

#[test]
fn sharp_mono_equals_a_black_and_white_gray4_image() {
    let mono = image(MONO_BUFFER_LEN);
    let double_bits = |byte: u8| {
        (0..8).fold(0u16, |bits, i| {
            (bits << 2) | (u16::from(byte >> (7 - i) & 1) * 0b11)
        })
    };
    let gray4: Vec<u8> = mono
        .iter()
        .flat_map(|&byte| double_bits(byte).to_be_bytes())
        .collect();

    let (mut sharp, sharp_recorder) = mock_epd();
    sharp.display_mono_sharp(&mono).unwrap();
    let (mut gray, gray_recorder) = mock_epd();
    gray.display_gray4(&gray4).unwrap();
    assert!(*sharp_recorder.trace.borrow() == *gray_recorder.trace.borrow());
}
