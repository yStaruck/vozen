use vozen_engine::ring::pair;

#[test]
fn prefill_restarts_after_starvation() {
    for requested in 0usize..=129 {
        let capacity = requested.max(8);
        let (mut tx, mut rx) = pair(requested);
        for sentinel in [0.25, -0.5, 0.75] {
            for _ in 1..capacity / 2 {
                assert!(tx.push(sentinel));
            }
            rx.begin_block();
            assert_eq!(rx.sample(), None);
            assert!(tx.push(sentinel));
            rx.begin_block();
            assert_eq!(rx.sample(), Some(sentinel));
            for _ in 0..capacity {
                if let Some(x) = rx.sample() {
                    assert_eq!(x, sentinel);
                }
            }
            assert_eq!(rx.sample(), None);
        }
        for _ in 0..capacity {
            assert!(tx.push(0.));
        }
        assert!(!tx.push(1.));
    }
}
