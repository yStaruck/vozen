//! Integration binary with one test. Count only on the callback thread.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
use vozen_core::{params::EngineParams, pipeline::Pipeline};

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
fn no_callback_allocations() {
    let p = EngineParams::new();
    let mut chain = Pipeline::new(48000.0, &p);
    let mut block = [0.5; 128];
    // The first frame builds the FFT tables of this thread.
    chain.process(&mut [0.0; 480], &p);
    COUNT.with(|n| n.set(0));
    p.calibrate();
    for i in 0..4000 {
        p.set_focus((i % 3) as f32 / 2.0);
        p.set_low_cut(i % 700 < 350);
        p.set_tone([(i % 13) as f32 - 6.0, (i % 7) as f32, -((i % 5) as f32)]);
        p.set_deess((i % 2) as f32);
        p.set_compressor((i % 3) as f32 / 2.0);
        let effect = vozen_core::effects::Effect::ALL[(i / 100) % 8];
        p.set_effect(effect, (i % 11) as f32 / 10.0);
        p.set_gain_db((i % 24) as f32);
        p.set_noise((i % 3) as f32 / 2.0);
        p.set_gate_db((i % 4 > 0).then_some(-20.0 - (i % 60) as f32));
        p.set_bypass(i % 5 == 0);
        chain.process(std::hint::black_box(&mut block), &p);
    }
    assert_eq!(COUNT.with(Cell::get), 0);
}
