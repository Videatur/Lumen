//! Logging to `%LOCALAPPDATA%\Lumen\logs\<name>.log` (plus stderr); the
//! index service logs to `%ProgramData%\Lumen\logs`.
//!
//! Each start truncates the log; the previous run is kept as
//! `<name>.old.log`. The level comes from `RUST_LOG` (default `info`;
//! `RUST_LOG=debug` also logs every file-system change seen).

use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use lumen_core::Config;
use lumen_windows::ProcessMemory;

/// Writes every record to the log file and to stderr.
struct Tee {
    file: Option<File>,
}

impl Write for Tee {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(file) = &mut self.file {
            file.write_all(buf)?;
        }
        // Release builds have no console: stderr then discards the bytes.
        let _ = io::stderr().write_all(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(file) = &mut self.file {
            file.flush()?;
        }
        io::stderr().flush()
    }
}

fn open_log(dir: Option<PathBuf>, name: &str) -> Option<(PathBuf, File)> {
    let dir = dir?;
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{name}.log"));
    let _ = std::fs::rename(&path, dir.join(format!("{name}.old.log")));
    let file = File::create(&path).ok()?;
    Some((path, file))
}

/// Initialises the global logger; returns the log file's path.
pub fn init(name: &str) -> Option<PathBuf> {
    init_in(Config::log_dir(), name)
}

/// Like [`init`], for the index service: it runs as `SYSTEM`, whose
/// profile is out of sight, so it logs to `%ProgramData%\Lumen\logs`.
pub fn init_service(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("ProgramData").map(|d| PathBuf::from(d).join("Lumen").join("logs"));
    init_in(dir, name)
}

fn init_in(dir: Option<PathBuf>, name: &str) -> Option<PathBuf> {
    let (path, file) = open_log(dir, name).unzip();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .write_style(env_logger::WriteStyle::Never)
        .format_timestamp_millis()
        .target(env_logger::Target::Pipe(Box::new(Tee { file })))
        .init();
    std::panic::set_hook(Box::new(|info| {
        log::error!("panic: {info}");
    }));
    log::info!(
        "{name} {} started (pid {})",
        env!("CARGO_PKG_VERSION"),
        std::process::id()
    );
    path
}

/// Logs the process memory once after start-up, then every `every`.
pub fn log_memory_periodically(first: Duration, every: Duration) {
    let spawned = std::thread::Builder::new()
        .name("lumen-memory-log".into())
        .spawn(move || {
            std::thread::sleep(first);
            loop {
                if let Some(memory) = ProcessMemory::current() {
                    log::info!("process memory: {memory}");
                }
                std::thread::sleep(every);
            }
        });
    if let Err(err) = spawned {
        log::warn!("cannot start the memory log: {err}");
    }
}
