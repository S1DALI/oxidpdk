// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Build script for oxidpdk-sys.

use std::{env, path::PathBuf, process::Command};

const MIN_DPDK_VERSION: &str = "26.11";

/// DPDK functions exposed to Rust. Keep this list short: every entry is
/// unsafe surface that the safe crate has to wrap and review.
const FUNCTIONS: &[&str] = &[
    "rte_eal_init",
    "rte_eal_cleanup",
    "rte_strerror",
    "rte_eth_dev_count_avail",
    "rte_eth_dev_is_valid_port",
    "rte_eth_find_next_owned_by",
    "rte_eth_dev_info_get",
    "rte_eth_dev_socket_id",
    "rte_eth_macaddr_get",
    "rte_eth_dev_configure",
    "rte_eth_rx_queue_setup",
    "rte_eth_tx_queue_setup",
    "rte_eth_dev_start",
    "rte_eth_dev_stop",
    "rte_eth_dev_close",
    "rte_pktmbuf_pool_create_by_ops",
    "rte_mempool_free",
    "oxi_.*",
];

fn main() {
    println!("cargo:rerun-if-changed=wrapper.h");
    println!("cargo:rerun-if-changed=shim.c");

    pkg_config::Config::new()
        .atleast_version(MIN_DPDK_VERSION)
        .probe("libdpdk")
        .unwrap_or_else(|e| panic!("DPDK >= {MIN_DPDK_VERSION} not found: {e}"));

    // The pkg-config crate only keeps -I and -D, but DPDK headers also need
    // `-include rte_config.h` and `-march=...`.
    let cflags = dpdk_cflags();

    let mut shim = cc::Build::new();
    shim.file("shim.c");
    shim.flag("-Wmissing-prototypes");
    for flag in &cflags {
        shim.flag(flag);
    }
    shim.compile("oxi_shim");

    let mut builder = bindgen::Builder::default()
        .header("wrapper.h")
        .clang_args(&cflags)
        // DPDK's C comments are not valid Rust docs (rustdoc warnings,
        // failing doctests). The C documentation is the reference anyway.
        .generate_comments(false)
        .wrap_unsafe_ops(true)
        .allowlist_var("RTE_MAX_ETHPORTS")
        .allowlist_var("RTE_ETH_DEV_NO_OWNER")
        .allowlist_var("RTE_MBUF_DEFAULT_BUF_SIZE");
    for function in FUNCTIONS {
        builder = builder.allowlist_function(function);
    }
    let bindings = builder
        .generate()
        .expect("bindgen failed to generate DPDK bindings");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("Cargo always sets OUT_DIR"));
    bindings
        .write_to_file(out_dir.join("bindings.rs"))
        .expect("failed to write bindings.rs");
}

fn dpdk_cflags() -> Vec<String> {
    let output = Command::new("pkg-config")
        .args(["--cflags", "libdpdk"])
        .output()
        .expect("failed to run pkg-config");
    assert!(
        output.status.success(),
        "pkg-config --cflags libdpdk failed"
    );

    String::from_utf8(output.stdout)
        .expect("pkg-config output is not valid UTF-8")
        .split_whitespace()
        .map(String::from)
        .collect()
}
