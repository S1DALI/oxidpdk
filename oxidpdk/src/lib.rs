// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Safe Rust API for DPDK.

mod eal;
mod error;

pub use eal::{Eal, EalBuilder, EalError};
pub use error::RawDpdkError;
