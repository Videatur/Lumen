//! Memory use of the current process, for the log.

use std::fmt;

#[cfg(windows)]
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentProcess;

/// Memory counters of the current process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessMemory {
    /// Physical memory used by this process alone: the "Memory" column
    /// of Task Manager.
    pub private_working_set: usize,
    /// Physical memory in use, including pages shared with other
    /// processes (system DLLs, GPU driver, fonts).
    pub working_set: usize,
    /// Peak working set since the process started.
    pub peak_working_set: usize,
    /// Memory committed for this process ("private bytes"), including
    /// reserved buffer space never touched and pages moved out of RAM.
    pub private: usize,
}

impl ProcessMemory {
    /// Reads the counters, `None` if the call fails.
    #[cfg(not(windows))]
    pub fn current() -> Option<Self> {
        None
    }

    /// Reads the counters, `None` if the call fails.
    #[cfg(windows)]
    pub fn current() -> Option<Self> {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
        #[allow(
            clippy::cast_possible_truncation,
            reason = "the struct is a few dozen bytes"
        )]
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        counters.cb = size;
        // SAFETY: `counters` is a writable PROCESS_MEMORY_COUNTERS_EX2 of
        // `size` bytes; the pseudo handle needs no closing.
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), size) }
            .ok()?;
        Some(Self {
            private_working_set: counters.PrivateWorkingSetSize,
            working_set: counters.WorkingSetSize,
            peak_working_set: counters.PeakWorkingSetSize,
            private: counters.PrivateUsage,
        })
    }
}

impl fmt::Display for ProcessMemory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        #[allow(clippy::cast_precision_loss, reason = "display only")]
        let mb = |b: usize| b as f64 / (1024.0 * 1024.0);
        write!(
            f,
            "private working set {:.1} MB (Task Manager), working set {:.1} MB (peak {:.1} MB), committed {:.1} MB",
            mb(self.private_working_set),
            mb(self.working_set),
            mb(self.peak_working_set),
            mb(self.private)
        )
    }
}
