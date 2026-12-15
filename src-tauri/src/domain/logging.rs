//! Logging port — domain-side logging abstraction.
//!
//! The concrete file logger lives in `infrastructure::logger` and registers
//! itself here at startup via [`set_logger`]. Domain and application code
//! depend only on this port, never on the infrastructure implementation.

use std::sync::{Mutex, OnceLock};

/// Log level enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            LogLevel::Trace => "TRACE",
            LogLevel::Debug => "DEBUG",
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "trace" => Some(LogLevel::Trace),
            "debug" => Some(LogLevel::Debug),
            "info" => Some(LogLevel::Info),
            "warn" => Some(LogLevel::Warn),
            "error" => Some(LogLevel::Error),
            _ => None,
        }
    }
}

/// Logging port — implemented by infrastructure (e.g. the file logger).
pub trait Logger: Send + Sync {
    fn log(&self, level: LogLevel, module: &str, message: &str);

    fn debug(&self, module: &str, message: &str) {
        self.log(LogLevel::Debug, module, message);
    }

    fn info(&self, module: &str, message: &str) {
        self.log(LogLevel::Info, module, message);
    }

    fn warn(&self, module: &str, message: &str) {
        self.log(LogLevel::Warn, module, message);
    }

    fn error(&self, module: &str, message: &str) {
        self.log(LogLevel::Error, module, message);
    }
}

/// Fallback logger used before the concrete logger is registered.
struct NoopLogger;

impl Logger for NoopLogger {
    fn log(&self, _level: LogLevel, _module: &str, _message: &str) {}
}

static NOOP_LOGGER: NoopLogger = NoopLogger;

static LOGGER: OnceLock<&'static dyn Logger> = OnceLock::new();

/// Global minimum log level (can be changed at runtime).
static MIN_LOG_LEVEL: OnceLock<Mutex<LogLevel>> = OnceLock::new();

/// Register the concrete logger. Called once at startup by the composition root.
pub fn set_logger(logger: &'static dyn Logger) {
    let _ = LOGGER.set(logger);
}

/// Get the registered logger (no-op until [`set_logger`] runs).
pub fn logger() -> &'static dyn Logger {
    LOGGER.get().copied().unwrap_or(&NOOP_LOGGER)
}

/// Set the minimum log level for filtering.
pub fn set_min_log_level(level: LogLevel) {
    *MIN_LOG_LEVEL
        .get_or_init(|| Mutex::new(level))
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = level;
}

/// Get the default log level from the RUST_LOG environment variable, or ERROR if not set.
fn default_log_level_from_env() -> LogLevel {
    std::env::var("RUST_LOG")
        .ok()
        .and_then(|val| LogLevel::parse(&val))
        .unwrap_or(LogLevel::Error)
}

/// Get the current minimum log level.
pub fn get_min_log_level() -> LogLevel {
    MIN_LOG_LEVEL
        .get()
        .map(|lock| *lock.lock().unwrap_or_else(|e| e.into_inner()))
        .unwrap_or_else(default_log_level_from_env)
}

/// Get the current minimum log level as a string.
pub fn get_min_log_level_str() -> String {
    get_min_log_level().as_str().to_string()
}

/// Check if a log level passes the current minimum-level filter.
pub fn should_log(level: LogLevel) -> bool {
    level >= get_min_log_level()
}
