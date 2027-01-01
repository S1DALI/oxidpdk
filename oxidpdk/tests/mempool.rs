// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Creates and frees real mempools. One test, because the EAL starts once per process.

use std::thread;

use oxidpdk::{Eal, Mempool, MempoolError};

fn errno(result: Result<Mempool, MempoolError>) -> i32 {
    match result {
        Err(MempoolError::Dpdk(err)) => err.errno,
        Err(err) => panic!("unexpected error: {err}"),
        Ok(_) => panic!("the pool should not have been created"),
    }
}

#[test]
fn mempool_lifecycle() {
    let eal = Eal::builder()
        .no_huge()
        .no_pci()
        .in_memory()
        // A default that is not thread-safe, which Mempool must not use.
        .arg("--mbuf-pool-ops-name=ring_sp_sc")
        .init()
        .unwrap();

    let pool = Mempool::pktmbuf(&eal, "pool", 8191, -1).unwrap();
    assert!(pool.is_full());

    // Errors.
    assert_eq!(errno(Mempool::pktmbuf(&eal, "pool", 8191, -1)), 17); // EEXIST
    assert_eq!(errno(Mempool::pktmbuf(&eal, "empty", 0, -1)), 22); // EINVAL
    assert_eq!(errno(Mempool::pktmbuf(&eal, "huge", u32::MAX, -1)), 22); // EINVAL
    assert_eq!(errno(Mempool::pktmbuf(&eal, &"a".repeat(26), 511, -1)), 36); // ENAMETOOLONG
    assert!(matches!(
        Mempool::pktmbuf(&eal, "a\0b", 511, -1),
        Err(MempoolError::InvalidName(name)) if name == "a\0b"
    ));

    // The longest name, and a pool smaller than the cache.
    Mempool::pktmbuf(&eal, &"a".repeat(25), 1, -1).unwrap();

    // The pool lives until its last clone is dropped, here in another thread.
    let clone = pool.clone();
    drop(pool);
    assert_eq!(errno(Mempool::pktmbuf(&eal, "pool", 511, -1)), 17); // EEXIST
    thread::spawn(move || {
        assert!(clone.is_full());
        drop(clone);
    })
    .join()
    .unwrap();

    // It was really freed: its name is available again.
    let pool = Mempool::pktmbuf(&eal, "pool", 511, -1).unwrap();

    // The pool keeps the EAL alive.
    drop(eal);
    assert!(pool.is_full());
}
