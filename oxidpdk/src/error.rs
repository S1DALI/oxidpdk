// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Error type for failed DPDK calls.

use oxidpdk_sys::oxi_rte_errno;
use std::fmt;

/// A DPDK function failed with the given errno value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawDpdkError {
    /// Name of the DPDK function that failed.
    pub api: &'static str,
    /// Positive errno value describing the failure.
    pub errno: i32,
}

impl fmt::Display for RawDpdkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.errno >= 1000 {
            // some error
            write!(f, "{} failed: DPDK error {}", self.api, self.errno)
        } else {
            let full = std::io::Error::from_raw_os_error(self.errno).to_string();
            let suffix = format!(" (os error {})", self.errno);
            let text = full.strip_suffix(&suffix).unwrap_or(&full);
            write!(f, "{} failed: {} (errno {})", self.api, text, self.errno)
        }
    }
}

impl std::error::Error for RawDpdkError {}

#[cfg_attr(not(test), expect(dead_code, reason = "used from exercise 3"))]
pub(crate) fn check(api: &'static str, ret: i32) -> Result<i32, RawDpdkError> {
    if ret >= 0 {
        Ok(ret)
    } else {
        Err(RawDpdkError {
            api,
            errno: ret.saturating_neg(),
        })
    }
}

#[expect(dead_code, reason = "used from exercise 3")]
pub(crate) fn last_error(api: &'static str) -> RawDpdkError {
    // SAFETY: oxi_rte_errno takes no arguments and only reads the calling thread's rte_errno.
    let errno = unsafe { oxi_rte_errno() };
    RawDpdkError { api, errno }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_keeps_non_negative_values() {
        assert_eq!(check("f", 0), Ok(0));
        assert_eq!(check("f", 3), Ok(3));
    }

    #[test]
    fn check_turns_negative_values_into_errno() {
        assert_eq!(
            check("f", -22),
            Err(RawDpdkError {
                api: "f",
                errno: 22
            })
        );
    }

    #[test]
    fn check_does_not_overflow_on_i32_min() {
        assert_eq!(check("f", i32::MIN).unwrap_err().errno, i32::MAX);
    }

    #[test]
    fn display_shows_system_message() {
        let err = RawDpdkError {
            api: "rte_eth_dev_configure",
            errno: 22,
        };
        assert_eq!(
            err.to_string(),
            "rte_eth_dev_configure failed: Invalid argument (errno 22)"
        );
    }

    #[test]
    fn display_shows_number_for_dpdk_codes() {
        let err = RawDpdkError {
            api: "rte_eal_init",
            errno: 1001,
        };
        assert_eq!(err.to_string(), "rte_eal_init failed: DPDK error 1001");
    }
}
