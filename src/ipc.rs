use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

#[cfg(windows)]
const PIPE_NAME: &str = r"\\.\pipe\RustPDF_SingleInstance_v3";

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Attempts to forward file paths (or focus request) to an already-running Rust PDF instance.
/// Returns `true` if an existing instance accepted the message (meaning this process should exit).
pub fn try_forward_to_running_instance(files: &[PathBuf]) -> bool {
    #[cfg(windows)]
    unsafe {
        use std::ptr;
        use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING, WriteFile,
        };

        let wide = to_wide(PIPE_NAME);
        let handle = CreateFileW(
            wide.as_ptr(),
            GENERIC_WRITE,
            0,
            ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            0,
        );
        if handle == INVALID_HANDLE_VALUE || handle == 0 {
            return false;
        }

        let mut payload = String::new();
        for f in files {
            payload.push_str(&f.to_string_lossy());
            payload.push('\n');
        }
        if payload.is_empty() {
            payload.push_str("__FOCUS__\n");
        }
        let bytes = payload.as_bytes();
        let mut written: u32 = 0;
        let _ = WriteFile(
            handle,
            bytes.as_ptr(),
            bytes.len() as u32,
            &mut written,
            ptr::null_mut(),
        );
        CloseHandle(handle);
        true
    }
    #[cfg(not(windows))]
    {
        let _ = files;
        false
    }
}

/// Spawns a background Windows Named Pipe listener that wakes egui whenever another instance
/// forwards newly opened files from Windows Explorer.
pub fn start_ipc_listener(egui_ctx: egui::Context) -> Receiver<Vec<PathBuf>> {
    let (tx, rx) = mpsc::channel::<Vec<PathBuf>>();

    #[cfg(windows)]
    {
        let _ = std::thread::Builder::new()
            .name("rust-pdf-ipc".to_string())
            .spawn(move || unsafe {
                use std::ptr;
                use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
                use windows_sys::Win32::Storage::FileSystem::{PIPE_ACCESS_INBOUND, ReadFile};
                use windows_sys::Win32::System::Pipes::{
                    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
                    PIPE_TYPE_BYTE, PIPE_WAIT,
                };

                let wide = to_wide(PIPE_NAME);
                loop {
                    let pipe = CreateNamedPipeW(
                        wide.as_ptr(),
                        PIPE_ACCESS_INBOUND,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        4,
                        4096,
                        4096,
                        0,
                        ptr::null(),
                    );
                    if pipe == INVALID_HANDLE_VALUE || pipe == 0 {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        continue;
                    }

                    let connected = ConnectNamedPipe(pipe, ptr::null_mut());
                    if connected != 0 || windows_sys::Win32::Foundation::GetLastError() == 535 {
                        let mut data = Vec::new();
                        let mut buf = [0u8; 1024];
                        loop {
                            let mut read: u32 = 0;
                            let ok = ReadFile(
                                pipe,
                                buf.as_mut_ptr(),
                                buf.len() as u32,
                                &mut read,
                                ptr::null_mut(),
                            );
                            if ok == 0 || read == 0 {
                                break;
                            }
                            data.extend_from_slice(&buf[..read as usize]);
                            if data.len() > 65536 {
                                break;
                            }
                        }
                        if let Ok(text) = String::from_utf8(data) {
                            let paths: Vec<PathBuf> = text
                                .lines()
                                .filter(|l| !l.trim().is_empty() && *l != "__FOCUS__")
                                .map(PathBuf::from)
                                .filter(|p| p.exists())
                                .collect();
                            let _ = tx.send(paths);
                            egui_ctx.request_repaint();
                        }
                        DisconnectNamedPipe(pipe);
                    }
                    CloseHandle(pipe);
                }
            });
    }

    #[cfg(not(windows))]
    {
        let _ = (tx, egui_ctx);
    }

    rx
}
