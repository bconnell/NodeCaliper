// SPDX-License-Identifier: MPL-2.0

use std::time::Instant;

pub struct Probe {
    pub iterations: u64,
    pub elapsed_nanos: u128,
    pub checksum: u64,
}

pub fn run(iterations: u64) -> Probe {
    let start = Instant::now();
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    for i in 0..iterations {
        state = std::hint::black_box(state)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(i ^ 1_442_695_040_888_963_407)
            .rotate_left(13);
    }
    let checksum = std::hint::black_box(state);
    Probe {
        iterations,
        elapsed_nanos: start.elapsed().as_nanos(),
        checksum,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_checksum_same_iteration_count() {
        let first = run(1024);
        let second = run(1024);
        assert_eq!(first.checksum, second.checksum);
        assert_eq!(first.iterations, 1024);
    }

    #[test]
    fn iteration_count_affects_checksum() {
        assert_ne!(run(1).checksum, run(2).checksum);
    }
}
