//! Memory for pictures on macOS. The search for pictures needs many megabytes for a moment. The system's allocator keeps
//! such pieces after they are freed (270 MB of them were seen), and the program then looks as if it needed them all the
//! time. Here every big piece comes straight from the system and goes back at once. Windows does that by itself; for
//! Linux `setup` asks glibc for the same.
#[cfg(target_os = "macos")]
pub use mac::Pieces;

/// Call once at the start of the program.
pub fn setup() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn mallopt(what: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
        }
        // M_MMAP_THRESHOLD: a fixed size from which on a piece is given back when it is freed; by default it grows
        // SAFETY: part of glibc, called before other threads run.
        unsafe { mallopt(-3, 1 << 20) };
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::ffi::{c_int, c_void};
    use std::ptr::null_mut;

    /// From this size on a piece has its own pages.
    const BIG: usize = 1 << 20;

    unsafe extern "C" {
        fn mmap(at: *mut c_void, len: usize, allowed: c_int, flags: c_int, file: c_int, from: i64) -> *mut c_void;
        fn munmap(at: *mut c_void, len: usize) -> c_int;
    }

    pub struct Pieces;

    fn big(l: &Layout) -> bool {
        l.size() >= BIG && l.align() <= 4096
    }

    // SAFETY: a piece is big or not by its layout alone, which is the same when it is freed, so each one goes back to where
    // it came from. Pages from mmap are aligned to at least 4096 bytes and hold zeros.
    unsafe impl GlobalAlloc for Pieces {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            if !big(&l) {
                return unsafe { System.alloc(l) };
            }
            // readable and writable; private and not from a file
            let p = unsafe { mmap(null_mut(), l.size(), 1 | 2, 0x0002 | 0x1000, -1, 0) };
            if p as isize == -1 { null_mut() } else { p.cast() }
        }

        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            if big(&l) { unsafe { self.alloc(l) } } else { unsafe { System.alloc_zeroed(l) } }
        }

        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            if big(&l) {
                unsafe { munmap(p.cast(), l.size()) };
            } else {
                unsafe { System.dealloc(p, l) };
            }
        }

        unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
            let new = unsafe { Layout::from_size_align_unchecked(size, l.align()) };
            if !big(&l) && !big(&new) {
                return unsafe { System.realloc(p, l, size) };
            }
            let to = unsafe { self.alloc(new) };
            if !to.is_null() {
                unsafe { std::ptr::copy_nonoverlapping(p, to, l.size().min(size)) };
                unsafe { self.dealloc(p, l) };
            }
            to
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn pieces_keep_what_is_in_them() {
            for (from, to) in [(100, BIG + 5), (BIG + 5, 3 * BIG), (3 * BIG, 2 * BIG), (2 * BIG, 10), (10, 20)] {
                let l = Layout::from_size_align(from, 8).unwrap();
                // SAFETY: the layouts are those the piece was made with
                unsafe {
                    let p = Pieces.alloc_zeroed(l);
                    assert!((0..from).all(|i| *p.add(i) == 0) && p as usize % 8 == 0);
                    (0..from).for_each(|i| *p.add(i) = i as u8);
                    let p = Pieces.realloc(p, l, to);
                    assert!((0..from.min(to)).all(|i| *p.add(i) == i as u8));
                    Pieces.dealloc(p, Layout::from_size_align(to, 8).unwrap());
                }
            }
        }
    }
}
