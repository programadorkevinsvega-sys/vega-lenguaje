use std::sync::atomic::{AtomicUsize, Ordering};

static DROPS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
pub enum Failure {
    EmptyInput,
    Forced,
}

#[derive(Debug)]
pub enum OtherFailure {
    Wrapped(Failure),
}

impl From<Failure> for OtherFailure {
    fn from(error: Failure) -> Self {
        Self::Wrapped(error)
    }
}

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

pub fn prefix(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or(text)
}

pub fn append_exclamation(text: &mut String) {
    text.push('!');
}

pub fn consume_text(text: String) -> i64 {
    text.len() as i64
}

pub fn checked_length(text: &str) -> Result<i64, Failure> {
    if text.is_empty() {
        Err(Failure::EmptyInput)
    } else {
        Ok(text.len() as i64)
    }
}

pub fn fail() -> Result<(), Failure> {
    Err(Failure::Forced)
}

pub struct TextSource {
    value: String,
}

pub fn new_text_source(value: String) -> TextSource {
    TextSource { value }
}

impl TextSource {
    pub fn source_view(&self) -> &str {
        &self.value
    }

    pub fn replace_source(&mut self, value: String) {
        self.value = value;
    }
}

pub fn count_chars(text: &str) -> i64 {
    text.chars().count() as i64
}

pub fn make_text() -> String {
    "Rust-owned".to_string()
}

pub fn checked_text(text: &str) -> Result<String, Failure> {
    if text.is_empty() {
        Err(Failure::EmptyInput)
    } else {
        Ok(text.to_uppercase())
    }
}


/// Prueba que los panics siguen siendo panics nativos y no se convierten
/// automáticamente en errores Result de Vega.
pub fn panic_probe() {
    panic!("native Rust panic probe");
}
