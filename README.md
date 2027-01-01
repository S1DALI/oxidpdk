<p align="center">
  <a href="https://github.com/S1DALI/oxidpdk"><img src=".github/assets/banner.svg" width="100%" alt="oxidpdk, a safe, idiomatic Rust API for DPDK. Illustration: packets travel through optical fibers into an open server, seen from above. They cross the network card and reach the processor, labeled DPDK. The frame that holds the processor is oxidpdk."></a>
</p>

<p align="center">
  <a href="https://github.com/S1DALI/oxidpdk/actions/workflows/ci.yml"><img src="https://github.com/S1DALI/oxidpdk/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI status"></a>
  <a href="#roadmap"><img src="https://img.shields.io/badge/status-early%20development-c2571a" alt="Status: early development"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/DPDK-26.11%20LTS-1f6f65" alt="DPDK 26.11 LTS"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/Rust-1.85%2B-1f6f65" alt="Rust 1.85 or newer"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0%20%7C%20BSD--3--Clause-1f6f65" alt="License: MIT, Apache-2.0 or BSD-3-Clause"></a>
</p>

<p align="center">
  <a href="#why">Why</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="#try-the-raw-bindings">Try it</a> ·
  <a href="#contributing">Contributing</a> ·
  <a href="#license">License</a> ·
  <a href="https://github.com/S1DALI/oxidpdk/discussions">Discussions</a>
</p>

oxidpdk aims to be a safe, idiomatic Rust API for [DPDK](https://www.dpdk.org/), not just bindings.

> [!WARNING]
> **Early development.** The safe API is not usable yet, nothing is published on crates.io, and everything may change.

## 🛡️ Why <a id="why"></a>

DPDK is fast, but its C API leaves a lot of rules to the programmer. Breaking
one of them is undefined behavior. oxidpdk is designed to turn as many of these
rules as possible into compile-time errors, and to check the rest at runtime,
without adding cost on the packet fast path.

| DPDK's rule | Planned approach in Rust | Checked |
|---|---|---|
| Initialize the EAL only once | A second attempt returns an error | At runtime |
| Configure a port before starting it | Typestate: only a configured port can be started | At compile time |
| Never use one RX queue from two threads | A queue is `Send` but not `Sync` | At compile time |
| Never free a mempool while its packets are alive | The pool is freed once every packet has come back | At runtime |
| Never call DPDK after cleanup | Objects keep the EAL alive until the last one is gone | By construction |

## 🗺️ Roadmap <a id="roadmap"></a>

- [x] Raw bindings to DPDK 26.11
- [x] CI: formatting, lints, tests, docs and minimum Rust version
- [x] Basic error type (`RawDpdkError`)
- [x] Safe EAL startup and shutdown
- [ ] Packet memory pools (in progress)
- [ ] Ports, RX and TX queues
- [ ] Multi-core support
- [ ] Traffic filtering rules
- [ ] First release, 0.1

## 📦 Crates <a id="crates"></a>

| Crate | Role |
|---|---|
| [`oxidpdk-sys`](oxidpdk-sys) | Raw FFI bindings generated with bindgen, plus a small C shim for DPDK's inline functions |
| [`oxidpdk`](oxidpdk) | The safe API, built on top of `oxidpdk-sys` |

## 🚀 Try the raw bindings <a id="try-the-raw-bindings"></a>

### Requirements

- Linux
- DPDK 26.11 (LTS), found through pkg-config (`libdpdk`)
- Rust 1.85 or newer
- A C compiler and libclang, used to build the shim and generate the bindings

This example lists the ports DPDK can see. It uses two virtual devices, so it
needs neither a real network card nor root access:

```sh
git clone https://github.com/S1DALI/oxidpdk
cd oxidpdk
cargo run -p oxidpdk-sys --example raw_list_ports -- \
  --no-huge --no-pci --in-memory --vdev=net_null0 --vdev=net_null1
```

Among DPDK's own messages, it prints `2 port(s) available`, followed by one line per port.

## 🤝 Contributing <a id="contributing"></a>

- 💬 **Question or idea?** Start a [discussion](https://github.com/S1DALI/oxidpdk/discussions).
- 🐛 **Found a bug?** Open an [issue](https://github.com/S1DALI/oxidpdk/issues).
- 🔒 **Security problem?** Report it privately, as described in [SECURITY.md](SECURITY.md).
- 🔧 **Want to write code?** Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## ⚖️ License <a id="license"></a>

oxidpdk is available under three licenses. **Pick the one that suits you**, you
do not have to follow all three.

| License | In short | Full text |
|---|---|---|
| **MIT** | Short and permissive | [LICENSE-MIT](LICENSE-MIT) |
| **Apache 2.0** | Permissive, with an explicit patent grant | [LICENSE-APACHE](LICENSE-APACHE) |
| **BSD 3-Clause** | Permissive, and the license of DPDK's core libraries | [LICENSE-BSD](LICENSE-BSD) |

The summaries are only a guide: the license texts are what counts.
SPDX identifier: `MIT OR Apache-2.0 OR BSD-3-Clause`.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
licensed as above, without any additional terms or conditions.

---

<p align="center">
  <sub>oxidpdk is an independent project. It is not affiliated with or endorsed by the DPDK project or the Linux Foundation.</sub>
</p>
