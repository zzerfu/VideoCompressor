use crate::error::AppError;

#[cfg(unix)]
fn send_unix_signal(pid: u32, signal: &str) -> Result<(), AppError> {
    let output = std::process::Command::new("/bin/kill")
        .arg(signal)
        .arg(pid.to_string())
        .output()
        .map_err(|err| AppError::ProcessControl {
            message: format!("调用 /bin/kill 失败: {err}"),
        })?;

    if output.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(AppError::ProcessControl {
            message: if msg.is_empty() {
                format!("向进程 {pid} 发送信号 {signal} 失败")
            } else {
                msg
            },
        })
    }
}

#[cfg(unix)]
pub fn pause_process(pid: u32) -> Result<(), AppError> {
    send_unix_signal(pid, "-STOP")
}

#[cfg(unix)]
pub fn resume_process(pid: u32) -> Result<(), AppError> {
    send_unix_signal(pid, "-CONT")
}

#[cfg(unix)]
pub fn kill_process_by_pid(pid: u32) {
    let _ = send_unix_signal(pid, "-KILL");
}

#[cfg(target_os = "windows")]
mod win_proc {
    use core::ffi::c_void;

    use crate::error::AppError;

    type HANDLE = *mut c_void;
    type HMODULE = *mut c_void;
    type FARPROC = *const c_void;

    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_SUSPEND_RESUME: u32 = 0x0800;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_TIMEOUT_MS: u32 = 3_000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32)
        -> HANDLE;
        fn TerminateProcess(h_process: HANDLE, u_exit_code: u32) -> i32;
        fn WaitForSingleObject(h_handle: HANDLE, dw_milliseconds: u32) -> u32;
        fn CloseHandle(h_object: HANDLE) -> i32;
        fn GetModuleHandleA(lp_module_name: *const u8) -> HMODULE;
        fn GetProcAddress(h_module: HMODULE, lp_proc_name: *const u8) -> FARPROC;
    }

    fn call_nt_suspend_or_resume(pid: u32, proc_name: &[u8]) -> Result<(), AppError> {
        // SAFETY: Win32 handle lifetime is strictly scoped and closed before returning.
        unsafe {
            let ntdll = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
            if ntdll.is_null() {
                return Err(AppError::ProcessControl {
                    message: String::from("无法定位 ntdll.dll"),
                });
            }

            let proc_addr = GetProcAddress(ntdll, proc_name.as_ptr());
            if proc_addr.is_null() {
                return Err(AppError::ProcessControl {
                    message: String::from("无法获取进程挂起/恢复系统函数"),
                });
            }

            let func: unsafe extern "system" fn(HANDLE) -> i32 = std::mem::transmute(proc_addr);
            let handle = OpenProcess(PROCESS_SUSPEND_RESUME, 0, pid);
            if handle.is_null() {
                return Err(AppError::ProcessControl {
                    message: format!("无法打开目标进程 {pid}"),
                });
            }

            let nt_status = func(handle);
            CloseHandle(handle);

            if nt_status == 0 {
                Ok(())
            } else {
                Err(AppError::ProcessControl {
                    message: format!("Win32 进程控制失败 (NTSTATUS: 0x{nt_status:08x})"),
                })
            }
        }
    }

    pub fn pause_process(pid: u32) -> Result<(), AppError> {
        call_nt_suspend_or_resume(pid, b"NtSuspendProcess\0")
    }

    pub fn resume_process(pid: u32) -> Result<(), AppError> {
        call_nt_suspend_or_resume(pid, b"NtResumeProcess\0")
    }

    pub fn kill_process_by_pid(pid: u32) {
        // SAFETY: Opens handle for termination + synchronization, waits for kernel handle release, then closes.
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE | SYNCHRONIZE, 0, pid);
            if !handle.is_null() {
                let _ = TerminateProcess(handle, 1);
                let _ = WaitForSingleObject(handle, WAIT_TIMEOUT_MS);
                let _ = CloseHandle(handle);
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub use win_proc::{kill_process_by_pid, pause_process, resume_process};
