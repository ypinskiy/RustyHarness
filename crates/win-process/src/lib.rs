//! Minimal safe Windows job-object API.
//!
//! The handle is stored as `usize` so the wrapper remains `Send` and
//! `Sync` without unsafe impls. All unsafe Win32 calls are confined to
//! this crate; callers use the safe `JobObject` API.

/// A Windows job object with kill-on-close semantics.
pub struct JobObject {
    #[cfg(windows)]
    handle: usize,
}

impl JobObject {
    /// Create a job object and request termination of assigned processes
    /// when the last handle is closed.
    #[must_use]
    pub fn new() -> Option<Self> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::JobObjects::CreateJobObjectW;
            use windows_sys::Win32::System::JobObjects::{
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectExtendedLimitInformation, SetInformationJobObject,
            };

            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return None;
            }
            let handle = handle as usize;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = unsafe {
                SetInformationJobObject(
                    handle as windows_sys::Win32::Foundation::HANDLE,
                    JobObjectExtendedLimitInformation,
                    &limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION
                        as *const core::ffi::c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if configured == 0 {
                unsafe {
                    windows_sys::Win32::Foundation::CloseHandle(handle as _);
                }
                return None;
            }
            Some(Self { handle })
        }
        #[cfg(not(windows))]
        {
            Some(Self {})
        }
    }

    /// Assign a process ID to this job. Returns false when the process
    /// cannot be opened or assigned; callers may use a tree-kill fallback.
    pub fn assign_pid(&self, pid: u32) -> bool {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
            use windows_sys::Win32::System::Threading::{
                OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
            };

            let process = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
            if process.is_null() {
                return false;
            }
            let assigned = unsafe { AssignProcessToJobObject(self.handle as _, process) };
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(process);
            }
            assigned != 0
        }
        #[cfg(not(windows))]
        {
            let _ = pid;
            true
        }
    }

    /// Terminate every process currently assigned to the job. Returns
    /// false when the Win32 call fails.
    pub fn terminate(&self) -> bool {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::JobObjects::TerminateJobObject;
            unsafe { TerminateJobObject(self.handle as _, 1) != 0 }
        }
        #[cfg(not(windows))]
        {
            true
        }
    }
}

impl Drop for JobObject {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.handle as _);
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn job_object_terminates_assigned_process() {
        let job = JobObject::new().expect("create job object");
        let mut command = tokio::process::Command::new("cmd");
        command.args(["/C", "timeout /T 5 >nul"]);
        let mut child = command.spawn().expect("spawn child");
        let pid = child.id().expect("child PID");
        assert!(job.assign_pid(pid), "assign child to job");
        job.terminate();
        tokio::time::timeout(std::time::Duration::from_secs(2), child.wait())
            .await
            .expect("job termination must end child")
            .expect("wait for child");
    }
}
