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
    for rates in [(48000, 48000), (44100, 44100)] {
        let (tx, mut rx) = pair(2048);
        let params = std::sync::Arc::new(EngineParams::new());
        let mut input = Input::new(tx, params.clone(), Default::default())
            .with_rates(rates.0, rates.1)
            .unwrap();
        let mut out = [0u16; 256];
        // The first frame builds the FFT tables of this thread.
        input.feed(&[0i16; 960], 2);
        params.set_noise(1.0);
        COUNT.with(|n| n.set(0));
        let mut heard = false;
        let tone: [i16; 256] = std::array::from_fn(|i| if i / 32 % 2 == 0 { 4096 } else { -4096 });
        for turn in 0..1000 {
            // A moving tone: the network treats a constant level as nothing to hear.
            params.set_gate_db((turn % 3 > 0).then_some(-50.0));
            params.set_noise(if turn % 2 == 0 { 1.0 } else { 0.4 });
            input.feed(&tone, 2);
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
}
