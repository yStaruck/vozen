//! Integration binary with one test. Count only on the callback thread.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
use vozen_core::params::EngineParams;

thread_local! {static COUNT:Cell<usize>=const {Cell::new(0)};}
struct Counting;
#[global_allocator]
static ALLOC: Counting = Counting;

// SAFETY: forward every request to System without changing layout or pointer.
// The thread-local counter has constant initialization and no destructor.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.with(|n| n.set(n.get().wrapping_add(1)));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn duplex_without_allocations() {
    use vozen_engine::{
        live::{render, Input},
        ring::pair,
    };
    let (tx, mut rx) = pair(2048);
    let mut input = Input::new(
        tx,
        std::sync::Arc::new(EngineParams::new()),
        Default::default(),
    );
    let mut out = [0u16; 256];
    COUNT.with(|n| n.set(0));
    let mut heard = false;
    for _ in 0..1000 {
        input.feed(&[1024i16; 256], 2);
        let ready = render(&mut rx, &mut out, 2);
        heard |= ready && out.iter().any(|&x| x != 32768);
        std::hint::black_box(&out);
    }
    assert_eq!(COUNT.with(Cell::get), 0);
    assert!(
        heard,
        "duplex must leave prefill and produce non-silent samples"
    );
}
