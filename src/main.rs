#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]

// use arduino_hal::prelude::*;
use arduino_hal::simple_pwm::{IntoPwmPin, Prescaler, Timer1Pwm};

use panic_halt as _;

mod millis;

type Millis = millis::Timer<millis::Overflow4ms>;

const LIGHT_ON_MS: u32 = 8000;
const EASE_IN_MS: u32 = 800;
const INTENSITY_ON: u8 = 100;
const INTENSITY_OFF: u8 = 0;
const LDR_THRESHOLD: u16 = 950;
const LDR_HYSTERESIS: u16 = 150;
const DEBOUNCE_MS: u32 = 300;

enum State {
    On,
    Off,
    EaseOn(EaseIn),
    EaseOff(EaseIn),
}

#[inline(always)]
fn time_elapsed(from: u32, to: u32) -> u32 {
    to.wrapping_sub(from) // wrapping handles millis overflow
}

struct EaseIn {
    start: u32,
    current: u32,
    duration: u32,
    from_value: u8,
    to_value: u8,
}

enum StepResult {
    InProgress(u8),
    Done(u8),
}

impl EaseIn {
    fn new(duration: u32, from_value: u8, to_value: u8) -> Self {
        let start = Millis::now();
        EaseIn {
            start,
            current: start,
            duration,
            from_value,
            to_value,
        }
    }

    fn step(&mut self) -> StepResult {
        let current = Millis::now();

        self.current = current;
        let elapsed = time_elapsed(self.start, current);

        if elapsed >= self.duration {
            StepResult::Done(self.to_value)
        } else {
            // fixed point math
            const SCALING_FACTOR: u32 = 65536;
            let t = (elapsed * SCALING_FACTOR) / self.duration;
            let t2 = (t * t) / SCALING_FACTOR;
            let t3 = (t2 * t) / SCALING_FACTOR;

            // smoothstep interpolation
            let smooth = 3 * t2 as i32 - 2 * t3 as i32;
            let span = self.to_value as i32 - self.from_value as i32; // signed delta

            let value = self.from_value as i32 + (span * smooth) / SCALING_FACTOR as i32;

            let duty = value.clamp(0, 255) as u8;
            StepResult::InProgress(duty)
        }
    }

    fn invert(&self) -> EaseIn {
        let time_remaining = self.start + self.duration - self.current;
        EaseIn {
            start: self.current - time_remaining,
            current: self.current,
            duration: self.duration,
            from_value: self.to_value,
            to_value: self.from_value,
        }
    }
}

struct Debounce {
    last_low: u32,
}

impl Debounce {
    fn new(now: u32) -> Self {
        Debounce { last_low: now }
    }

    fn check(&mut self, high: bool, now: u32) -> bool {
        if high {
            if time_elapsed(self.last_low, now) > DEBOUNCE_MS {
                return true;
            }
        } else {
            self.last_low = now;
        }
        false
    }
}

#[arduino_hal::entry]
fn main() -> ! {
    let dp = arduino_hal::Peripherals::take().unwrap();
    let pins = arduino_hal::pins!(dp);
    let mut led = pins.d13.into_output();

    let mut adc = arduino_hal::Adc::new(dp.ADC, Default::default());
    let mut timer1 = Timer1Pwm::new(dp.TC1, Prescaler::Prescale64);
    // let mut serial = arduino_hal::default_serial!(dp, pins, 9600);

    let sensor1 = pins.d2.into_floating_input();
    let sensor2 = pins.d3.into_floating_input();
    let ldr = pins.a0.into_analog_input(&mut adc);
    let mut led_strip = pins.d9.into_output().into_pwm(&mut timer1);

    let mut set_led_strip = |duty: u8| {
        led_strip.set_duty(duty);
        if duty == 0 {
            led_strip.disable();
        } else {
            led_strip.enable();
        }
    };

    set_led_strip(INTENSITY_OFF);

    Millis::init(dp.TC0);

    let mut state = State::Off;
    let now = Millis::now();
    let mut last_presence = now;
    let mut s1_debounce = Debounce::new(now);
    let mut s2_debounce = Debounce::new(now);
    let mut day_light = true;

    arduino_hal::delay_ms(100);

    loop {
        let now = Millis::now();
        let ldr_val = ldr.analog_read(&mut adc);
        let s1 = sensor1.is_high();
        let s2 = sensor2.is_high();
        let sensor1_val = s1_debounce.check(s1, now);
        let sensor2_val = s2_debounce.check(s2, now);

        if day_light && ldr_val >= LDR_THRESHOLD {
            day_light = false;
        } else if !day_light && ldr_val < (LDR_THRESHOLD - LDR_HYSTERESIS) {
            day_light = true;
        }

        if sensor1_val || sensor2_val {
            last_presence = now;
        }

        let presence = time_elapsed(last_presence, now) < LIGHT_ON_MS;
        let should_be_on = presence && !day_light;

        if presence {
            led.set_high();
        } else {
            led.set_low();
        }

        match &mut state {
            State::Off => {
                set_led_strip(INTENSITY_OFF);
                if should_be_on {
                    state = State::EaseOn(EaseIn::new(EASE_IN_MS, INTENSITY_OFF, INTENSITY_ON));
                }
            }
            State::On => {
                set_led_strip(INTENSITY_ON);
                if !should_be_on {
                    state = State::EaseOff(EaseIn::new(EASE_IN_MS, INTENSITY_ON, INTENSITY_OFF));
                }
            }
            State::EaseOn(ease_in) => match ease_in.step() {
                StepResult::InProgress(duty) => {
                    set_led_strip(duty);
                }
                StepResult::Done(duty) => {
                    set_led_strip(duty);
                    state = State::On
                }
            },
            State::EaseOff(ease_in) => match ease_in.step() {
                StepResult::InProgress(duty) => {
                    set_led_strip(duty);
                    if should_be_on {
                        state = State::EaseOn(ease_in.invert());
                    }
                }
                StepResult::Done(duty) => {
                    set_led_strip(duty);
                    state = State::Off;
                }
            },
        }
    }
}
