# oxidpdk

A safe, idiomatic Rust API for [DPDK](https://www.dpdk.org/), not just bindings.

> **Status: early development.** Nothing is usable yet and the API will change.

## Why

DPDK is fast, but its C API leaves a lot of rules to the programmer: initialize
the EAL once, configure a port before starting it, never use one RX queue from
two threads, never free a mempool while packets from it are still alive, never
call DPDK after cleanup. Breaking one of these rules is undefined behavior.

oxidpdk turns as many of these rules as possible into compile-time errors
(typestate, lifetimes, `Send`/`Sync`), and checks the rest at runtime, without
adding cost on the packet fast path.

## Crates

| Crate         | Role                                                                 |
|---------------|----------------------------------------------------------------------|
| `oxidpdk-sys` | Raw FFI bindings generated with bindgen, plus a small C shim for DPDK's inline functions |
| `oxidpdk`     | The safe API, built on top of `oxidpdk-sys`                          |

## Requirements

- Linux
- DPDK 26.11 (LTS), found through pkg-config (`libdpdk`)
- Rust 1.85 or newer

## License

Licensed under any of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))
- BSD 3-Clause license ([LICENSE-BSD](LICENSE-BSD))

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
licensed as above, without any additional terms or conditions.

See [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

---

oxidpdk is an independent project. It is not affiliated with or endorsed by the
DPDK project or the Linux Foundation.
