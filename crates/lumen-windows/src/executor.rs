//! Carries out [`Action`]s with the Windows shell.

use std::ffi::OsStr;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use lumen_core::games::{GameLaunch, LaunchTarget};
use lumen_core::platform::ActionExecutor;
use lumen_core::{Action, Error, Result, SystemCommand};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHEmptyRecycleBinW, ShellExecuteExW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use crate::com::{ComGuard, win_err};
use crate::secure::owned_by_trusted;
use crate::volumes::is_local_path;

/// Carries out actions with the shell (`ShellExecuteW`) and system APIs.
#[derive(Debug, Default, Clone, Copy)]
pub struct ShellExecutor;

impl ActionExecutor for ShellExecutor {
    fn execute(&self, action: &Action) -> Result<()> {
        let _com = ComGuard::apartment()?;
        match action {
            Action::LaunchApp { launch_id } => {
                shell_open(OsStr::new(&format!(r"shell:AppsFolder\{launch_id}")))
            }
            Action::LaunchGame { launch, .. } => launch_game(launch),
            Action::OpenPath(path) => shell_open(path.as_os_str()),
            Action::RevealPath(path) => reveal(path),
            Action::OpenUrl(url) => {
                let lower = url.to_ascii_lowercase();
                if !(lower.starts_with("https://") || lower.starts_with("http://")) {
                    return Err(Error::Platform(format!("refusing non-web URL {url}")));
                }
                // The browser gets the address on its command line: a quote
                // or a space there could add arguments of its own.
                if url.contains(|c: char| c == '"' || c.is_whitespace() || c.is_control()) {
                    return Err(Error::Platform(
                        "refusing a URL with quotes or spaces".into(),
                    ));
                }
                shell_open(OsStr::new(url))
            }
            Action::OpenSetting(uri) => {
                if !uri.to_ascii_lowercase().starts_with("ms-settings:") {
                    return Err(Error::Platform(format!("refusing non-settings URI {uri}")));
                }
                shell_open(OsStr::new(uri))
            }
            Action::System(command) => run_system(*command),
            Action::CopyToClipboard(_) => Err(Error::Unsupported("clipboard is handled by the UI")),
            Action::Snippets(_) => Err(Error::Unsupported(
                "the snippet views are handled by the UI",
            )),
            Action::Notes(_) | Action::OpenNote(_) => {
                Err(Error::Unsupported("the notes window is handled by the UI"))
            }
            Action::Timers(_) => Err(Error::Unsupported("the timers are handled by the UI")),
            Action::Clipboard(_) | Action::PasteClip(_) | Action::CopyClip(_) => Err(
                Error::Unsupported("the clipboard history is handled by the UI"),
            ),
        }
    }
}

fn shell_open(target: &OsStr) -> Result<()> {
    let file = HSTRING::from(target);
    // SAFETY: every string argument is a valid NUL-terminated wide string
    // that outlives the call; null optional arguments are allowed.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a fake HINSTANCE: values above 32 mean success.
    let code = result.0 as usize;
    if code > 32 {
        Ok(())
    } else {
        Err(Error::Platform(format!(
            "ShellExecuteW failed with code {code} for {}",
            target.display()
        )))
    }
}

/// Starts a game: only an existing executable on a local drive that no
/// other ordinary user owns, a packaged app or a game launcher's URI (see
/// [`LaunchTarget::classify`]).
fn launch_game(launch: &GameLaunch) -> Result<()> {
    let allowed = match LaunchTarget::classify(&launch.target) {
        Some(LaunchTarget::Executable(path)) => {
            is_local_path(&path) && path.is_file() && owned_by_trusted(&path)
        }
        Some(LaunchTarget::AppsFolder | LaunchTarget::Uri) => true,
        None => false,
    };
    let dir_ok = launch
        .dir
        .as_ref()
        .is_none_or(|d| is_local_path(d) && d.is_dir());
    let args_ok = launch
        .args
        .as_deref()
        .is_none_or(|a| !a.contains(['\0', '\n', '\r']));
    if !(allowed && dir_ok && args_ok) {
        return Err(Error::Platform(format!(
            "refusing to start game target {}",
            launch.target
        )));
    }
    let file = HSTRING::from(launch.target.as_str());
    let args = launch.args.as_deref().map(HSTRING::from);
    let dir = launch.dir.as_ref().map(|d| HSTRING::from(d.as_os_str()));
    let pcwstr = |s: &Option<HSTRING>| s.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0),
        fMask: SEE_MASK_NOASYNC,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: pcwstr(&args),
        lpDirectory: pcwstr(&dir),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` is fully initialised and its strings outlive the call.
    unsafe { ShellExecuteExW(&raw mut info) }
        .map_err(|e| win_err(&format!("ShellExecuteExW({})", launch.target), &e))
}

/// `%SystemRoot%\<name>`; avoids resolving system tools through `PATH`.
fn system_root_file(relative: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&root).join(relative)
}

fn reveal(path: &Path) -> Result<()> {
    // Explorer parses its own command line: the path must be quoted after
    // the comma, which `Command::arg` would escape incorrectly.
    Command::new(system_root_file("explorer.exe"))
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(drop)
        .map_err(|e| Error::Platform(format!("cannot start explorer: {e}")))
}

fn shutdown_exe(args: &[&str]) -> Result<()> {
    Command::new(system_root_file(r"System32\shutdown.exe"))
        .args(args)
        .spawn()
        .map(drop)
        .map_err(|e| Error::Platform(format!("cannot start shutdown.exe: {e}")))
}

fn run_system(command: SystemCommand) -> Result<()> {
    match command {
        SystemCommand::Lock => {
            // SAFETY: no arguments; fails only if the session cannot be locked.
            unsafe { LockWorkStation() }.map_err(|e| win_err("LockWorkStation", &e))
        }
        SystemCommand::Sleep => {
            // SAFETY: no pointers involved.
            if unsafe { SetSuspendState(false, false, false) } {
                Ok(())
            } else {
                Err(Error::Platform("SetSuspendState failed".into()))
            }
        }
        SystemCommand::Shutdown => shutdown_exe(&["/s", "/t", "0"]),
        SystemCommand::Restart => shutdown_exe(&["/r", "/t", "0"]),
        SystemCommand::SignOut => shutdown_exe(&["/l"]),
        // Flags 0: Windows shows its own confirmation dialog.
        // SAFETY: a null root path means "all drives".
        SystemCommand::EmptyRecycleBin => unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), 0) }
            .map_err(|e| win_err("SHEmptyRecycleBinW", &e)),
        SystemCommand::OpenSettings => shell_open(OsStr::new("ms-settings:")),
        SystemCommand::TaskManager => {
            shell_open(system_root_file(r"System32\Taskmgr.exe").as_os_str())
        }
        SystemCommand::QuitLumen => Err(Error::Unsupported("quitting is handled by the UI")),
        SystemCommand::LumenSettings => {
            Err(Error::Unsupported("the settings view is handled by the UI"))
        }
        SystemCommand::ResetWindowPosition => Err(Error::Unsupported(
            "the window position is handled by the UI",
        )),
        SystemCommand::PickColor => Err(Error::Unsupported("the colour picker is run by the UI")),
    }
}
