//! Production transition function, exported to page.js by controller.wasm.
//! State: 0 unavailable, 1 probing, 2 ready, 3 starting, 4 generating,
//! 5 decoding, 6 playable. Event: 0 reset, 1 probe, 2 ready, 3 run,
//! 4 audio, 5 playable, 6 cancel, 7 failure. Rejected transitions are no-ops.
//! `current` is object identity, not a wrapping numeric request counter.
#[no_mangle]
pub extern "C" fn generation_step(state: u32, event: u32, current: bool) -> u32 {
    if !current {
        return state;
    }
    match (state, event) {
        (_, 0) | (1, 7) => 0,
        (0, 1) => 1,
        (1, 2) | (3..=5, 6 | 7) => 2,
        (2 | 6, 3) => 3,
        (3, 2) => 4,
        (4, 4) => 5,
        (5, 5) => 6,
        _ => state,
    }
}

#[cfg(test)]
mod tests {
    use super::generation_step as step;

    #[test]
    fn callbacks_require_the_current_request_and_ordered_predecessors() {
        for state in 0..=6 {
            for event in 0..=8 {
                assert_eq!(step(state, event, false), state);
                let next = step(state, event, true);
                assert!(next <= 6);
                if next != state {
                    match next {
                        0 => assert!(event == 0 || (state == 1 && event == 7)),
                        1 => assert_eq!((state, event), (0, 1)),
                        2 => assert!(
                            (state == 1 && event == 2)
                                || ((3..=5).contains(&state) && matches!(event, 6 | 7))
                        ),
                        3 => assert!(matches!(state, 2 | 6) && event == 3),
                        4 => assert_eq!((state, event), (3, 2)),
                        5 => assert_eq!((state, event), (4, 4)),
                        6 => assert_eq!((state, event), (5, 5)),
                        _ => unreachable!(),
                    }
                }
            }
        }
    }

    #[test]
    fn seeded_late_replies_never_revive_cancelled_or_failed_requests() {
        let mut seed = 502_u32;
        for _ in 0..4096 {
            let mut state = 0;
            for event in [1, 2, 3, 2, 4, 5] {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                if (3..=5).contains(&state) && seed & 4 != 0 {
                    state = step(state, 6 + (seed & 1), true);
                    assert_eq!(state, 2);
                    state = step(state, 3, true);
                    assert_eq!(state, 3);
                    for late in [2, 4, 5, 7] {
                        assert_eq!(step(state, late, false), 3);
                    }
                    break;
                }
                state = step(state, event, true);
            }
            assert!(matches!(state, 3 | 6));
            assert_eq!(step(state, 0, true), 0);
        }
    }
}
