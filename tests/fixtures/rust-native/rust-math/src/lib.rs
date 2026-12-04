use std::sync::atomic::{AtomicUsize, Ordering};

static DROPS: AtomicUsize = AtomicUsize::new(0);

pub fn add(left: i64, right: i64) -> i64 {
    left + right
}

pub fn drop_count() -> i64 {
    DROPS.load(Ordering::SeqCst) as i64
}

pub fn new_counter(value: i64) -> Counter {
    Counter { value }
}

pub struct Counter {
    value: i64,
}

impl Counter {
    pub fn value(&self) -> i64 {
        self.value
    }

    pub fn increment(&mut self, amount: i64) {
        self.value += amount;
    }

    pub fn into_value(self) -> i64 {
        self.value
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        DROPS.fetch_add(1, Ordering::SeqCst);
    }
}
