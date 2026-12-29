// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Starts the real EAL, once for this test process.

use oxidpdk::{Eal, EalError};

#[test]
fn eal_starts_once_and_finds_virtual_ports() {
    let eal = Eal::builder()
        .no_huge()
        .no_pci()
        .in_memory()
        .vdev("net_null0")
        .vdev("net_null1")
        .init()
        .unwrap();
    assert_eq!(eal.port_count(), 2);

    let second = Eal::builder().no_huge().init();
    assert!(matches!(second, Err(EalError::AlreadyInitialized)));

    // The failed second init must not disturb the running EAL.
    assert_eq!(eal.port_count(), 2);
}
