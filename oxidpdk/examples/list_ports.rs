// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Lists the ethernet ports DPDK found.

use oxidpdk::{Eal, EalError};

fn main() -> Result<(), EalError> {
    let eal_builder = Eal::builder()
        .no_huge()
        .no_pci()
        .in_memory()
        .vdev("net_null0")
        .vdev("net_null1");
    let eal = eal_builder.init()?;
    println!("Detected : {} ports", eal.port_count());
    Ok(())
}
