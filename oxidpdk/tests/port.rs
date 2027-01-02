// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Runs real ports. One test, because the EAL starts once per process.

use std::ffi::{CStr, c_char, c_int};
use std::thread;

use oxidpdk::{Configured, Eal, Mempool, MempoolError, Port, PortConfig, PortError};

const ONE_EACH: PortConfig = PortConfig {
    rx_queues: 1,
    tx_queues: 1,
};

fn configured(eal: &Eal, id: u16, rx_queues: u16, tx_queues: u16) -> Port<Configured> {
    let config = PortConfig {
        rx_queues,
        tx_queues,
    };
    eal.port(id).unwrap().configure(&config).unwrap()
}

// SAFETY: the declaration in rte_dev.h. Not in oxidpdk-sys, because only this test uses it.
unsafe extern "C" {
    fn rte_dev_probe(devargs: *const c_char) -> c_int;
}

/// Adds a virtual device. DPDK gives it the lowest free id.
fn hotplug(name: &CStr) {
    // SAFETY: the EAL is initialized, no other thread uses the ports, and DPDK copies `name`.
    let ret = unsafe { rte_dev_probe(name.as_ptr()) };
    assert_eq!(ret, 0);
}

#[test]
fn port_lifecycle() {
    let mut builder = Eal::builder().no_huge().no_pci().in_memory();
    for i in 0..9 {
        builder = builder.vdev(&format!("net_null{i}"));
    }
    let eal = builder.init().unwrap();
    assert_eq!(eal.port_count(), 9);
    let pool = Mempool::pktmbuf(&eal, "rx_pool", 8191, -1).unwrap();

    // The whole lifecycle, with a restart and a move to another thread.
    let port = eal.port(0).unwrap();
    assert_eq!(port.id(), 0);
    assert!(matches!(eal.port(0), Err(PortError::AlreadyTaken(0))));
    let port = port
        .configure(&ONE_EACH)
        .unwrap()
        .setup_rx_queue(0, 1024, &pool)
        .unwrap()
        .setup_tx_queue(0, 1024)
        .unwrap()
        .start()
        .unwrap();
    let port = port.stop().unwrap().start().unwrap();
    thread::spawn(move || drop(port)).join().unwrap();

    // It was closed, so DPDK removed it, and its id can be used again.
    assert_eq!(eal.port_count(), 8);
    assert!(matches!(eal.port(0), Err(PortError::InvalidPort(0))));
    hotplug(c"net_null9");
    drop(eal.port(0).unwrap());

    // Ids that no port has, with RTE_MAX_ETHPORTS and the largest one.
    let max = u16::try_from(oxidpdk_sys::RTE_MAX_ETHPORTS).unwrap();
    for id in [20, max, u16::MAX] {
        assert!(matches!(eal.port(id), Err(PortError::InvalidPort(i)) if i == id));
    }

    // Too many queues, in each direction.
    for (id, rx_queues, tx_queues) in [(1, 5000, 1), (2, 1, 5000)] {
        let config = PortConfig {
            rx_queues,
            tx_queues,
        };
        assert!(matches!(
            eal.port(id).unwrap().configure(&config),
            Err(PortError::TooManyQueues {
                requested: 5000,
                ..
            })
        ));
        // An error closes the port.
        assert!(matches!(eal.port(id), Err(PortError::InvalidPort(_))));
    }

    // A declared queue that is not set up, in each direction.
    let port = configured(&eal, 3, 2, 1)
        .setup_rx_queue(0, 512, &pool)
        .unwrap()
        .setup_tx_queue(0, 512)
        .unwrap();
    assert!(matches!(
        port.start(),
        Err(PortError::QueueNotSetUp { rx: true, queue: 1 })
    ));
    let port = configured(&eal, 4, 1, 1)
        .setup_rx_queue(0, 512, &pool)
        .unwrap();
    assert!(matches!(
        port.start(),
        Err(PortError::QueueNotSetUp {
            rx: false,
            queue: 0
        })
    ));

    // With 0 queues in both directions, DPDK declares some.
    assert!(matches!(
        configured(&eal, 5, 0, 0).start(),
        Err(PortError::QueueNotSetUp { rx: true, queue: 0 })
    ));

    // A queue that was not declared.
    assert!(matches!(
        configured(&eal, 6, 1, 1).setup_rx_queue(1, 512, &pool),
        Err(PortError::Dpdk(err)) if err.api == "rte_eth_rx_queue_setup" && err.errno == 22
    ));

    // Only one thread gets the port.
    let owners: Vec<_> = thread::scope(|s| {
        let threads: Vec<_> = (0..8).map(|_| s.spawn(|| eal.port(7).ok())).collect();
        threads
            .into_iter()
            .filter_map(|t| t.join().unwrap())
            .collect()
    });
    assert_eq!(owners.len(), 1);
    drop(owners);

    // The port keeps its pool alive: the name of the pool stays taken until the port closes.
    let port = configured(&eal, 8, 1, 1)
        .setup_rx_queue(0, 0, &pool)
        .unwrap()
        .setup_tx_queue(0, 0)
        .unwrap()
        .start()
        .unwrap();
    drop(pool);
    assert!(matches!(
        Mempool::pktmbuf(&eal, "rx_pool", 511, -1),
        Err(MempoolError::Dpdk(err)) if err.errno == 17
    ));
    drop(port);
    Mempool::pktmbuf(&eal, "rx_pool", 511, -1).unwrap();

    // The port keeps the EAL alive.
    hotplug(c"net_null10");
    let port = eal.port(0).unwrap();
    drop(eal);
    port.configure(&ONE_EACH).unwrap();
}
