use core::cell;

// Possible Values:
//
// ╔═══════════╦══════════════╦═══════════════════╗
// ║ PRESCALER ║ TIMER_COUNTS ║ Overflow Interval ║
// ╠═══════════╬══════════════╬═══════════════════╣
// ║        64 ║          250 ║              1 ms ║
// ║       256 ║          125 ║              2 ms ║
// ║       256 ║          250 ║              4 ms ║
// ║      1024 ║          125 ║              8 ms ║
// ║      1024 ║          250 ║             16 ms ║
// ╚═══════════╩══════════════╩═══════════════════╝

pub trait OverflowConfig {
    const PRESCALER: u32;
    const TIMER_COUNTS: u32;
    const OVERFLOW_MS: u32 = Self::PRESCALER * Self::TIMER_COUNTS / 16000;
}

/// Configuration type for 1ms timer overflow interval
pub struct Overflow1ms;

impl OverflowConfig for Overflow1ms {
    const PRESCALER: u32 = 64;
    const TIMER_COUNTS: u32 = 250;
}

/// Configuration type for 2ms timer overflow interval
pub struct Overflow2ms;

impl OverflowConfig for Overflow2ms {
    const PRESCALER: u32 = 256;
    const TIMER_COUNTS: u32 = 125;
}

/// Configuration type for 4ms timer overflow interval
pub struct Overflow4ms;

impl OverflowConfig for Overflow4ms {
    const PRESCALER: u32 = 256;
    const TIMER_COUNTS: u32 = 250;
}

/// Configuration type for 8ms timer overflow interval
pub struct Overflow8ms;

impl OverflowConfig for Overflow8ms {
    const PRESCALER: u32 = 1024;
    const TIMER_COUNTS: u32 = 125;
}

/// Configuration type for 16ms timer overflow interval
pub struct Overflow16ms;

impl OverflowConfig for Overflow16ms {
    const PRESCALER: u32 = 1024;
    const TIMER_COUNTS: u32 = 250;
}

pub struct Timer<Ovf> {
    _cfg: core::marker::PhantomData<Ovf>,
}

impl<Ovf: OverflowConfig> Timer<Ovf> {
    pub fn init(tc0: arduino_hal::pac::TC0) {
        // Configure the timer for the specified interval (in CTC mode)
        // and enable its interrupt.
        tc0.tccr0a().write(|w| w.wgm0().ctc());
        tc0.ocr0a().write(|w| w.set(Ovf::TIMER_COUNTS as u8));
        tc0.tccr0b().write(|w| match Ovf::PRESCALER {
            8 => w.cs0().prescale_8(),
            64 => w.cs0().prescale_64(),
            256 => w.cs0().prescale_256(),
            1024 => w.cs0().prescale_1024(),
            _ => panic!(),
        });
        tc0.timsk0().write(|w| w.ocie0a().set_bit());

        // Reset the global counter
        avr_device::interrupt::free(|cs| {
            COUNTER.borrow(cs).set(0);
        });

        unsafe {
            avr_device::interrupt::enable();
        }
    }

    pub fn now() -> u32 {
        avr_device::interrupt::free(|cs| COUNTER.borrow(cs).get()) * Ovf::OVERFLOW_MS
    }
}


static COUNTER: avr_device::interrupt::Mutex<cell::Cell<u32>> =
    avr_device::interrupt::Mutex::new(cell::Cell::new(0));


#[avr_device::interrupt(atmega328p)]
fn TIMER0_COMPA() {
    avr_device::interrupt::free(|cs| {
        let counter_cell = COUNTER.borrow(cs);
        let counter = counter_cell.get();
        counter_cell.set(counter + 1);
    })
}
