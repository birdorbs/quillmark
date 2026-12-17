//! The render build's memory budget: a global allocator that refuses any
//! allocation past a fixed count of live bytes. A refused allocation aborts,
//! which traps the module like running out of linear memory, so a render that
//! passes the budget rejects as `runtime::backend_trapped`.

use std::alloc::{GlobalAlloc, Layout};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub(crate) struct Budget<A> {
    inner: A,
    limit: usize,
    live: AtomicUsize,
}

impl<A> Budget<A> {
    pub(crate) const fn new(inner: A, limit: usize) -> Self {
        Self {
            inner,
            limit,
            live: AtomicUsize::new(0),
        }
    }

    fn reserve(&self, size: usize) -> bool {
        self.live
            .fetch_update(Relaxed, Relaxed, |live| {
                live.checked_add(size).filter(|&total| total <= self.limit)
            })
            .is_ok()
    }

    fn release(&self, size: usize) {
        self.live.fetch_sub(size, Relaxed);
    }
}

unsafe impl<A: GlobalAlloc> GlobalAlloc for Budget<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !self.reserve(layout.size()) {
            return null_mut();
        }
        let ptr = unsafe { self.inner.alloc(layout) };
        if ptr.is_null() {
            self.release(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if !self.reserve(layout.size()) {
            return null_mut();
        }
        let ptr = unsafe { self.inner.alloc_zeroed(layout) };
        if ptr.is_null() {
            self.release(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { self.inner.dealloc(ptr, layout) };
        self.release(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let old_size = layout.size();
        let growth = new_size.saturating_sub(old_size);
        if !self.reserve(growth) {
            return null_mut();
        }
        let new = unsafe { self.inner.realloc(ptr, layout, new_size) };
        if new.is_null() {
            self.release(growth);
        } else {
            self.release(old_size.saturating_sub(new_size));
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::System;

    #[test]
    fn an_allocation_past_the_budget_fails_and_leaves_what_is_held_intact() {
        let budget = Budget::new(System, 1024);
        let half = Layout::from_size_align(512, 8).unwrap();
        unsafe {
            let a = budget.alloc(half);
            assert!(!a.is_null());
            a.write_bytes(7, 512);

            assert!(budget.realloc(a, half, 1025).is_null());
            assert_eq!(*a.add(511), 7);

            let b = budget.alloc_zeroed(half);
            assert!(!b.is_null());
            assert!(
                budget
                    .alloc(Layout::from_size_align(1, 1).unwrap())
                    .is_null()
            );

            let a = budget.realloc(a, half, 256);
            assert!(!a.is_null());
            assert_eq!(*a.add(255), 7);
            let c = budget.alloc(Layout::from_size_align(256, 8).unwrap());
            assert!(!c.is_null());
            assert!(
                budget
                    .alloc(Layout::from_size_align(1, 1).unwrap())
                    .is_null()
            );

            budget.dealloc(c, Layout::from_size_align(256, 8).unwrap());
            budget.dealloc(b, half);
            budget.dealloc(a, Layout::from_size_align(256, 8).unwrap());
            assert_eq!(budget.live.load(Relaxed), 0);
        }
    }
}
