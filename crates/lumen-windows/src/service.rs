//! `Lumen Index`: the Windows service that reads the NTFS file tables, as
//! Everything does, so the launcher never needs administrator rights after
//! the service is installed (one UAC prompt, the first time).
//!
//! * The installer ([`crate::install`]) registers it to run the installed
//!   `%ProgramFiles%\Lumen\lumen.exe`, where only administrators can
//!   write — a service running a user-writable file would let any program
//!   run code as `SYSTEM` — and removes it when Lumen is uninstalled.
//! * `lumen.exe --service` is the service itself, run by the service
//!   manager as `LocalSystem`. It listens on [`PIPE_NAME`]; every client
//!   gets a stream header ([`protocol::VERSION`]) followed by the whole
//!   index and then the live changes, until it disconnects.
//!
//! The pipe is local only and readable by interactive users; the launcher
//! checks that the pipe's server is the service process, so another
//! program cannot pose as it.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use lumen_core::file_index::protocol;
use lumen_core::{Error, Result};
use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, ERROR_SERVICE_DOES_NOT_EXIST, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND};
use windows::Win32::System::Pipes::{
    CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use windows::Win32::System::Services::{
    ChangeServiceConfig2W, ChangeServiceConfigW, CloseServiceHandle, ControlService,
    CreateServiceW, DeleteService, OpenSCManagerW, OpenServiceW, QueryServiceStatusEx,
    RegisterServiceCtrlHandlerExW, SC_ACTION, SC_ACTION_RESTART, SC_HANDLE, SC_MANAGER_ALL_ACCESS,
    SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP,
    SERVICE_ALL_ACCESS, SERVICE_AUTO_START, SERVICE_CONFIG_DESCRIPTION,
    SERVICE_CONFIG_FAILURE_ACTIONS, SERVICE_CONTROL_INTERROGATE, SERVICE_CONTROL_SHUTDOWN,
    SERVICE_CONTROL_STOP, SERVICE_DESCRIPTIONW, SERVICE_ERROR_NORMAL, SERVICE_FAILURE_ACTIONSW,
    SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATUS,
    SERVICE_STATUS_CURRENT_STATE, SERVICE_STATUS_HANDLE, SERVICE_STATUS_PROCESS,
    SERVICE_STOP_PENDING, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS,
    SetServiceStatus, StartServiceCtrlDispatcherW, StartServiceW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::com::win_err;
use crate::file_index::stream_index;

/// Runs the service (started by the service manager).
pub const SERVICE_ARG: &str = "--service";

const SERVICE_NAME: PCWSTR = w!("LumenIndex");
const DISPLAY_NAME: PCWSTR = w!("Lumen Index");
const DESCRIPTION: &str = "Reads the NTFS file tables for the Lumen launcher, so that it \
                           can search every file instantly without administrator rights.";
const PIPE_NAME: &str = r"\\.\pipe\lumen-index-service";
/// `SYSTEM` and administrators: full control; interactive users: read.
/// Protected (`P`): no inherited entries.
const PIPE_SDDL: PCWSTR = w!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GR;;;IU)");
/// How long installing waits for an old copy of the service to stop.
const STOP_WAIT: Duration = Duration::from_secs(15);

/// What [`connect`] found.
pub(crate) enum Connect {
    /// Connected; the header was read and its version is ours.
    Stream(File),
    NotInstalled,
    /// Installed, but another version (an older `lumen.exe`).
    Outdated(u32),
    /// Installed but not reachable (stopped, or the pipe is not its own).
    Unavailable(String),
}

impl std::fmt::Display for Connect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stream(_) => f.write_str("connected"),
            Self::NotInstalled => f.write_str("not installed"),
            Self::Outdated(version) => write!(
                f,
                "version {version} installed, {} needed",
                protocol::VERSION
            ),
            Self::Unavailable(why) => write!(f, "unavailable ({why})"),
        }
    }
}

// ---------------------------------------------------------------- handles

/// A service-manager handle, closed when dropped.
struct ScHandle(SC_HANDLE);

impl Drop for ScHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by OpenSCManagerW/OpenServiceW.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

fn open_manager(access: u32) -> Result<ScHandle> {
    // SAFETY: plain FFI call; null machine and database mean local/default.
    unsafe { OpenSCManagerW(None, None, access) }
        .map(ScHandle)
        .map_err(|e| win_err("OpenSCManagerW", &e))
}

/// The service, or `None` if it is not installed.
fn open_service(manager: &ScHandle, access: u32) -> Result<Option<ScHandle>> {
    // SAFETY: `manager` is a live handle; the name is a static string.
    match unsafe { OpenServiceW(manager.0, SERVICE_NAME, access) } {
        Ok(handle) => Ok(Some(ScHandle(handle))),
        Err(err) if err.code() == ERROR_SERVICE_DOES_NOT_EXIST.to_hresult() => Ok(None),
        Err(err) => Err(win_err("OpenServiceW", &err)),
    }
}

/// The service's state and process id.
fn query(service: &ScHandle) -> Result<(SERVICE_STATUS_CURRENT_STATE, u32)> {
    let mut status = SERVICE_STATUS_PROCESS::default();
    let mut needed = 0u32;
    // SAFETY: the buffer is a SERVICE_STATUS_PROCESS, as the level requires.
    let buffer = unsafe {
        std::slice::from_raw_parts_mut(
            (&raw mut status).cast::<u8>(),
            size_of::<SERVICE_STATUS_PROCESS>(),
        )
    };
    // SAFETY: `service` is a live handle opened with SERVICE_QUERY_STATUS.
    unsafe {
        QueryServiceStatusEx(
            service.0,
            SC_STATUS_PROCESS_INFO,
            Some(buffer),
            &raw mut needed,
        )
    }
    .map_err(|e| win_err("QueryServiceStatusEx", &e))?;
    Ok((status.dwCurrentState, status.dwProcessId))
}

/// State and process id, or `None` if the service is not installed.
fn installed_state() -> Result<Option<(SERVICE_STATUS_CURRENT_STATE, u32)>> {
    let manager = open_manager(SC_MANAGER_CONNECT)?;
    match open_service(&manager, SERVICE_QUERY_STATUS)? {
        Some(service) => query(&service).map(Some),
        None => Ok(None),
    }
}

// ----------------------------------------------------------------- client

/// Connects to the service and reads the stream header.
pub(crate) fn connect() -> Connect {
    match try_connect() {
        Ok(found) => found,
        Err(err) => Connect::Unavailable(err.to_string()),
    }
}

fn try_connect() -> Result<Connect> {
    let started = Instant::now();
    let mut pipe = loop {
        match OpenOptions::new().read(true).open(PIPE_NAME) {
            Ok(pipe) => break pipe,
            Err(err) if err.raw_os_error() == Some(ERROR_PIPE_BUSY.0.cast_signed()) => {
                // Between two instances: wait for the next one.
                // SAFETY: plain FFI call with a valid string.
                let _ = unsafe { WaitNamedPipeW(&HSTRING::from(PIPE_NAME), 2000) };
            }
            Err(err) if err.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.0.cast_signed()) => {
                match installed_state()? {
                    None => return Ok(Connect::NotInstalled),
                    // Starting (e.g. right after logon): wait for its pipe.
                    Some((state, _))
                        if (state == SERVICE_START_PENDING || state == SERVICE_RUNNING)
                            && started.elapsed() < Duration::from_secs(10) =>
                    {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    Some((state, _)) => {
                        return Ok(Connect::Unavailable(format!(
                            "service state {}, no pipe",
                            state.0
                        )));
                    }
                }
            }
            Err(err) => return Ok(Connect::Unavailable(format!("{PIPE_NAME}: {err}"))),
        }
        if started.elapsed() > Duration::from_secs(15) {
            return Ok(Connect::Unavailable("pipe busy".into()));
        }
    };

    // Only the service may serve this pipe.
    let mut server_pid = 0u32;
    // SAFETY: `pipe` is a live pipe handle; `server_pid` a valid out-pointer.
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &raw mut server_pid) }
        .map_err(|e| win_err("GetNamedPipeServerProcessId", &e))?;
    let Some((_, service_pid)) = installed_state()? else {
        return Ok(Connect::NotInstalled);
    };
    if server_pid != service_pid {
        return Ok(Connect::Unavailable(format!(
            "the pipe is served by process {server_pid}, not by the service ({service_pid})"
        )));
    }

    match protocol::decode_header(&mut pipe) {
        Ok(version) if version == protocol::VERSION => Ok(Connect::Stream(pipe)),
        Ok(version) => Ok(Connect::Outdated(version)),
        Err(err) => Ok(Connect::Unavailable(format!("stream header: {err}"))),
    }
}

/// Waits until the service runs again (after a stop or an update).
pub(crate) fn wait_until_running(limit: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if let Ok(Some((state, _))) = installed_state()
            && state == SERVICE_RUNNING
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

// ----------------------------------------------------------- installation

/// Asks the service to stop and waits until it has.
fn stop(service: &ScHandle) -> Result<()> {
    let mut status = SERVICE_STATUS::default();
    // SAFETY: `service` is a live handle with SERVICE_ALL_ACCESS.
    let _ = unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &raw mut status) };
    let started = Instant::now();
    loop {
        let (state, _) = query(service)?;
        if state == SERVICE_STOPPED {
            return Ok(());
        }
        if started.elapsed() > STOP_WAIT {
            return Err(Error::Platform("the index service does not stop".into()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Stops the service if it is installed, so its executable can be replaced.
/// Needs administrator rights.
pub(crate) fn stop_installed() -> Result<()> {
    let manager = open_manager(SC_MANAGER_ALL_ACCESS)?;
    if let Some(service) = open_service(&manager, SERVICE_ALL_ACCESS)? {
        log::info!("stopping the index service");
        stop(&service)?;
    }
    Ok(())
}

/// Registers the service to run `exe` (or updates it), then starts it.
/// Needs administrator rights.
pub(crate) fn register(exe: &Path) -> Result<()> {
    let manager = open_manager(SC_MANAGER_ALL_ACCESS)?;
    let command = HSTRING::from(format!("\"{}\" {SERVICE_ARG}", exe.display()));
    let service = if let Some(service) = open_service(&manager, SERVICE_ALL_ACCESS)? {
        stop(&service)?;
        // SAFETY: `service` is a live handle with SERVICE_ALL_ACCESS.
        unsafe {
            ChangeServiceConfigW(
                service.0,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                &command,
                None,
                None,
                None,
                None,
                None,
                DISPLAY_NAME,
            )
        }
        .map_err(|e| win_err("ChangeServiceConfigW", &e))?;
        service
    } else {
        // SAFETY: `manager` is a live handle; every string outlives the call.
        let handle = unsafe {
            CreateServiceW(
                manager.0,
                SERVICE_NAME,
                DISPLAY_NAME,
                SERVICE_ALL_ACCESS,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                &command,
                None,
                None,
                None,
                None,
                None,
            )
        }
        .map_err(|e| win_err("CreateServiceW", &e))?;
        ScHandle(handle)
    };
    describe(&service);
    // SAFETY: `service` is a live handle with SERVICE_ALL_ACCESS.
    unsafe { StartServiceW(service.0, None) }.map_err(|e| win_err("StartServiceW", &e))?;
    log::info!("index service registered and started: {command}");
    Ok(())
}

/// Description shown in services.msc, and a restart if it ever crashes.
fn describe(service: &ScHandle) {
    let mut text: Vec<u16> = DESCRIPTION.encode_utf16().chain([0]).collect();
    let description = SERVICE_DESCRIPTIONW {
        lpDescription: PWSTR(text.as_mut_ptr()),
    };
    let mut actions = [SC_ACTION {
        Type: SC_ACTION_RESTART,
        Delay: 5_000,
    }; 3];
    let failure = SERVICE_FAILURE_ACTIONSW {
        dwResetPeriod: 24 * 60 * 60,
        cActions: u32::try_from(actions.len()).unwrap_or(0),
        lpsaActions: actions.as_mut_ptr(),
        ..Default::default()
    };
    // SAFETY: the structures and the buffers they point to outlive the calls.
    unsafe {
        if let Err(err) = ChangeServiceConfig2W(
            service.0,
            SERVICE_CONFIG_DESCRIPTION,
            Some((&raw const description).cast()),
        ) {
            log::warn!("cannot set the service description: {err}");
        }
        if let Err(err) = ChangeServiceConfig2W(
            service.0,
            SERVICE_CONFIG_FAILURE_ACTIONS,
            Some((&raw const failure).cast()),
        ) {
            log::warn!("cannot set the service recovery actions: {err}");
        }
    }
}

/// Stops and removes the service. Needs administrator rights.
pub(crate) fn unregister() -> Result<()> {
    let manager = open_manager(SC_MANAGER_ALL_ACCESS)?;
    if let Some(service) = open_service(&manager, SERVICE_ALL_ACCESS)? {
        stop(&service)?;
        // SAFETY: `service` is a live handle with SERVICE_ALL_ACCESS (DELETE).
        unsafe { DeleteService(service.0) }.map_err(|e| win_err("DeleteService", &e))?;
        log::info!("index service removed");
    }
    Ok(())
}

// ---------------------------------------------------------------- service

/// The `SERVICE_STATUS_HANDLE` of the running service.
static STATUS_HANDLE: AtomicIsize = AtomicIsize::new(0);

fn report(state: SERVICE_STATUS_CURRENT_STATE) {
    let handle = SERVICE_STATUS_HANDLE(STATUS_HANDLE.load(Ordering::Acquire) as *mut c_void);
    if handle.is_invalid() {
        return;
    }
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
        } else {
            0
        },
        dwWaitHint: if state == SERVICE_STOP_PENDING {
            3000
        } else {
            0
        },
        ..Default::default()
    };
    // SAFETY: the handle was returned by RegisterServiceCtrlHandlerExW.
    if let Err(err) = unsafe { SetServiceStatus(handle, &raw const status) } {
        log::warn!("SetServiceStatus: {err}");
    }
}

/// `--service`: hands this process to the service manager. Returns when
/// the service stops (or at once, with an error, if not started by it).
pub fn run_service() -> Result<()> {
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: PWSTR(SERVICE_NAME.as_ptr().cast_mut()),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    // SAFETY: the table is null-terminated and outlives the call, which
    // blocks until the service has stopped.
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }
        .map_err(|e| win_err("StartServiceCtrlDispatcherW", &e))
}

extern "system" fn service_main(_argc: u32, _argv: *mut PWSTR) {
    // SAFETY: the name is a static string; the handler lives forever.
    match unsafe { RegisterServiceCtrlHandlerExW(SERVICE_NAME, Some(control_handler), None) } {
        Ok(handle) => STATUS_HANDLE.store(handle.0 as isize, Ordering::Release),
        Err(err) => {
            log::error!("RegisterServiceCtrlHandlerExW: {err}");
            return;
        }
    }
    report(SERVICE_RUNNING);
    log::info!("index service running, pipe {PIPE_NAME}");
    if let Err(err) = serve() {
        log::error!("index service failed: {err}");
    }
    report(SERVICE_STOPPED);
    std::process::exit(1);
}

extern "system" fn control_handler(
    control: u32,
    _event_type: u32,
    _event_data: *mut c_void,
    _context: *mut c_void,
) -> u32 {
    match control {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            log::info!("index service stopping");
            report(SERVICE_STOP_PENDING);
            report(SERVICE_STOPPED);
            // Client threads may be blocked on a journal read: just leave.
            std::process::exit(0);
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        // ERROR_CALL_NOT_IMPLEMENTED
        _ => 120,
    }
}

/// The pipe's security descriptor, built once and kept for the process.
struct PipeSecurity(PSECURITY_DESCRIPTOR);

impl PipeSecurity {
    fn new() -> Result<Self> {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: valid SDDL string and out-pointer; freed in Drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PIPE_SDDL,
                SDDL_REVISION_1,
                &raw mut descriptor,
                None,
            )
        }
        .map_err(|e| win_err("ConvertStringSecurityDescriptorToSecurityDescriptorW", &e))?;
        Ok(Self(descriptor))
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for PipeSecurity {
    fn drop(&mut self) {
        // SAFETY: allocated with LocalAlloc by the conversion above.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// Accepts clients forever, one thread each.
fn serve() -> Result<()> {
    let security = PipeSecurity::new()?;
    let name = HSTRING::from(PIPE_NAME);
    let mut first = true;
    loop {
        let attributes = security.attributes();
        let mut mode = PIPE_ACCESS_OUTBOUND;
        if first {
            // Fails if another process already squatted the name.
            mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // SAFETY: `name` and `attributes` outlive the call.
        let handle = unsafe {
            CreateNamedPipeW(
                &name,
                mode,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                1 << 20,
                0,
                0,
                Some(&raw const attributes),
            )
        };
        if handle.is_invalid() {
            return Err(win_err(
                "CreateNamedPipeW",
                &windows::core::Error::from_thread(),
            ));
        }
        first = false;
        // SAFETY: the handle is valid and now owned by us.
        let pipe = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        crate::pipe::accept(&pipe)?;
        let spawned = std::thread::Builder::new()
            .name("lumen-index-client".into())
            .spawn(move || serve_client(File::from(pipe)));
        if let Err(err) = spawned {
            log::error!("cannot serve a client: {err}");
        }
    }
}

fn serve_client(mut pipe: File) {
    let mut client = 0u32;
    // SAFETY: `pipe` is a live, connected pipe handle.
    let _ = unsafe {
        windows::Win32::System::Pipes::GetNamedPipeClientProcessId(
            HANDLE(pipe.as_raw_handle()),
            &raw mut client,
        )
    };
    log::info!("client {client} connected");
    let mut header = Vec::new();
    protocol::encode_header(&mut header);
    if let Err(err) = std::io::Write::write_all(&mut pipe, &header) {
        log::warn!("client {client}: {err}");
        return;
    }
    match stream_index(pipe) {
        Ok(()) => log::info!("client {client} disconnected"),
        Err(err) => log::error!("client {client}: {err}"),
    }
}
