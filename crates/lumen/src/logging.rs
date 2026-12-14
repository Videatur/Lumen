//! Logging to `%LOCALAPPDATA%\Lumen\logs\<name>.log` (plus stderr); the
//! index service and elevated processes log to `%ProgramData%\Lumen\logs`
//! (admin-only).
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

/// Initialises the global logger; returns the log file's path. An
/// elevated process (setup, uninstall, index helper) logs to the
/// admin-only folder of the service instead: renaming and creating files
/// as administrator in `%LOCALAPPDATA%`, which any program of the user can
/// change, could be redirected to any file of the system.
pub fn init(name: &str) -> Option<PathBuf> {
    if lumen_windows::is_elevated() {
        return init_service(name);
    }
    init_in(Config::log_dir(), name)
}

/// Like [`init`], for the index service (`SYSTEM`, whose profile is out of
/// sight) and elevated processes: logs to `%ProgramData%\Lumen\logs`.
/// The folder is made admin-only first: one an ordinary user created
/// could redirect the log's rename and creation, done as `SYSTEM`, to any
/// file. If that fails, the service logs nowhere.
pub fn init_service(name: &str) -> Option<PathBuf> {
    match lumen_windows::service_log_dir() {
        Ok(dir) => init_in(Some(dir), name),
        Err(err) => {
            let path = init_in(None, name);
            log::error!("no log file: {err}");
            path
        }
    }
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
