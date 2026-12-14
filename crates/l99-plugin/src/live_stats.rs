//! CPU load from the system (sysinfo) and GPU load from the Windows performance counters ("GPU Engine(*engtype_3D)", summed and clamped;
//! an approximation). Ported from the maintainer's live sender (L99-LIVE-SENDER-R3). No temperatures: the vendor driver's sensor program is the
//! only source that was found and it is not used (see docs/RUST_STAGE0_SPEC.md).

pub struct Stats {
    sys: sysinfo::System,
    #[cfg(windows)]
    gpu: Option<pdh::Gpu>,
}

impl Stats {
    pub fn new() -> Stats {
        let mut sys = sysinfo::System::new();
        sys.refresh_cpu();
        Stats {
            sys,
            #[cfg(windows)]
            gpu: pdh::Gpu::new().ok(),
        }
    }

    pub fn cpu(&mut self) -> i32 {
        self.sys.refresh_cpu();
        (self.sys.global_cpu_info().cpu_usage().round() as i32).clamp(0, 100)
    }

    #[cfg(windows)]
    pub fn gpu(&mut self) -> Option<i32> {
        self.gpu.as_mut().and_then(|g| g.sample().ok())
    }

    #[cfg(not(windows))]
    pub fn gpu(&mut self) -> Option<i32> {
        None
    }
}

#[cfg(windows)]
mod pdh {
    #[repr(C)]
    struct Item {
        name: *mut u16,
        status: u32,
        value: f64,
    }

    #[link(name = "pdh")]
    unsafe extern "system" {
        fn PdhOpenQueryW(src: *const u16, user: usize, q: *mut isize) -> u32;
        fn PdhAddEnglishCounterW(q: isize, path: *const u16, user: usize, c: *mut isize) -> u32;
        fn PdhCollectQueryData(q: isize) -> u32;
        fn PdhGetFormattedCounterArrayW(c: isize, fmt: u32, size: *mut u32, count: *mut u32, items: *mut u8) -> u32;
    }

    const FMT_DOUBLE: u32 = 0x0000_0200;
    const MORE_DATA: u32 = 0x8000_07D2;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct Gpu {
        q: isize,
        c: isize,
    }

    impl Gpu {
        pub fn new() -> Result<Gpu, u32> {
            let (mut q, mut c) = (0isize, 0isize);
            unsafe {
                let r = PdhOpenQueryW(std::ptr::null(), 0, &mut q);
                if r != 0 {
                    return Err(r);
                }
                let p = w("\\GPU Engine(*engtype_3D)\\Utilization Percentage");
                let r = PdhAddEnglishCounterW(q, p.as_ptr(), 0, &mut c);
                if r != 0 {
                    return Err(r);
                }
                PdhCollectQueryData(q);
            }
            Ok(Gpu { q, c })
        }

        pub fn sample(&mut self) -> Result<i32, u32> {
            unsafe {
                let r = PdhCollectQueryData(self.q);
                if r != 0 {
                    return Err(r);
                }
                let (mut size, mut count) = (0u32, 0u32);
                let r = PdhGetFormattedCounterArrayW(self.c, FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
                if r != MORE_DATA && r != 0 {
                    return Err(r);
                }
                if size == 0 {
                    return Ok(0);
                }
                let mut buf = vec![0u64; (size as usize + 7) / 8];
                let r = PdhGetFormattedCounterArrayW(self.c, FMT_DOUBLE, &mut size, &mut count, buf.as_mut_ptr() as *mut u8);
                if r != 0 {
                    return Err(r);
                }
                let items = std::slice::from_raw_parts(buf.as_ptr() as *const Item, count as usize);
                let total: f64 = items.iter().filter(|i| i.status == 0).map(|i| i.value).sum();
                Ok(total.round().clamp(0.0, 100.0) as i32)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_load_is_a_percentage() {
        let mut s = Stats::new();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let c = s.cpu();
        assert!((0..=100).contains(&c), "{}", c);
        if let Some(g) = s.gpu() {
            assert!((0..=100).contains(&g), "{}", g);
        }
    }
}
