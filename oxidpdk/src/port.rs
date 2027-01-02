// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Ethernet ports, with their state in their type.

use std::ffi::c_uint;
use std::fmt;
use std::io::Write;
use std::marker::PhantomData;
use std::mem;
use std::ptr;

use oxidpdk_sys::{rte_eth_conf, rte_eth_dev_info};

use crate::eal::Eal;
use crate::error::{RawDpdkError, check};
use crate::mempool::Mempool;

/// Number of queues of a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortConfig {
    /// Number of receive queues.
    pub rx_queues: u16,
    /// Number of transmit queues.
    pub tx_queues: u16,
}

/// Why an operation on a port failed.
#[derive(Debug)]
pub enum PortError {
    /// No port has this id, or another DPDK component owns it.
    InvalidPort(u16),
    /// This port already has an owner.
    AlreadyTaken(u16),
    /// More queues were requested than the port supports.
    TooManyQueues {
        /// Number of queues requested.
        requested: u16,
        /// Largest number the port supports.
        max: u16,
    },
    /// A queue was declared in [`Port::configure`] but never set up.
    QueueNotSetUp {
        /// `true` for a receive queue, `false` for a transmit queue.
        rx: bool,
        /// Index of the queue.
        queue: u16,
    },
    /// A DPDK function failed.
    Dpdk(RawDpdkError),
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PortError::InvalidPort(id) => write!(f, "port {id} does not exist or is not available"),
            PortError::AlreadyTaken(id) => write!(f, "port {id} already has an owner"),
            PortError::TooManyQueues { requested, max } => {
                write!(
                    f,
                    "{requested} queues requested, but the port supports {max}"
                )
            }
            PortError::QueueNotSetUp { rx, queue } => {
                let kind = if *rx { "receive" } else { "transmit" };
                write!(f, "{kind} queue {queue} was not set up")
            }
            PortError::Dpdk(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for PortError {}

impl From<RawDpdkError> for PortError {
    fn from(err: RawDpdkError) -> Self {
        PortError::Dpdk(err)
    }
}

/// State of a [`Port`] that is not configured yet.
pub struct Unconfigured;

/// State of a [`Port`] that is configured and stopped. Its queues are set up in this state.
pub struct Configured;

/// State of a [`Port`] that is running.
pub struct Started;

/// An ethernet port in the state `S`.
///
/// Each state only has the methods that DPDK allows in it, so calls in the wrong order do
/// not compile:
///
/// | State | Method | Next state |
/// |---|---|---|
/// | [`Unconfigured`] | [`configure`](Port::configure) | [`Configured`] |
/// | [`Configured`] | [`setup_rx_queue`](Port::setup_rx_queue), [`setup_tx_queue`](Port::setup_tx_queue) | [`Configured`] |
/// | [`Configured`] | [`start`](Port::start) | [`Started`] |
/// | [`Started`] | [`stop`](Port::stop) | [`Configured`] |
///
/// Each method takes the port and gives it back in its new state. Dropping the port stops
/// and closes it, and so does an error, because the port is not given back. DPDK removes a
/// closed port: its id is no longer valid.
///
/// ```no_run
/// # use oxidpdk::{Eal, Mempool, PortConfig};
/// let eal = Eal::builder().no_huge().vdev("net_null0").init()?;
/// let pool = Mempool::pktmbuf(&eal, "rx_pool", 8191, -1)?;
/// let port = eal
///     .port(0)?
///     .configure(&PortConfig { rx_queues: 1, tx_queues: 1 })?
///     .setup_rx_queue(0, 1024, &pool)?
///     .setup_tx_queue(0, 1024)?
///     .start()?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// A port that is not configured cannot be started:
///
/// ```compile_fail,E0599
/// # use oxidpdk::Eal;
/// let eal = Eal::builder().no_huge().vdev("net_null0").init()?;
/// let port = eal.port(0)?.start()?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// Nor can a queue be set up on a running port:
///
/// ```compile_fail,E0599
/// # use oxidpdk::{Port, PortError, Started};
/// fn add_queue(port: Port<Started>) -> Result<(), PortError> {
///     port.setup_tx_queue(0, 1024)?;
///     Ok(())
/// }
/// ```
pub struct Port<S> {
    inner: PortInner,
    _state: PhantomData<S>,
}

impl Eal {
    /// Takes the port `id`. Ids start at 0.
    ///
    /// A port has one owner at a time. Once that owner is dropped, the port is closed and
    /// DPDK removes it, so it cannot be taken again.
    ///
    /// # Errors
    ///
    /// - [`PortError::InvalidPort`] if no port has this id, or if another DPDK component,
    ///   such as a failsafe device, owns it;
    /// - [`PortError::AlreadyTaken`] if another [`Port`] has this id.
    pub fn port(&self, id: u16) -> Result<Port<Unconfigured>, PortError> {
        let mut taken = self.lock_ports();
        // SAFETY: the EAL is initialized while `self` exists. Both functions accept any id.
        let available = unsafe {
            // The first check is needed for id RTE_MAX_ETHPORTS, which is what the second
            // function returns when it finds nothing.
            oxidpdk_sys::rte_eth_dev_is_valid_port(id) == 1
                && oxidpdk_sys::rte_eth_find_next_owned_by(
                    id,
                    u64::from(oxidpdk_sys::RTE_ETH_DEV_NO_OWNER),
                ) == u64::from(id)
        };
        if !available {
            return Err(PortError::InvalidPort(id));
        }
        if !taken.insert(id) {
            return Err(PortError::AlreadyTaken(id));
        }

        Ok(Port::new(PortInner {
            id,
            eal: self.clone(),
            pools: Vec::new(),
            rx_ready: Vec::new(),
            tx_ready: Vec::new(),
            maybe_started: false,
        }))
    }
}

impl<S> Port<S> {
    fn new(inner: PortInner) -> Self {
        Self {
            inner,
            _state: PhantomData,
        }
    }

    /// The id of the port.
    pub fn id(&self) -> u16 {
        self.inner.id
    }
}

impl Port<Unconfigured> {
    /// Sets the number of queues of the port. Each one must then be set up.
    ///
    /// If both numbers are 0, DPDK chooses them, and [`Port::start`] still checks that
    /// those queues are set up.
    ///
    /// # Errors
    ///
    /// [`PortError::TooManyQueues`] if the port does not support that many queues, or
    /// [`PortError::Dpdk`]. The port is then closed.
    pub fn configure(mut self, config: &PortConfig) -> Result<Port<Configured>, PortError> {
        self.inner.configure(config)?;
        Ok(Port::new(self.inner))
    }
}

impl Port<Configured> {
    /// Sets up the receive queue `queue`, which stores its packets in mbufs of `pool`.
    ///
    /// Queues are numbered from 0. `descriptors` is the number of packets that the queue
    /// can hold, or 0 for the default of the driver. The port keeps the pool alive.
    ///
    /// # Errors
    ///
    /// [`PortError::Dpdk`], most often with errno 22 (`EINVAL`) if `queue` was not declared
    /// in [`Port::configure`], or if the driver does not support this number of
    /// descriptors. The port is then closed.
    pub fn setup_rx_queue(
        mut self,
        queue: u16,
        descriptors: u16,
        pool: &Mempool,
    ) -> Result<Self, PortError> {
        self.inner.setup_rx_queue(queue, descriptors, pool)?;
        Ok(self)
    }

    /// Sets up the transmit queue `queue`.
    ///
    /// Queues are numbered from 0. `descriptors` is the number of packets that the queue
    /// can hold, or 0 for the default of the driver.
    ///
    /// # Errors
    ///
    /// The same as [`Port::setup_rx_queue`].
    pub fn setup_tx_queue(mut self, queue: u16, descriptors: u16) -> Result<Self, PortError> {
        self.inner.setup_tx_queue(queue, descriptors)?;
        Ok(self)
    }

    /// Starts the port.
    ///
    /// # Errors
    ///
    /// [`PortError::QueueNotSetUp`] if a declared queue was not set up, or
    /// [`PortError::Dpdk`]. The port is then closed.
    pub fn start(mut self) -> Result<Port<Started>, PortError> {
        self.inner.start()?;
        Ok(Port::new(self.inner))
    }
}

impl Port<Started> {
    /// Stops the port. Its queues stay set up, so it can be started again.
    ///
    /// # Errors
    ///
    /// [`PortError::Dpdk`]. The port is then closed.
    pub fn stop(mut self) -> Result<Port<Configured>, PortError> {
        self.inner.stop()?;
        Ok(Port::new(self.inner))
    }
}

/// The port itself. [`Port`] adds the state, and makes sure that the methods below are
/// called in the right order.
///
/// `Drop` is here and not on `Port`, because Rust does not let us move a field out of a type
/// that implements `Drop`.
struct PortInner {
    id: u16,
    eal: Eal,
    /// The pools of the receive queues. Dropped after `PortInner::drop` has closed the port.
    pools: Vec<Mempool>,
    /// For each receive queue, whether it is set up.
    rx_ready: Vec<bool>,
    /// For each transmit queue, whether it is set up.
    tx_ready: Vec<bool>,
    /// Set before the port is started, because it can be running even if that fails.
    maybe_started: bool,
}

impl PortInner {
    fn configure(&mut self, config: &PortConfig) -> Result<(), PortError> {
        let _taken = self.eal.lock_ports();

        let info = self.info()?;
        for (requested, max) in [
            (config.rx_queues, info.max_rx_queues),
            (config.tx_queues, info.max_tx_queues),
        ] {
            if requested > max {
                return Err(PortError::TooManyQueues { requested, max });
            }
        }

        // SAFETY: a C struct of integers and pointers, for which zero is valid. DPDK's own
        // examples use it as the default configuration.
        let conf: rte_eth_conf = unsafe { mem::zeroed() };
        // SAFETY: we own the port, and it is stopped. DPDK copies `conf`.
        let ret = unsafe {
            oxidpdk_sys::rte_eth_dev_configure(self.id, config.rx_queues, config.tx_queues, &conf)
        };
        check("rte_eth_dev_configure", ret)?;

        // Not the numbers in `config`: DPDK chooses them if both are 0.
        let info = self.info()?;
        self.rx_ready = vec![false; usize::from(info.nb_rx_queues)];
        self.tx_ready = vec![false; usize::from(info.nb_tx_queues)];
        Ok(())
    }

    /// The caller must hold the port lock.
    fn info(&self) -> Result<rte_eth_dev_info, RawDpdkError> {
        // SAFETY: a C struct of integers and pointers, for which zero is valid.
        let mut info: rte_eth_dev_info = unsafe { mem::zeroed() };
        // SAFETY: we own the port, and DPDK only writes to `info`.
        let ret = unsafe { oxidpdk_sys::rte_eth_dev_info_get(self.id, &mut info) };
        check("rte_eth_dev_info_get", ret)?;
        Ok(info)
    }

    /// NUMA node of the port. The caller must hold the port lock.
    fn socket(&self) -> c_uint {
        // SAFETY: we own the port.
        let socket = unsafe { oxidpdk_sys::rte_eth_dev_socket_id(self.id) };
        // -1 means "any node". DPDK expects it as an unsigned int too (SOCKET_ID_ANY).
        socket as c_uint
    }

    fn setup_rx_queue(
        &mut self,
        queue: u16,
        descriptors: u16,
        pool: &Mempool,
    ) -> Result<(), PortError> {
        // Before the call: even if it fails, the driver may have taken mbufs.
        self.pools.push(pool.clone());

        let _taken = self.eal.lock_ports();
        // SAFETY: we own the port, and it is configured and stopped. `self.pools` keeps the
        // pool alive until the port is closed. NULL means the driver's default settings.
        let ret = unsafe {
            oxidpdk_sys::rte_eth_rx_queue_setup(
                self.id,
                queue,
                descriptors,
                self.socket(),
                ptr::null(),
                pool.as_ptr(),
            )
        };
        check("rte_eth_rx_queue_setup", ret)?;
        // DPDK refuses a queue that was not declared, so the index is valid.
        self.rx_ready[usize::from(queue)] = true;
        Ok(())
    }

    fn setup_tx_queue(&mut self, queue: u16, descriptors: u16) -> Result<(), PortError> {
        let _taken = self.eal.lock_ports();
        // SAFETY: we own the port, and it is configured and stopped. NULL means the driver's
        // default settings.
        let ret = unsafe {
            oxidpdk_sys::rte_eth_tx_queue_setup(
                self.id,
                queue,
                descriptors,
                self.socket(),
                ptr::null(),
            )
        };
        check("rte_eth_tx_queue_setup", ret)?;
        // DPDK refuses a queue that was not declared, so the index is valid.
        self.tx_ready[usize::from(queue)] = true;
        Ok(())
    }

    fn start(&mut self) -> Result<(), PortError> {
        // DPDK does not check this, and drivers crash on a queue that does not exist.
        for (rx, ready) in [(true, &self.rx_ready), (false, &self.tx_ready)] {
            if let Some(queue) = (0..).zip(ready).find_map(|(q, &ok)| (!ok).then_some(q)) {
                return Err(PortError::QueueNotSetUp { rx, queue });
            }
        }

        let _taken = self.eal.lock_ports();
        self.maybe_started = true;
        // SAFETY: we own the port. It is configured, and all its queues are set up.
        let ret = unsafe { oxidpdk_sys::rte_eth_dev_start(self.id) };
        check("rte_eth_dev_start", ret)?;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), PortError> {
        let _taken = self.eal.lock_ports();
        // SAFETY: we own the port, and nothing uses its queues. DPDK accepts a port that is
        // already stopped.
        let ret = unsafe { oxidpdk_sys::rte_eth_dev_stop(self.id) };
        check("rte_eth_dev_stop", ret)?;
        self.maybe_started = false;
        Ok(())
    }

    fn close(&mut self) -> Result<(), PortError> {
        let mut taken = self.eal.lock_ports();
        // SAFETY: we own the port, and nothing uses it after this. DPDK returns an error if
        // it is still running.
        let ret = unsafe { oxidpdk_sys::rte_eth_dev_close(self.id) };
        check("rte_eth_dev_close", ret)?;
        taken.remove(&self.id);
        Ok(())
    }
}

impl Drop for PortInner {
    fn drop(&mut self) {
        let stopped = if self.maybe_started {
            self.stop()
        } else {
            Ok(())
        };
        if let Err(err) = stopped.and_then(|()| self.close()) {
            // The device may still write to its pools: leaking them is safe, freeing them is
            // not. The leaked clone keeps the EAL, which owns that memory, alive forever.
            mem::forget(mem::take(&mut self.pools));
            mem::forget(self.eal.clone());
            // Not eprintln!, which panics if stderr is closed.
            let _ = writeln!(
                std::io::stderr(),
                "oxidpdk: port {} could not be closed, leaking it: {err}",
                self.id
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display() {
        let too_many = PortError::TooManyQueues {
            requested: 5000,
            max: 16,
        };
        assert_eq!(
            too_many.to_string(),
            "5000 queues requested, but the port supports 16"
        );
        let missing = PortError::QueueNotSetUp { rx: true, queue: 1 };
        assert_eq!(missing.to_string(), "receive queue 1 was not set up");
    }

    #[test]
    fn port_is_send_and_sync() {
        fn check<T: Send + Sync>() {}
        check::<Port<Unconfigured>>();
        check::<Port<Configured>>();
        check::<Port<Started>>();
    }

    #[test]
    fn state_takes_no_memory() {
        assert_eq!(size_of::<Port<Started>>(), size_of::<PortInner>());
    }
}
