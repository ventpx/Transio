//! Each level has a bounded wait. A timed-out Vision job owns its slot until
//! the native call exits, so another query cannot accumulate stalled workers.
use std::{
    sync::{Condvar, Mutex, mpsc},
    time::{Duration, Instant},
};

pub const DEADLINE: Duration = Duration::from_secs(5);
pub static ACCURATE: Slot = Slot::new();
pub static FAST: Slot = Slot::new();

pub struct Slot {
    busy: Mutex<bool>,
    idle: Condvar,
}

impl Slot {
    const fn new() -> Self {
        Self {
            busy: Mutex::new(false),
            idle: Condvar::new(),
        }
    }

    pub fn run<T: Send + 'static>(
        &'static self,
        budget: Duration,
        perform: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let start = Instant::now();
        let busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        let (mut busy, _) = self
            .idle
            .wait_timeout_while(busy, budget, |v| *v)
            .unwrap_or_else(|e| e.into_inner());
        if *busy || start.elapsed() >= budget {
            return Err("Vision OCR timed out while waiting for a slot.".into());
        }
        *busy = true;
        drop(busy);
        let permit = Permit(self);
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("vision-ocr".into())
            .spawn(move || {
                let result = perform();
                drop(permit);
                let _ = tx.send(result);
            })
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(budget.saturating_sub(start.elapsed()))
            .map_err(|error| {
                match error {
                    mpsc::RecvTimeoutError::Timeout => "Vision OCR timed out.",
                    mpsc::RecvTimeoutError::Disconnected => "Vision OCR worker stopped.",
                }
                .to_owned()
            })?
    }
}

struct Permit(&'static Slot);
impl Drop for Permit {
    fn drop(&mut self) {
        *self.0.busy.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.0.idle.notify_one();
    }
}

#[test]
fn timeout_holds_the_slot_until_the_underlying_request_exits() {
    static SLOT: Slot = Slot::new();
    let (tx, rx) = mpsc::channel();
    let timeout = Duration::from_millis(20);
    let result = SLOT.run(timeout, move || {
        let _ = rx.recv();
        Ok(())
    });
    assert!(result.is_err());
    assert!(SLOT.run(timeout, || Ok(())).is_err());
    tx.send(()).unwrap();
    assert_eq!(SLOT.run(DEADLINE, || Ok(42)), Ok(42));
}
