use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_MORE_DATA, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
    HLOCAL, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
    ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, GetCurrentProcessId, INFINITE, OpenProcessToken, ResetEvent,
    SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows_core::{PCWSTR, PWSTR};

use crate::native::to_wide;

struct EventHandle(HANDLE);

// SAFETY: Win32 event HANDLEs are kernel objects safe to signal and wait on across threads.
unsafe impl Send for EventHandle {}
// SAFETY: Win32 event HANDLEs are kernel objects safe to signal and wait on across threads.
unsafe impl Sync for EventHandle {}

impl Drop for EventHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is a valid event handle created by `CreateEventW`.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct LocalSdGuard(PSECURITY_DESCRIPTOR);

impl Drop for LocalSdGuard {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: `self.0.0` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0.0)));
            }
        }
    }
}

pub struct ActivityPipe {
    stop: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
    thread: Option<JoinHandle<()>>,
}

impl ActivityPipe {
    pub fn start(handler: Arc<dyn Fn(String) -> String + Send + Sync>) -> Self {
        Self::start_named(None, handler)
    }

    pub fn start_named(
        pipe_name_override: Option<String>,
        handler: Arc<dyn Fn(String) -> String + Send + Sync>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        // SAFETY: Creating manual-reset event for clean pipe listener shutdown.
        let raw_stop_ev = unsafe { CreateEventW(None, true, false, None) }.unwrap_or_default();
        let stop_event = Arc::new(EventHandle(raw_stop_ev));
        let stop_bg = Arc::clone(&stop);
        let stop_ev_bg = Arc::clone(&stop_event);
        let thread = std::thread::Builder::new()
            .name("mochi-pipe".to_string())
            .stack_size(256 * 1024)
            .spawn(move || {
                let Some(sid) = current_user_sid_string() else {
                    return;
                };
                let Some(pipe_name) =
                    pipe_name_override.or_else(|| default_pipe_name_for_sid(&sid))
                else {
                    return;
                };
                let sddl_str = format!("D:(D;;GA;;;NU)(A;;GA;;;{sid})");
                // SAFETY: Creating manual-reset event for overlapped ConnectNamedPipe.
                let Ok(raw_conn_ev) = (unsafe { CreateEventW(None, true, false, None) }) else {
                    return;
                };
                let conn_ev = EventHandle(raw_conn_ev);
                let full = to_wide(&format!("\\\\.\\pipe\\{pipe_name}"));
                let wsddl = to_wide(&sddl_str);
                let mut sd = PSECURITY_DESCRIPTOR::default();
                // SAFETY: Converting SDDL once before accept loop; freed via `LocalSdGuard` on exit.
                if unsafe {
                    ConvertStringSecurityDescriptorToSecurityDescriptorW(
                        PCWSTR(wsddl.as_ptr()),
                        SDDL_REVISION_1,
                        &raw mut sd,
                        None,
                    )
                }
                .is_err()
                    || sd.0.is_null()
                {
                    return;
                }
                let _sd_guard = LocalSdGuard(sd);

                // Fixed 2-worker pool with reusable OVERLAPPED events and 4 KiB read buffers,
                // avoiding per-hook OS thread creation and kernel event churn.
                const WORKER_COUNT: usize = 2;
                let (job_tx, job_rx) = mpsc::sync_channel::<usize>(16);
                let shared_rx = Arc::new(Mutex::new(job_rx));
                let mut workers = Vec::with_capacity(WORKER_COUNT);
                for idx in 0..WORKER_COUNT {
                    let rx = Arc::clone(&shared_rx);
                    let h = Arc::clone(&handler);
                    if let Ok(jh) = std::thread::Builder::new()
                        .name(format!("mochi-pipe-w{idx}"))
                        .stack_size(256 * 1024)
                        .spawn(move || {
                            // SAFETY: Reusable manual-reset event for this worker's overlapped I/O.
                            let Ok(raw_ev) = (unsafe { CreateEventW(None, true, false, None) })
                            else {
                                return;
                            };
                            let io_ev = EventHandle(raw_ev);
                            let mut buf = vec![0u8; 4097];
                            loop {
                                let raw_pipe = {
                                    let Ok(guard) = rx.lock() else {
                                        break;
                                    };
                                    match guard.recv() {
                                        Ok(p) => p,
                                        Err(_) => break,
                                    }
                                };
                                let p = HANDLE(raw_pipe as *mut c_void);
                                serve_pipe_client(p, io_ev.0, &mut buf, &*h);
                                // SAFETY: Disconnecting and closing client pipe handle.
                                unsafe {
                                    let _ = FlushFileBuffers(p);
                                    let _ = DisconnectNamedPipe(p);
                                    let _ = CloseHandle(p);
                                }
                            }
                        })
                    {
                        workers.push(jh);
                    }
                }

                let mut first_instance = true;

                while !stop_bg.load(Ordering::Relaxed) {
                    let sa = SECURITY_ATTRIBUTES {
                        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                        lpSecurityDescriptor: sd.0,
                        bInheritHandle: false.into(),
                    };
                    let open_mode = if first_instance {
                        PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED
                    } else {
                        PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED
                    };
                    // SAFETY: Creating named pipe instance with strict user-only DACL and remote-client rejection.
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            PCWSTR(full.as_ptr()),
                            open_mode,
                            PIPE_TYPE_BYTE
                                | PIPE_READMODE_BYTE
                                | PIPE_WAIT
                                | PIPE_REJECT_REMOTE_CLIENTS,
                            4,
                            1024,
                            1024,
                            0,
                            Some(&raw const sa),
                        )
                    };
                    if pipe == INVALID_HANDLE_VALUE {
                        std::thread::sleep(Duration::from_millis(250));
                        continue;
                    }
                    first_instance = false;

                    // SAFETY: Resetting manual-reset event before overlapped ConnectNamedPipe.
                    unsafe {
                        let _ = ResetEvent(conn_ev.0);
                    }
                    let mut ov = OVERLAPPED {
                        hEvent: conn_ev.0,
                        ..Default::default()
                    };
                    // SAFETY: Waiting for client connection on overlapped `pipe`.
                    let conn_res = unsafe { ConnectNamedPipe(pipe, Some(&raw mut ov)) };
                    let connected = if conn_res.is_ok() {
                        true
                    } else {
                        // SAFETY: GetLastError reads thread-local Win32 error code.
                        let err = unsafe { GetLastError() };
                        if err == ERROR_PIPE_CONNECTED {
                            true
                        } else if err == ERROR_IO_PENDING {
                            let handles = [conn_ev.0, stop_ev_bg.0];
                            // SAFETY: Waiting for either client connection or stop signal.
                            let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                            if wait != WAIT_OBJECT_0 || stop_bg.load(Ordering::Relaxed) {
                                let mut dummy = 0u32;
                                // SAFETY: Canceling pending overlapped ConnectNamedPipe and waiting
                                // synchronously for completion before `ov` leaves the stack.
                                unsafe {
                                    let _ = CancelIoEx(pipe, Some(&raw const ov));
                                    let _ = GetOverlappedResult(
                                        pipe,
                                        &raw const ov,
                                        &raw mut dummy,
                                        true,
                                    );
                                    let _ = CloseHandle(pipe);
                                }
                                break;
                            }
                            let mut dummy = 0u32;
                            // SAFETY: Completing overlapped ConnectNamedPipe.
                            unsafe {
                                GetOverlappedResult(pipe, &raw const ov, &raw mut dummy, false)
                            }
                            .is_ok()
                        } else {
                            false
                        }
                    };
                    if !connected || stop_bg.load(Ordering::Relaxed) {
                        // SAFETY: Closing unused pipe handle.
                        unsafe {
                            let _ = CloseHandle(pipe);
                        }
                        continue;
                    }
                    if job_tx.try_send(pipe.0 as usize).is_err() {
                        // SAFETY: Rejecting excess concurrent client when worker queue is saturated.
                        unsafe {
                            let _ = DisconnectNamedPipe(pipe);
                            let _ = CloseHandle(pipe);
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                }
                drop(job_tx);
                for w in workers {
                    let _ = w.join();
                }
            })
            .ok();
        Self {
            stop,
            stop_event,
            thread,
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if !self.stop_event.0.is_invalid() {
            // SAFETY: Signaling manual-reset stop event unblocks `WaitForMultipleObjects`.
            unsafe {
                let _ = SetEvent(self.stop_event.0);
            }
        }
    }
}

impl Drop for ActivityPipe {
    fn drop(&mut self) {
        self.stop();
        if let Some(jh) = self.thread.take() {
            let _ = jh.join();
        }
    }
}

fn serve_pipe_client(
    pipe: HANDLE,
    io_ev: HANDLE,
    buf: &mut [u8],
    handler: &dyn Fn(String) -> String,
) {
    let mut len = 0usize;
    while len < buf.len() {
        // SAFETY: Resetting event before overlapped ReadFile.
        unsafe {
            let _ = ResetEvent(io_ev);
        }
        let mut ov = OVERLAPPED {
            hEvent: io_ev,
            ..Default::default()
        };
        let mut read = 0u32;
        // SAFETY: `pipe` is valid and `buf[len..]` is writable.
        let ok = unsafe {
            ReadFile(
                pipe,
                Some(&mut buf[len..]),
                Some(&raw mut read),
                Some(&raw mut ov),
            )
        };
        if ok.is_err() {
            // SAFETY: GetLastError reads thread-local Win32 error code.
            let err = unsafe { GetLastError() };
            if err == ERROR_IO_PENDING {
                // SAFETY: Waiting up to 2s for client request bytes.
                if unsafe { WaitForSingleObject(io_ev, 2000) } != WAIT_OBJECT_0 {
                    let mut dummy = 0u32;
                    // SAFETY: Canceling timed-out overlapped ReadFile and waiting synchronously
                    // for kernel completion before `ov` and `buf` are dropped.
                    unsafe {
                        let _ = CancelIoEx(pipe, Some(&raw const ov));
                        let _ = GetOverlappedResult(pipe, &raw const ov, &raw mut dummy, true);
                    }
                    break;
                }
                // SAFETY: Retrieving completed overlapped read byte count.
                if unsafe { GetOverlappedResult(pipe, &raw const ov, &raw mut read, false) }
                    .is_err()
                {
                    break;
                }
            } else if err == ERROR_MORE_DATA {
                // SAFETY: Retrieving partial overlapped read byte count.
                if unsafe { GetOverlappedResult(pipe, &raw const ov, &raw mut read, false) }
                    .is_err()
                {
                    break;
                }
            } else {
                break;
            }
        }
        if read == 0 {
            break;
        }
        if let Some(pos) = buf[len..len + read as usize]
            .iter()
            .position(|&b| b == b'\n')
        {
            len += pos;
            break;
        }
        len += read as usize;
    }
    let reply = if len == 0 || len > 4096 {
        "error: request too long or empty".to_string()
    } else {
        let line = String::from_utf8_lossy(&buf[..len])
            .trim_end_matches('\r')
            .to_string();
        handler(line)
    };
    let mut out = reply.into_bytes();
    out.push(b'\n');
    // SAFETY: Resetting event before overlapped WriteFile.
    unsafe {
        let _ = ResetEvent(io_ev);
    }
    let mut ov = OVERLAPPED {
        hEvent: io_ev,
        ..Default::default()
    };
    let mut written = 0u32;
    // SAFETY: `pipe` is valid and `out` is readable.
    let wok = unsafe { WriteFile(pipe, Some(&out), Some(&raw mut written), Some(&raw mut ov)) };
    // SAFETY: `GetLastError` reads the thread-local Win32 error code from `WriteFile`.
    if wok.is_err() && unsafe { GetLastError() } == ERROR_IO_PENDING {
        // SAFETY: Waiting up to 2s for overlapped WriteFile completion.
        if unsafe { WaitForSingleObject(io_ev, 2000) } == WAIT_OBJECT_0 {
            // SAFETY: Completing overlapped WriteFile.
            unsafe {
                let _ = GetOverlappedResult(pipe, &raw const ov, &raw mut written, false);
            }
        } else {
            let mut dummy = 0u32;
            // SAFETY: Canceling timed-out overlapped WriteFile and waiting synchronously for
            // completion before `ov` and `out` leave scope.
            unsafe {
                let _ = CancelIoEx(pipe, Some(&raw const ov));
                let _ = GetOverlappedResult(pipe, &raw const ov, &raw mut dummy, true);
            }
        }
    }
}

fn current_user_sid_string() -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: Opening current process token.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.is_err() {
        return None;
    }
    let mut needed = 0u32;
    // SAFETY: Querying required buffer size for TokenUser.
    unsafe {
        let _ = GetTokenInformation(token, TokenUser, None, 0, &raw mut needed);
    }
    if needed == 0 {
        // SAFETY: Closing token handle.
        unsafe {
            let _ = CloseHandle(token);
        }
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    // SAFETY: Reading TokenUser into `buf`.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &raw mut needed,
        )
    };
    // SAFETY: Closing token handle.
    unsafe {
        let _ = CloseHandle(token);
    }
    if ok.is_err() {
        return None;
    }
    // SAFETY: `buf` holds a valid `TOKEN_USER`.
    let sid: PSID = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut pw = PWSTR::null();
    // SAFETY: Converting SID to string; freed with LocalFree.
    if unsafe { ConvertSidToStringSidW(sid, &raw mut pw) }.is_err() || pw.is_null() {
        return None;
    }
    // SAFETY: `pw` is a valid NUL-terminated UTF-16 string.
    let s = unsafe { pw.to_string() }.ok();
    // SAFETY: `pw` was allocated by `ConvertSidToStringSidW`.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(pw.0.cast())));
    }
    s
}

fn default_pipe_name_for_sid(sid: &str) -> Option<String> {
    let mut session_id = 0u32;
    // SAFETY: Querying session ID of current process.
    if unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &raw mut session_id) }.is_err() {
        return None;
    }
    Some(format!("Mochi.{sid}.{session_id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn activity_pipe_stops_and_joins_promptly_when_idle() {
        let name = format!("Mochi.Test.Pipe.{}", std::process::id());
        let pipe = ActivityPipe::start_named(Some(name), Arc::new(|line| format!("echo:{line}")));
        let start = Instant::now();
        drop(pipe);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "ActivityPipe::drop blocked too long: {:?}",
            start.elapsed()
        );
    }
}
