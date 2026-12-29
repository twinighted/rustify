//! The allocator of the app and the memory it gives back to the system when it rests.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The allocator of the app: the system allocator with a count of the bytes in use, so a heavy
/// moment (a big page, a cover, a scan) can be seen and given back when the app goes to sleep.
pub struct Tracked;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grew(bytes: usize) {
    let now = LIVE.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PEAK.fetch_max(now, Ordering::Relaxed);
}

fn shrank(bytes: usize) {
    LIVE.fetch_sub(bytes, Ordering::Relaxed);
}

unsafe impl GlobalAlloc for Tracked {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            grew(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            grew(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        shrank(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                grew(new_size - layout.size());
            } else {
                shrank(layout.size() - new_size);
            }
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Tracked = Tracked;

/// Bytes the app has allocated and not freed yet.
#[allow(dead_code)]
pub fn live_bytes() -> usize {
    LIVE.load(Ordering::Relaxed)
}

/// The most bytes the app held at one time since it started.
#[allow(dead_code)]
pub fn peak_bytes() -> usize {
    PEAK.load(Ordering::Relaxed)
}

/// For an app that goes on without a window, or rests: what it does not touch any more leaves the
/// RAM, too. Freed pages of the heap are handed back to the system now, not at some later reuse.
pub fn give_back() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::{
            Memory::{GetProcessHeap, HeapCompact, HeapOptimizeResources, HeapSetInformation, HEAP_FLAGS},
            Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
        };
        // HEAP_OPTIMIZE_RESOURCES_INFORMATION: its version and no flags.
        let info = [1u32, 0];
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&info as *const _ as _), size_of_val(&info));
        if let Ok(heap) = GetProcessHeap() {
            HeapCompact(heap, HEAP_FLAGS(0));
        }
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        malloc_trim(0);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
        }
        malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Resident memory of this process, as the system counts it.
    #[cfg(any(target_os = "linux", windows))]
    fn rss_bytes() -> usize {
        #[cfg(target_os = "linux")]
        {
            let status = std::fs::read_to_string("/proc/self/status").expect("status");
            let line = status.lines().find(|l| l.starts_with("VmRSS:")).expect("VmRSS");
            line.split_whitespace().nth(1).and_then(|kb| kb.parse::<usize>().ok()).expect("kB") * 1024
        }
        #[cfg(windows)]
        {
            use windows::Win32::System::{
                ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
                Threading::GetCurrentProcess,
            };
            let mut own = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
            let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut own, own.cb).as_bool() };
            if ok { own.WorkingSetSize } else { 0 }
        }
    }

    /// A heavy moment (a big page, a scan) leaves the heap in use. After it is dropped the pages
    /// stay in the heap until the purge, and then the memory goes back to the system as it was.
    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn a_heavy_load_goes_back_to_the_system_after_the_purge() {
        // Before: touch the heap so the first allocation does not grow it after the measure.
        let warm: Vec<Vec<u8>> = (0..16).map(|_| vec![0u8; 64 * 1024]).collect();
        drop(warm);
        let before = rss_bytes();
        let live_before = live_bytes();
        let peak_before = peak_bytes();
        // 32 MiB in blocks small enough to stay in the process heap and not in their own mappings.
        let blocks: Vec<Vec<u8>> = (0..512).map(|i| vec![i as u8; 64 * 1024]).collect();
        let heavy = rss_bytes();
        let live_heavy = live_bytes();
        assert!(live_heavy >= live_before + 30 * 1024 * 1024, "the blocks are not counted in live bytes");
        assert!(peak_bytes() >= peak_before.max(live_heavy));
        assert!(heavy >= before + 24 * 1024 * 1024, "RSS did not grow with the load: {before} -> {heavy}");
        drop(blocks);
        assert!(live_bytes() + 1024 * 1024 <= live_heavy, "the blocks are still counted after the drop");
        give_back();
        let after = rss_bytes();
        let freed = heavy.saturating_sub(after);
        if live_before == live_bytes() {
            assert!(
                after <= before + 8 * 1024 * 1024,
                "freed pages did not go back: before {before}, heavy {heavy}, after purge {after}"
            );
        }
        assert!(freed >= 24 * 1024 * 1024 || after <= before + 8 * 1024 * 1024);
        eprintln!("RSS before {before} B, heavy {heavy} B, after purge {after} B (freed {freed} B)");
    }

    #[test]
    fn the_allocator_counts_what_is_live() {
        let hold = vec![1u8; 4 * 1024 * 1024];
        let during = live_bytes();
        assert!(during >= hold.len());
        assert!(peak_bytes() >= during);
        drop(hold);
        assert!(live_bytes() + 3 * 1024 * 1024 <= during, "the block is still counted after the drop");
    }
}
