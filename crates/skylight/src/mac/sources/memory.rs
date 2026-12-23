//! Memory in use, as Activity Monitor counts it.

use super::{Use, GB};

#[repr(C)]
#[derive(Default)]
struct VmStatistics {
    free: u32,
    active: u32,
    inactive: u32,
    wired: u32,
    zero_fill: u64,
    reactivations: u64,
    pageins: u64,
    pageouts: u64,
    faults: u64,
    cow_faults: u64,
    lookups: u64,
    hits: u64,
    purges: u64,
    purgeable: u32,
    speculative: u32,
    decompressions: u64,
    compressions: u64,
    swapins: u64,
    swapouts: u64,
    compressor: u32,
    throttled: u32,
    external: u32,
    internal: u32,
    uncompressed_in_compressor: u64,
}

unsafe extern "C" {
    fn mach_host_self() -> u32;
    fn host_statistics64(host: u32, flavor: i32, info: *mut VmStatistics, count: *mut u32) -> i32;
    fn host_page_size(host: u32, size: *mut usize) -> i32;
    fn sysctlbyname(name: *const u8, old: *mut u8, size: *mut usize, new: *const u8, new_size: usize) -> i32;
    fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
}

/// Nothing to set up before asking.
pub(super) fn ready() {}

pub fn now() -> Use {
    let (mut total, mut size) = (0u64, size_of::<u64>());
    let mut vm = VmStatistics::default();
    let mut count = (size_of::<VmStatistics>() / size_of::<u32>()) as u32;
    let mut page = 0usize;
    unsafe {
        let host = mach_host_self();
        // 4 is the 64 bit statistics of virtual memory.
        if sysctlbyname(c"hw.memsize".as_ptr().cast(), (&raw mut total).cast(), &mut size, std::ptr::null(), 0) != 0
            || host_statistics64(host, 4, &mut vm, &mut count) != 0
            || host_page_size(host, &mut page) != 0
        {
            return Use::default();
        }
    }
    // App memory, wired and compressed.
    let pages = vm.internal.saturating_sub(vm.purgeable) as u64 + vm.wired as u64 + vm.compressor as u64;
    Use { used: (pages * page as u64) as f32 / GB, total: total as f32 / GB }
}

/// The footprint of a process. None for one that belongs to someone else.
pub fn private(pid: u32) -> Option<u64> {
    // Room for the fourth layout and then some.
    let mut usage = [0u64; 64];
    let read = unsafe { proc_pid_rusage(pid as i32, 4, usage.as_mut_ptr()) };
    // After a 16 byte id come seven numbers, then the footprint.
    (read == 0).then(|| usage[9])
}
