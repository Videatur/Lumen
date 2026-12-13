//! Content search through the Windows Search index, over OLE DB
//! (`Search.CollatorDSO`): the same index Explorer searches, so `Lumen`
//! keeps no index of contents itself.
//!
//! Opening the provider (data source + session) costs more than most
//! queries, so one connection is kept on a dedicated COM thread and every
//! query is sent to it; a failed query reopens the connection once.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};

use lumen_core::Result;
use lumen_core::content_search::{path_of_url, windows_search_sql};
use lumen_core::file_filter::Filters;
use lumen_core::platform::ContentSearcher;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Search::{
    DBACCESSOR_ROWDATA, DBBINDING, DBMEMOWNER_CLIENTOWNED, DBPARAMIO_NOTPARAM, DBPART_LENGTH,
    DBPART_STATUS, DBPART_VALUE, DBSTATUS_S_OK, DBTYPE_WSTR, HACCESSOR, IAccessor, ICommandText,
    IDBCreateCommand, IDBCreateSession, IDBInitialize, IDataInitialize, IRowset, MSDAINITIALIZE,
};
use windows::core::{GUID, IUnknown, Interface, PCWSTR, w};

use crate::com::{ComGuard, win_err};

/// `DBGUID_DEFAULT`: the provider's own SQL dialect.
const DBGUID_DEFAULT: GUID = GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d);
/// Longest path read, in UTF-16 units (long paths included).
const MAX_PATH_UNITS: usize = 2048;
/// Rows fetched per `GetNextRows`.
const BATCH: usize = 16;

/// One row as bound by the accessor: the path, its length and status.
#[repr(C)]
struct Row {
    status: u32,
    length: usize,
    path: [u16; MAX_PATH_UNITS],
}

/// Searches file contents with Windows Search.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsSearch;

impl ContentSearcher for WindowsSearch {
    fn search(&self, query: &str, filters: &Filters, limit: usize) -> Result<Vec<PathBuf>> {
        let Some(sql) = windows_search_sql(query, filters, limit) else {
            return Ok(Vec::new());
        };
        let (reply, answer) = mpsc::channel();
        worker()?
            .send(Request { sql, limit, reply })
            .map_err(|_| stopped())?;
        answer.recv().map_err(|_| stopped())?
    }
}

/// A query for the connection thread.
struct Request {
    sql: String,
    limit: usize,
    reply: Sender<Result<Vec<PathBuf>>>,
}

fn stopped() -> lumen_core::Error {
    lumen_core::Error::Platform("Windows Search: connection thread stopped".into())
}

/// The connection thread, started by the first query.
fn worker() -> Result<&'static Sender<Request>> {
    static WORKER: OnceLock<Sender<Request>> = OnceLock::new();
    if let Some(sender) = WORKER.get() {
        return Ok(sender);
    }
    let (sender, requests) = mpsc::channel();
    std::thread::Builder::new()
        .name("windows-search".into())
        .spawn(move || serve(&requests))
        .map_err(|e| lumen_core::Error::Platform(format!("Windows Search thread: {e}")))?;
    // Two first queries racing: the loser's thread ends with its channel.
    Ok(WORKER.get_or_init(|| sender))
}

/// Answers requests on one COM apartment, reusing the connection.
fn serve(requests: &Receiver<Request>) {
    let com = ComGuard::apartment();
    let mut connection: Option<Connection> = None;
    for request in requests {
        let result = match &com {
            Ok(_) => query(&mut connection, &request.sql, request.limit)
                .map_err(|e| win_err("Windows Search", &e)),
            Err(e) => Err(lumen_core::Error::Platform(e.to_string())),
        };
        let _ = request.reply.send(result);
    }
}

/// Runs `sql` on the kept connection, opening it if needed; on failure
/// the connection is reopened and the query tried once more (the indexer
/// service may have restarted since it was opened).
fn query(
    connection: &mut Option<Connection>,
    sql: &str,
    limit: usize,
) -> windows::core::Result<Vec<PathBuf>> {
    if let Some(open) = connection.as_ref()
        && let Ok(paths) = open.run(sql, limit)
    {
        return Ok(paths);
    }
    *connection = None;
    let open = Connection::open()?;
    let paths = open.run(sql, limit)?;
    *connection = Some(open);
    Ok(paths)
}

/// An initialised data source of the system index and a session on it.
/// Lives on the thread that opened it (COM apartment).
struct Connection {
    _source: IDBInitialize,
    session: IDBCreateCommand,
}

impl Connection {
    /// Opens the provider. COM must be initialised on the calling thread.
    fn open() -> windows::core::Result<Self> {
        // SAFETY: creates an in-process COM object; COM is initialised.
        let init: IDataInitialize =
            unsafe { CoCreateInstance(&MSDAINITIALIZE, None, CLSCTX_INPROC_SERVER) }?;
        let mut source: Option<IUnknown> = None;
        // SAFETY: the connection string is a NUL-terminated literal and
        // `source` outlives the call, which stores the new object in it.
        unsafe {
            init.GetDataSource(
                None,
                CLSCTX_INPROC_SERVER.0,
                w!("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';"),
                &IDBInitialize::IID,
                &raw mut source,
            )
        }?;
        let source: IDBInitialize = source.ok_or_else(no_object)?.cast()?;
        // SAFETY: `source` is a live data source object.
        unsafe { source.Initialize() }?;
        // SAFETY: `source` is initialised; the IID is a valid static GUID.
        let session = unsafe {
            source
                .cast::<IDBCreateSession>()?
                .CreateSession(None, &IDBCreateCommand::IID)
        }?;
        Ok(Self {
            _source: source,
            session: session.cast()?,
        })
    }

    /// Runs `sql` against the system index.
    fn run(&self, sql: &str, limit: usize) -> windows::core::Result<Vec<PathBuf>> {
        // SAFETY: `session` is a live session; the IID is a valid static GUID.
        let command: ICommandText =
            unsafe { self.session.CreateCommand(None, &ICommandText::IID) }?.cast()?;
        let sql: Vec<u16> = sql.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `sql` is NUL-terminated and alive during the call, which
        // copies it.
        unsafe { command.SetCommandText(&DBGUID_DEFAULT, PCWSTR(sql.as_ptr())) }?;
        let mut rows: Option<IUnknown> = None;
        // SAFETY: `rows` outlives the call, which stores the rowset in it.
        unsafe { command.Execute(None, &IRowset::IID, None, None, Some(&raw mut rows)) }?;
        let rowset: IRowset = rows.ok_or_else(no_object)?.cast()?;
        read_paths(&rowset, limit)
    }
}

fn no_object() -> windows::core::Error {
    windows::core::Error::from_hresult(windows::Win32::Foundation::E_UNEXPECTED)
}

/// The first column of up to `limit` rows of `rowset`, as paths.
fn read_paths(rowset: &IRowset, limit: usize) -> windows::core::Result<Vec<PathBuf>> {
    let accessor: IAccessor = rowset.cast()?;
    let binding = DBBINDING {
        iOrdinal: 1,
        obValue: std::mem::offset_of!(Row, path),
        obLength: std::mem::offset_of!(Row, length),
        obStatus: std::mem::offset_of!(Row, status),
        dwPart: (DBPART_VALUE.0 | DBPART_LENGTH.0 | DBPART_STATUS.0).cast_unsigned(),
        dwMemOwner: DBMEMOWNER_CLIENTOWNED.0.cast_unsigned(),
        eParamIO: DBPARAMIO_NOTPARAM.0.cast_unsigned(),
        cbMaxLen: MAX_PATH_UNITS * 2,
        wType: u16::try_from(DBTYPE_WSTR.0).unwrap_or_default(),
        ..Default::default()
    };
    let mut handle = HACCESSOR::default();
    // SAFETY: `binding` describes the layout of `Row` (offsets from
    // `offset_of!`, value size within the array) and lives during the call.
    unsafe {
        accessor.CreateAccessor(
            DBACCESSOR_ROWDATA.0.cast_unsigned(),
            1,
            &raw const binding,
            size_of::<Row>(),
            &raw mut handle,
            None,
        )
    }?;
    let result = fetch(rowset, handle, limit);
    // SAFETY: `handle` was created above and is released once.
    let _ = unsafe { accessor.ReleaseAccessor(handle, None) };
    result
}

/// Reads up to `limit` rows through `handle`, an accessor of `rowset`
/// binding one [`Row`].
fn fetch(rowset: &IRowset, handle: HACCESSOR, limit: usize) -> windows::core::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut row = Box::new(Row {
        status: 0,
        length: 0,
        path: [0; MAX_PATH_UNITS],
    });
    let mut handles = [0usize; BATCH];
    while paths.len() < limit {
        let mut obtained = 0usize;
        let mut buffer: *mut usize = handles.as_mut_ptr();
        // SAFETY: `buffer` points to room for BATCH row handles, the
        // count asked for, so the provider fills it instead of allocating.
        let hr = unsafe {
            (Interface::vtable(rowset).GetNextRows)(
                Interface::as_raw(rowset),
                0,
                0,
                isize::try_from(BATCH).unwrap_or(1),
                &raw mut obtained,
                (&raw mut buffer).cast(),
            )
        };
        if obtained == 0 {
            hr.ok()?;
            break;
        }
        for &h in &handles[..obtained] {
            // SAFETY: `h` is a row just obtained; `row` matches the
            // accessor's layout and is large enough for its binding.
            let read = unsafe { rowset.GetData(h, handle, (&raw mut *row).cast()) };
            if read.is_ok() && row.status == DBSTATUS_S_OK.0.cast_unsigned() {
                let units = (row.length / 2).min(MAX_PATH_UNITS);
                let url = String::from_utf16_lossy(&row.path[..units]);
                if let Some(path) = path_of_url(&url)
                    && paths.len() < limit
                {
                    paths.push(path);
                }
            }
        }
        // SAFETY: releases exactly the `obtained` rows fetched above.
        let _ = unsafe {
            rowset.ReleaseRows(
                obtained,
                handles.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if hr.is_err() || obtained < BATCH {
            break;
        }
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the Windows Search service; run with `--ignored`.
    #[test]
    #[ignore = "queries the Windows Search index of this machine"]
    fn finds_indexed_files() {
        let started = std::time::Instant::now();
        let paths = WindowsSearch
            .search("the", &Filters::default(), 10)
            .unwrap();
        eprintln!(
            "{} files in {:?}: {paths:#?}",
            paths.len(),
            started.elapsed()
        );
        assert!(paths.len() <= 10);
        for word in ["data", "report", "the"] {
            let started = std::time::Instant::now();
            let n = WindowsSearch
                .search(word, &Filters::default(), 10)
                .unwrap()
                .len();
            eprintln!(
                "reused connection: {word:?} {n} files in {:?}",
                started.elapsed()
            );
        }
        let pdf = Filters {
            kind: Some(lumen_core::file_filter::FileFilter::Extension("pdf".into())),
            folder: None,
            ..Filters::default()
        };
        let pdfs = WindowsSearch.search("the", &pdf, 5).unwrap();
        assert!(
            pdfs.iter()
                .all(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
        );
    }
}
