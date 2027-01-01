// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Safe pools of packet buffers (mbufs).

use std::ffi::CString;
use std::fmt;
use std::io::Write;
use std::ptr::NonNull;
use std::sync::Arc;

use crate::eal::Eal;
use crate::error::{RawDpdkError, last_error};

/// Largest number of mbufs kept in the cache of each lcore.
const MAX_CACHE_SIZE: u32 = 256;

/// Bytes for packet data in each mbuf: 2048, plus DPDK's headroom.
const DATA_ROOM_SIZE: u16 = oxidpdk_sys::RTE_MBUF_DEFAULT_BUF_SIZE as u16;

/// Why [`Mempool::pktmbuf`] failed.
#[derive(Debug)]
pub enum MempoolError {
    /// The name contains a NUL byte.
    InvalidName(String),
    /// DPDK refused to create the pool.
    Dpdk(RawDpdkError),
}

impl fmt::Display for MempoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MempoolError::InvalidName(name) => {
                write!(f, "mempool name {name:?} contains a NUL byte")
            }
            MempoolError::Dpdk(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for MempoolError {}

impl From<RawDpdkError> for MempoolError {
    fn from(err: RawDpdkError) -> Self {
        MempoolError::Dpdk(err)
    }
}

/// A pool of mbufs, the buffers DPDK stores packets in.
///
/// Clones share the same pool, and can be sent to other threads. The pool is freed when
/// the last one is dropped. It keeps the EAL alive until then.
///
/// ```no_run
/// # use oxidpdk::{Eal, Mempool};
/// let eal = Eal::builder().no_huge().init()?;
/// let pool = Mempool::pktmbuf(&eal, "rx_pool", 8191, -1)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone)]
pub struct Mempool {
    inner: Arc<MempoolInner>,
}

impl Mempool {
    /// Creates a pool of `n` mbufs, each with room for 2048 bytes of packet data.
    ///
    /// `socket` is the NUMA node to allocate the memory on, or -1 for any node.
    ///
    /// DPDK uses memory best when `n` is a power of two minus one, such as 8191.
    ///
    /// # Errors
    ///
    /// [`MempoolError::InvalidName`] if `name` contains a NUL byte. Otherwise
    /// [`MempoolError::Dpdk`], most often with one of these errno values:
    ///
    /// - 12 (`ENOMEM`): not enough memory;
    /// - 17 (`EEXIST`): another pool already has this name;
    /// - 22 (`EINVAL`): `n` is 0 or too large;
    /// - 36 (`ENAMETOOLONG`): `name` is longer than 25 bytes.
    pub fn pktmbuf(eal: &Eal, name: &str, n: u32, socket: i32) -> Result<Self, MempoolError> {
        let c_name = CString::new(name).map_err(|_| MempoolError::InvalidName(name.to_string()))?;

        // SAFETY: the EAL is initialized while `eal` exists. Both names are valid C strings,
        // and DPDK copies them.
        let raw = unsafe {
            oxidpdk_sys::rte_pktmbuf_pool_create_by_ops(
                c_name.as_ptr(),
                n,
                n.min(MAX_CACHE_SIZE),
                0, // no private area
                DATA_ROOM_SIZE,
                socket,
                // Always the thread-safe ring: EAL arguments can change the default, and
                // `Send` and `Sync` below rely on it.
                c"ring_mp_mc".as_ptr(),
            )
        };
        let Some(raw) = NonNull::new(raw) else {
            return Err(last_error("rte_pktmbuf_pool_create_by_ops").into());
        };

        Ok(Self {
            inner: Arc::new(MempoolInner {
                raw,
                eal: eal.clone(),
            }),
        })
    }

    /// Returns `true` if every mbuf is back in the pool.
    ///
    /// This is for tests and debugging: it is slow, and the answer can be wrong while
    /// other threads use the pool.
    pub fn is_full(&self) -> bool {
        self.inner.is_full()
    }

    /// The raw pool, valid as long as `self` or one of its clones exists.
    ///
    /// Code that takes mbufs out of the pool must keep a clone until it has given them
    /// back: the check in `MempoolInner::drop` is not reliable while another thread is
    /// giving mbufs back.
    #[cfg_attr(not(test), expect(dead_code, reason = "used by the RX queues"))]
    pub(crate) fn as_ptr(&self) -> *mut oxidpdk_sys::rte_mempool {
        self.inner.raw.as_ptr()
    }
}

struct MempoolInner {
    raw: NonNull<oxidpdk_sys::rte_mempool>,
    /// Dropped after `MempoolInner::drop` has run, so the EAL outlives the pool.
    eal: Eal,
}

// SAFETY: a pool is not tied to the thread that created it, and any thread can free it.
unsafe impl Send for MempoolInner {}
// SAFETY: "ring_mp_mc" lets several threads take and give back mbufs at the same time, and
// each lcore has its own cache. Threads that are not lcores do not use the caches.
unsafe impl Sync for MempoolInner {}

impl MempoolInner {
    fn is_full(&self) -> bool {
        // SAFETY: the pool is valid until `drop` frees it.
        unsafe { oxidpdk_sys::oxi_rte_mempool_full(self.raw.as_ptr()) == 1 }
    }
}

impl Drop for MempoolInner {
    fn drop(&mut self) {
        if self.is_full() {
            // SAFETY: this was the last handle, and no mbuf is in use. `self.eal` is still
            // alive, because fields are dropped after this function.
            unsafe { oxidpdk_sys::rte_mempool_free(self.raw.as_ptr()) };
        } else {
            // Something still uses mbufs of this pool: leaking it is safe, freeing it is not.
            // The leaked clone also keeps the EAL, which owns that memory, alive forever.
            std::mem::forget(self.eal.clone());
            // Not eprintln!, which panics if stderr is closed.
            let _ = writeln!(
                std::io::stderr(),
                "oxidpdk: mempool dropped while some of its mbufs are in use, leaking it"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    #[test]
    fn invalid_name_display() {
        let err = MempoolError::InvalidName("a\0b".to_string());
        assert_eq!(
            err.to_string(),
            r#"mempool name "a\0b" contains a NUL byte"#
        );
    }

    #[test]
    fn mempool_is_send_and_sync() {
        fn check<T: Send + Sync>() {}
        check::<Mempool>();
    }

    /// The only unit test that starts the EAL: it can start only once per process.
    #[test]
    fn pool_with_mbufs_in_use_is_leaked() {
        const BURST: u16 = 32;

        let eal = Eal::builder()
            .no_huge()
            .no_pci()
            .in_memory()
            .vdev("net_null0")
            .init()
            .unwrap();
        let pool = Mempool::pktmbuf(&eal, "leaked", 511, -1).unwrap();
        let raw = pool.as_ptr();

        // Take mbufs out of the pool by receiving packets from the null device.
        let mut mbufs = [ptr::null_mut(); BURST as usize];
        // SAFETY: the calls are in the order DPDK requires, on a port that only this test
        // uses. An all-zero rte_eth_conf is the default configuration.
        let received = unsafe {
            let conf = std::mem::zeroed();
            assert_eq!(oxidpdk_sys::rte_eth_dev_configure(0, 1, 1, &conf), 0);
            let ret = oxidpdk_sys::rte_eth_rx_queue_setup(0, 0, 64, 0, ptr::null(), raw);
            assert_eq!(ret, 0);
            let ret = oxidpdk_sys::rte_eth_tx_queue_setup(0, 0, 64, 0, ptr::null());
            assert_eq!(ret, 0);
            assert_eq!(oxidpdk_sys::rte_eth_dev_start(0), 0);
            oxidpdk_sys::oxi_rte_eth_rx_burst(0, 0, mbufs.as_mut_ptr(), BURST)
        };
        assert_eq!(received, BURST);
        assert!(!pool.is_full());

        // The pool was not freed, so its name is still taken.
        drop(pool);
        let err = Mempool::pktmbuf(&eal, "leaked", 511, -1).err();
        assert!(matches!(err, Some(MempoolError::Dpdk(e)) if e.errno == 17));

        // The EAL was not cleaned up either, so the mbufs are still valid.
        drop(eal);
        for mbuf in mbufs {
            // SAFETY: received above, and given back once.
            unsafe { oxidpdk_sys::oxi_rte_pktmbuf_free(mbuf) };
        }
        // SAFETY: the pool was leaked, so it is still valid.
        assert_eq!(unsafe { oxidpdk_sys::oxi_rte_mempool_full(raw) }, 1);
    }
}
