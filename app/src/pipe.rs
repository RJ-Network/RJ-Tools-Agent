//! The only way in for agents from outside: a Windows named pipe for the current user (no TCP port).
//! One JSON request line per connection, one JSON reply line. It makes no permission decision.

use crate::{agent, panels};
use rj_core::protocol::Source;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::Storage::FileSystem::{FlushFileBuffers, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::IO::CancelSynchronousIo;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId, OpenProcessToken, OpenThread, THREAD_TERMINATE};

const MAX_REQUEST: u64 = 256 * 1024;
/// Commands wait for their turn inside the gate while their connection is open: two adapters with a bulk
/// command each must fit.
const MAX_CLIENTS: usize = 160;
/// A client must deliver its request, and later take the reply, within these times. The command in
/// between is not limited here. Without this a silent client keeps one of the few slots forever.
const READ_LIMIT: Duration = Duration::from_secs(5);
const WRITE_LIMIT: Duration = Duration::from_secs(10);

fn current_user_sid() -> windows::core::Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut buffer = [0u64; 64]; // aligned room for TOKEN_USER and its SID
        let mut length = 0;
        let read = GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr().cast()), std::mem::size_of_val(&buffer) as u32, &mut length);
        let _ = CloseHandle(token);
        read?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)?;
        let sid = text.to_string();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        sid.map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
    }
}

/// A new instance of the pipe, usable by this Windows user only and never from the network.
fn instance(name: &str, first: bool) -> Result<File, String> {
    unsafe {
        let sddl = format!("D:P(A;;GA;;;{})", current_user_sid().map_err(|e| e.to_string())?);
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(sddl), SDDL_REVISION_1, &mut descriptor, None).map_err(|e| e.to_string())?;
        let attributes = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor.0, bInheritHandle: false.into() };
        // "First instance" fails when another program already owns the name.
        let mode = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
        let handle = CreateNamedPipeW(
            &HSTRING::from(name),
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            1 << 16,
            1 << 16,
            0,
            Some(&attributes),
        );
        let failed = handle.is_invalid().then(windows::core::Error::from_thread);
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        match failed {
            Some(error) => Err(error.to_string()),
            None => Ok(File::from_raw_handle(handle.0)),
        }
    }
}

/// Run this thread's blocking pipe I/O, cancelling it once `limit` has passed. `None`: no watchdog could be
/// set up, so nothing was done.
fn within<T>(limit: Duration, io: impl FnOnce() -> T) -> Option<T> {
    let thread = unsafe { OpenThread(THREAD_TERMINATE, false, GetCurrentThreadId()) }.ok()?;
    let (done, finished) = channel::<()>();
    let target = thread.0 as usize;
    let watchdog = std::thread::spawn(move || {
        let mut wait = limit;
        // Repeated, because a cancel that falls between two calls is lost.
        while finished.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
            let _ = unsafe { CancelSynchronousIo(HANDLE(target as *mut _)) };
            wait = Duration::from_millis(100);
        }
    });
    let out = io();
    drop(done);
    let _ = watchdog.join(); // gone before the command runs, so no cancel can hit its file writes
    let _ = unsafe { CloseHandle(thread) };
    Some(out)
}

/// Also ends a client that sends one byte at a time and so never blocks long enough to be cancelled.
struct Until<'a>(&'a File, Instant);

impl Read for Until<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if Instant::now() >= self.1 {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.0.read(buffer)
    }
}

fn serve_one(app: &AppHandle, pipe: &File) {
    let line = within(READ_LIMIT, || {
        let mut line = String::new();
        let request = Until(pipe, Instant::now() + READ_LIMIT).take(MAX_REQUEST);
        BufReader::new(request).read_line(&mut line).ok().filter(|n| *n > 0).map(|_| line)
    });
    let Some(Some(line)) = line else { return };
    // This transport only moves lines; the protocol and every decision are in `rj_core`.
    let reply = format!("{}\n", agent::serve_line(app, &Source::LocalPipe, &line));
    within(WRITE_LIMIT, || {
        let mut writer = pipe;
        if writer.write_all(reply.as_bytes()).is_ok() {
            // Wait until the client has read everything before the connection is dropped.
            let _ = unsafe { FlushFileBuffers(HANDLE(pipe.as_raw_handle())) };
        }
    });
}

/// Start serving. On failure agent access stays off and the user is told.
pub fn serve(app: &AppHandle, name: String) -> Result<(), String> {
    let first = instance(&name, true)?;
    let app = app.clone();
    std::thread::spawn(move || {
        let clients = Arc::new(AtomicUsize::new(0));
        let mut waiting = first;
        loop {
            let connected = unsafe { ConnectNamedPipe(HANDLE(waiting.as_raw_handle()), None) };
            let connected = connected.map_or_else(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult(), |_| true);
            // The next instance exists before this one is served, so the name is never free to take.
            let next = match instance(&name, false) {
                Ok(next) => next,
                Err(err) => return panels::notice(&app, format!("Akses agent berhenti: {err}")),
            };
            let pipe = std::mem::replace(&mut waiting, next);
            if !connected || clients.load(Ordering::SeqCst) >= MAX_CLIENTS {
                continue; // dropping closes the connection
            }
            clients.fetch_add(1, Ordering::SeqCst);
            let (app, clients) = (app.clone(), clients.clone());
            std::thread::spawn(move || {
                serve_one(&app, &pipe);
                let _ = unsafe { DisconnectNamedPipe(HANDLE(pipe.as_raw_handle())) };
                clients.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(())
}
