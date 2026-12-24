// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Lists the Ethernet ports seen by DPDK, using only the raw bindings.

use std::ffi::{CStr, c_char};
use std::process::ExitCode;

use oxidpdk_sys::{
    RTE_MAX_ETHPORTS, oxi_rte_errno, rte_eal_cleanup, rte_eal_init, rte_eth_dev_count_avail,
    rte_eth_dev_is_valid_port, rte_eth_macaddr_get, rte_ether_addr, rte_strerror,
};

fn main() -> ExitCode {
    // DPDK may edit the argument strings in place, so it gets copies we own.
    let mut args: Vec<Vec<u8>> = std::env::args()
        .map(|arg| [arg.as_bytes(), &[0]].concat())
        .collect();
    let mut argv: Vec<*mut c_char> = args.iter_mut().map(|a| a.as_mut_ptr().cast()).collect();
    let argc = i32::try_from(argv.len()).expect("too many arguments");

    // SAFETY: argv holds argc NUL-terminated strings owned by `args`, which
    // outlives the EAL. This is the only call to rte_eal_init.
    if unsafe { rte_eal_init(argc, argv.as_mut_ptr()) } < 0 {
        eprintln!("EAL initialization failed: {}", last_error());
        return ExitCode::FAILURE;
    }

    // SAFETY: the EAL is initialized.
    let count = unsafe { rte_eth_dev_count_avail() };
    println!("{count} port(s) available");

    for port_id in 0..RTE_MAX_ETHPORTS as u16 {
        // SAFETY: the EAL is initialized; any port id may be tested.
        if unsafe { rte_eth_dev_is_valid_port(port_id) } == 0 {
            continue;
        }
        let mut mac = rte_ether_addr { addr_bytes: [0; 6] };
        // SAFETY: port_id is valid and `mac` is writable.
        if unsafe { rte_eth_macaddr_get(port_id, &mut mac) } != 0 {
            eprintln!("port {port_id}: no MAC address: {}", last_error());
            continue;
        }
        let [a, b, c, d, e, f] = mac.addr_bytes;
        println!("port {port_id}: {a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{f:02x}");
    }

    // SAFETY: the EAL is initialized and no DPDK object is used afterwards.
    if unsafe { rte_eal_cleanup() } != 0 {
        eprintln!("EAL cleanup failed: {}", last_error());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn last_error() -> String {
    // SAFETY: rte_strerror returns a NUL-terminated string, copied out at once.
    unsafe { CStr::from_ptr(rte_strerror(oxi_rte_errno())) }
        .to_string_lossy()
        .into_owned()
}
