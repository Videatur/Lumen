//! Installing `Lumen` like any other Windows program, without a separate
//! setup package: `lumen.exe` is its own installer and uninstaller.
//!
//! A release build started from anywhere but `%ProgramFiles%\Lumen` acts
//! as the setup: it asks for administrator rights once (UAC), then
//!
//! * copies itself to `%ProgramFiles%\Lumen\lumen.exe` (stopping the
//!   service and closing a running Lumen when it updates),
//! * registers the `Lumen Index` service ([`crate::service`]),
//! * adds a Start menu shortcut for all users,
//! * adds the entry of Settings → Apps → Installed apps (icon, version,
//!   publisher, size, Uninstall),
//!
//! and starts the installed copy. Started again with the very same
//! executable, it just starts the installed copy, without a prompt.
//!
//! `lumen.exe --uninstall` (what the Uninstall button runs) removes all of
//! it, plus the "start with Windows" entry and the service's logs. The
//! user's settings in `%APPDATA%\Lumen` stay, as with most programs.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use lumen_core::{Error, Result, i18n};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
    TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MESSAGEBOX_STYLE, MessageBoxW,
};
use windows::core::{HSTRING, Interface as _, PCWSTR, PWSTR, w};

use crate::com::{ComGuard, take_co_string, win_err};
use crate::elevation::{is_elevated, spawn_self_elevated};
use crate::service;

/// Installs or updates (elevating itself if needed).
pub const INSTALL_ARG: &str = "--install";
/// Uninstalls (elevating itself if needed).
pub const UNINSTALL_ARG: &str = "--uninstall";
/// With [`UNINSTALL_ARG`]: no message at the end.
const QUIET_ARG: &str = "--quiet";
/// With [`UNINSTALL_ARG`]: this is the copy in `%TEMP%`, which can delete
/// the installation folder (a running executable cannot delete itself).
const FROM_TEMP_ARG: &str = "--from-temp";

const UNINSTALL_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Lumen");
const PUBLISHER: &str = "Videatur";

/// `%ProgramFiles%\Lumen`.
pub fn install_dir() -> Option<PathBuf> {
    std::env::var_os("ProgramFiles").map(|dir| Path::new(&dir).join("Lumen"))
}

/// `%ProgramFiles%\Lumen\lumen.exe`.
pub fn installed_exe() -> Option<PathBuf> {
    install_dir().map(|dir| dir.join("lumen.exe"))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// True if this process is the installed copy.
pub fn is_installed_copy() -> bool {
    match (std::env::current_exe(), installed_exe()) {
        (Ok(current), Some(installed)) => same_file(&current, &installed),
        _ => false,
    }
}

/// True if `installed` exists and has the same bytes as this executable.
fn installed_is_current(installed: &Path) -> bool {
    let Ok(current) = std::env::current_exe() else {
        return false;
    };
    match (std::fs::read(&current), std::fs::read(installed)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// What a release build started outside the installation should do.
pub enum Setup {
    /// Installed and identical: start the installed copy and exit.
    RunInstalled(PathBuf),
    /// Missing or different: install or update it.
    Install,
}

/// What a start outside the installation folder should do: install, or
/// start the installed copy when it is identical to this executable.
pub fn setup_action() -> Setup {
    match installed_exe() {
        Some(installed) if installed_is_current(&installed) => Setup::RunInstalled(installed),
        _ => Setup::Install,
    }
}

/// Starts the installed copy (with this process's rights: not elevated).
pub fn launch_installed() -> Result<()> {
    let exe = installed_exe().ok_or_else(|| Error::Platform("%ProgramFiles% is not set".into()))?;
    Command::new(&exe)
        .spawn()
        .map(drop)
        .map_err(|e| Error::Platform(format!("cannot start {}: {e}", exe.display())))
}

/// Runs this executable elevated with `args` and waits for it.
/// `Ok(false)`: the user refused the UAC prompt.
fn run_elevated(args: &str) -> Result<bool> {
    let Some(process) = spawn_self_elevated(args)? else {
        return Ok(false);
    };
    let handle = HANDLE(process.as_raw_handle());
    let mut code = 0u32;
    // SAFETY: `process` is a live process handle owned here.
    unsafe {
        WaitForSingleObject(handle, INFINITE);
        GetExitCodeProcess(handle, &raw mut code).map_err(|e| win_err("GetExitCodeProcess", &e))?;
    }
    if code == 0 {
        Ok(true)
    } else {
        Err(Error::Platform(format!(
            "lumen.exe {args} exited with code {code} (see the logs in %LOCALAPPDATA%\\Lumen\\logs)"
        )))
    }
}

/// Installs, updates or repairs with one UAC prompt. `Ok(false)`: refused.
pub fn install_elevated() -> Result<bool> {
    if is_elevated() {
        install().map(|()| true)
    } else {
        run_elevated(INSTALL_ARG)
    }
}

/// `--install`: installs or updates. Run elevated, it does the work;
/// otherwise it asks for elevation, then starts the installed copy.
pub fn run_install() -> Result<()> {
    if is_elevated() {
        return install();
    }
    if !run_elevated(INSTALL_ARG)? {
        return Err(Error::Platform("administrator rights refused".into()));
    }
    launch_installed()
}

// ------------------------------------------------------------ processes

/// Ends every process running `exe`, except this one.
fn terminate_instances(exe: &Path) {
    let mut ids = vec![0u32; 4096];
    let mut needed = 0u32;
    let size = u32::try_from(ids.len() * 4).unwrap_or(0);
    // SAFETY: the buffer holds `size` bytes.
    if unsafe { EnumProcesses(ids.as_mut_ptr(), size, &raw mut needed) }.is_err() {
        return;
    }
    ids.truncate(needed as usize / 4);
    let me = std::process::id();
    for id in ids.into_iter().filter(|&id| id != 0 && id != me) {
        // SAFETY: plain FFI call; the handle is owned below.
        let Ok(handle) = (unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                false,
                id,
            )
        }) else {
            continue;
        };
        // SAFETY: OpenProcess succeeded; we own the handle.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        let raw = HANDLE(handle.as_raw_handle());
        let mut buffer = [0u16; 1024];
        let mut len = u32::try_from(buffer.len()).unwrap_or(0);
        // SAFETY: the buffer and its length in characters are valid.
        let named = unsafe {
            QueryFullProcessImageNameW(
                raw,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &raw mut len,
            )
        };
        if named.is_err() {
            continue;
        }
        let image = PathBuf::from(String::from_utf16_lossy(&buffer[..len as usize]));
        if same_file(&image, exe) {
            log::info!("closing Lumen (process {id})");
            // SAFETY: the handle has PROCESS_TERMINATE access.
            unsafe {
                let _ = TerminateProcess(raw, 0);
                WaitForSingleObject(raw, 5000);
            }
        }
    }
}

/// Retries `op` for a few seconds: files stay locked briefly after the
/// process using them has ended.
fn retry(what: &str, mut op: impl FnMut() -> std::io::Result<()>) -> Result<()> {
    let mut attempt = 0;
    loop {
        match op() {
            Ok(()) => return Ok(()),
            Err(err) if attempt < 20 => {
                log::debug!("{what} failed ({err}); retrying");
                attempt += 1;
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(err) => return Err(Error::Platform(format!("{what}: {err}"))),
        }
    }
}

// ------------------------------------------------------------- install

/// The installation proper; needs administrator rights.
fn install() -> Result<()> {
    let source =
        std::env::current_exe().map_err(|e| Error::Platform(format!("current_exe: {e}")))?;
    let dir = install_dir().ok_or_else(|| Error::Platform("%ProgramFiles% is not set".into()))?;
    let target = dir.join("lumen.exe");
    log::info!("installing {} into {}", source.display(), dir.display());

    if !same_file(&source, &target) {
        // Updating: the old service and launcher hold the file.
        service::stop_installed()?;
        terminate_instances(&target);
        std::fs::create_dir_all(&dir)
            .map_err(|e| Error::Platform(format!("cannot create {}: {e}", dir.display())))?;
        retry(&format!("copy to {}", target.display()), || {
            std::fs::copy(&source, &target).map(drop)
        })?;
    }
    service::register(&target)?;
    if let Err(err) = create_shortcut(&target) {
        log::warn!("Start menu shortcut: {err}");
    }
    write_uninstall_entry(&dir, &target)?;
    log::info!("Lumen {} installed", env!("CARGO_PKG_VERSION"));
    Ok(())
}

/// `…\ProgramData\Microsoft\Windows\Start Menu\Programs\Lumen.lnk`.
fn shortcut_path() -> Result<PathBuf> {
    // SAFETY: valid known-folder id; the returned string is ours.
    let folder = unsafe { SHGetKnownFolderPath(&FOLDERID_CommonPrograms, KF_FLAG_DEFAULT, None) }
        .map_err(|e| win_err("SHGetKnownFolderPath", &e))?;
    // SAFETY: SHGetKnownFolderPath allocates with CoTaskMemAlloc.
    let folder = unsafe { take_co_string(folder) }
        .ok_or_else(|| Error::Platform("empty Start menu folder".into()))?;
    Ok(Path::new(&folder).join("Lumen.lnk"))
}

fn create_shortcut(target: &Path) -> Result<()> {
    let _com = ComGuard::apartment()?;
    let path = shortcut_path()?;
    let dir = target.parent().unwrap_or(target);
    // SAFETY: COM is initialised on this thread; every string outlives the call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| win_err("CoCreateInstance(ShellLink)", &e))?;
        link.SetPath(&HSTRING::from(target.as_os_str()))
            .map_err(|e| win_err("IShellLinkW::SetPath", &e))?;
        link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))
            .map_err(|e| win_err("IShellLinkW::SetWorkingDirectory", &e))?;
        link.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)
            .map_err(|e| win_err("IShellLinkW::SetIconLocation", &e))?;
        link.SetDescription(&HSTRING::from("Lumen"))
            .map_err(|e| win_err("IShellLinkW::SetDescription", &e))?;
        link.cast::<IPersistFile>()
            .and_then(|file| file.Save(&HSTRING::from(path.as_os_str()), true))
            .map_err(|e| win_err("IPersistFile::Save", &e))?;
    }
    log::info!("Start menu shortcut: {}", path.display());
    Ok(())
}

/// A registry key opened for writing, closed when dropped.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key was opened by RegCreateKeyExW.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    fn create(root: HKEY, path: PCWSTR) -> Result<Self> {
        let mut key = HKEY::default();
        // SAFETY: valid root and path; `key` is a valid out-pointer.
        let status = unsafe {
            RegCreateKeyExW(
                root,
                path,
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &raw mut key,
                None,
            )
        };
        if status.is_err() {
            return Err(Error::Platform(format!(
                "RegCreateKeyExW: {}",
                windows::core::Error::from(status.to_hresult())
            )));
        }
        Ok(Self(key))
    }

    fn set_string(&self, name: &str, value: &str) -> Result<()> {
        let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
        // SAFETY: the bytes of a null-terminated UTF-16 string.
        let bytes =
            unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), data.len() * 2) };
        self.set(name, REG_SZ, bytes)
    }

    fn set_dword(&self, name: &str, value: u32) -> Result<()> {
        self.set(name, REG_DWORD, &value.to_le_bytes())
    }

    fn set(
        &self,
        name: &str,
        kind: windows::Win32::System::Registry::REG_VALUE_TYPE,
        bytes: &[u8],
    ) -> Result<()> {
        // SAFETY: the key is open for writing; `bytes` outlives the call.
        let status =
            unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, kind, Some(bytes)) };
        if status.is_err() {
            return Err(Error::Platform(format!(
                "RegSetValueExW({name}): {}",
                windows::core::Error::from(status.to_hresult())
            )));
        }
        Ok(())
    }
}

/// The entry of Settings → Apps → Installed apps (and Control Panel).
fn write_uninstall_entry(dir: &Path, exe: &Path) -> Result<()> {
    let key = Key::create(HKEY_LOCAL_MACHINE, UNINSTALL_KEY)?;
    let exe_text = exe.display().to_string();
    let size_kb = std::fs::metadata(exe).map_or(0, |m| m.len() / 1024);
    // SAFETY: plain FFI call.
    let today = unsafe { GetLocalTime() };
    key.set_string("DisplayName", "Lumen")?;
    key.set_string("DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    key.set_string("Publisher", PUBLISHER)?;
    key.set_string("DisplayIcon", &format!("{exe_text},0"))?;
    key.set_string("InstallLocation", &dir.display().to_string())?;
    key.set_string(
        "InstallDate",
        &format!("{:04}{:02}{:02}", today.wYear, today.wMonth, today.wDay),
    )?;
    key.set_string(
        "UninstallString",
        &format!("\"{exe_text}\" {UNINSTALL_ARG}"),
    )?;
    key.set_string(
        "QuietUninstallString",
        &format!("\"{exe_text}\" {UNINSTALL_ARG} {QUIET_ARG}"),
    )?;
    key.set_dword("EstimatedSize", u32::try_from(size_kb).unwrap_or(u32::MAX))?;
    key.set_dword("NoModify", 1)?;
    key.set_dword("NoRepair", 1)?;
    log::info!("Installed apps entry written");
    Ok(())
}

// ----------------------------------------------------------- uninstall

/// `--uninstall [--quiet]`: removes the installation. Elevates itself,
/// then continues from a copy in `%TEMP%`, so the installation folder,
/// this executable included, can be deleted.
pub fn run_uninstall(args: &[String]) -> Result<()> {
    let quiet = args.iter().any(|a| a == QUIET_ARG);
    let quiet_arg = if quiet { QUIET_ARG } else { "" };
    if !is_elevated() {
        return match run_elevated(&format!("{UNINSTALL_ARG} {quiet_arg}")) {
            Ok(_) => Ok(()), // refused: nothing to say
            Err(err) => {
                if !quiet {
                    message(&i18n::fill(i18n::t().settings.uninstall_failed, &err), true);
                }
                Err(err)
            }
        };
    }
    if !args.iter().any(|a| a == FROM_TEMP_ARG) {
        let current =
            std::env::current_exe().map_err(|e| Error::Platform(format!("current_exe: {e}")))?;
        let copy = std::env::temp_dir().join(format!("lumen-uninstall-{}.exe", std::process::id()));
        std::fs::copy(&current, &copy)
            .map_err(|e| Error::Platform(format!("cannot copy to {}: {e}", copy.display())))?;
        let mut child = Command::new(&copy);
        child.args([UNINSTALL_ARG, FROM_TEMP_ARG]);
        if quiet {
            child.arg(QUIET_ARG);
        }
        // Waits, so the Uninstall button sees the end of the work.
        let status = child
            .status()
            .map_err(|e| Error::Platform(format!("cannot run {}: {e}", copy.display())))?;
        return if status.success() {
            Ok(())
        } else {
            Err(Error::Platform(format!("uninstaller exited with {status}")))
        };
    }

    let result = uninstall();
    // This temporary copy goes at the next restart.
    if let Ok(me) = std::env::current_exe() {
        // SAFETY: plain FFI call with a valid path.
        let _ = unsafe {
            MoveFileExW(
                &HSTRING::from(me.as_os_str()),
                None,
                MOVEFILE_DELAY_UNTIL_REBOOT,
            )
        };
    }
    if !quiet {
        match &result {
            Ok(()) => message(i18n::t().settings.uninstalled, false),
            Err(err) => message(&i18n::fill(i18n::t().settings.uninstall_failed, err), true),
        }
    }
    result
}

fn uninstall() -> Result<()> {
    service::unregister()?;
    if let Some(exe) = installed_exe() {
        terminate_instances(&exe);
    }
    if let Some(dir) = install_dir().filter(|d| d.exists()) {
        retry(&format!("delete {}", dir.display()), || {
            std::fs::remove_dir_all(&dir)
        })?;
        log::info!("{} deleted", dir.display());
    }
    if let Ok(path) = shortcut_path()
        && path.exists()
    {
        let _ = std::fs::remove_file(&path);
    }
    // SAFETY: plain FFI call with static strings.
    let _ = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, UNINSTALL_KEY) };
    if let Err(err) = crate::autostart::set_launch_at_startup(false, false) {
        log::warn!("{err}");
    }
    if let Some(data) = std::env::var_os("ProgramData") {
        let _ = std::fs::remove_dir_all(Path::new(&data).join("Lumen"));
    }
    log::info!("Lumen uninstalled");
    Ok(())
}

/// A message box titled "Lumen".
pub fn message(text: &str, error: bool) {
    let style: MESSAGEBOX_STYLE = MB_OK
        | if error {
            MB_ICONERROR
        } else {
            MB_ICONINFORMATION
        };
    // SAFETY: both strings outlive the call.
    unsafe {
        MessageBoxW(
            Some(HWND::default()),
            &HSTRING::from(text),
            w!("Lumen"),
            style,
        )
    };
}
