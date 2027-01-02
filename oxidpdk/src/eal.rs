// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//! Safe initialization and cleanup of the DPDK Environment Abstraction Layer (EAL).

use std::collections::HashSet;
use std::ffi::{CString, c_char, c_int};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::error::{RawDpdkError, last_error};

static INITIALIZED: AtomicBool = AtomicBool::new(false);

/// Why [`EalBuilder::init`] failed.
#[derive(Debug)]
pub enum EalError {
    /// The EAL was already initialized in this process.
    AlreadyInitialized,
    /// An argument contains a NUL byte.
    InvalidArgument(String),
    /// `rte_eal_init` failed.
    Dpdk(RawDpdkError),
}

impl fmt::Display for EalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EalError::AlreadyInitialized => {
                write!(f, "the EAL can only be initialized once per process")
            }
            EalError::InvalidArgument(arg) => {
                write!(f, "EAL argument {arg:?} contains a NUL byte")
            }
            EalError::Dpdk(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for EalError {}

impl From<RawDpdkError> for EalError {
    fn from(err: RawDpdkError) -> Self {
        EalError::Dpdk(err)
    }
}

/// Collects EAL arguments, then initializes the EAL with [`EalBuilder::init`].
///
/// ```no_run
/// # use oxidpdk::Eal;
/// let eal = Eal::builder()
///     .no_huge()
///     .vdev("net_null0")
///     .init()?;
/// # Ok::<(), oxidpdk::EalError>(())
/// ```
#[derive(Default)]
pub struct EalBuilder {
    args: Vec<String>,
}

impl EalBuilder {
    /// Runs DPDK on the given lcores (`-l`), for example `"0-3"`.
    pub fn lcores(mut self, list: &str) -> Self {
        self.args.push("-l".to_string());
        self.args.push(list.to_string());
        self
    }

    /// Adds a virtual device, for example `"net_null0"` or `"net_pcap0,rx_pcap=in.pcap"`.
    ///
    /// An unknown driver makes [`EalBuilder::init`] fail, but an unknown key does not:
    /// the device is just missing, so check [`Eal::port_count`].
    pub fn vdev(mut self, spec: &str) -> Self {
        self.args.push(format!("--vdev={spec}"));
        self
    }

    /// Disables the PCI bus (`--no-pci`).
    pub fn no_pci(mut self) -> Self {
        self.args.push("--no-pci".to_string());
        self
    }

    /// Runs without hugepages (`--no-huge`).
    pub fn no_huge(mut self) -> Self {
        self.args.push("--no-huge".to_string());
        self
    }

    /// Keeps DPDK's runtime data in memory instead of files (`--in-memory`).
    pub fn in_memory(mut self) -> Self {
        self.args.push("--in-memory".to_string());
        self
    }

    /// Adds one raw EAL argument, for options this builder has no method for.
    ///
    /// DPDK checks the arguments only in [`EalBuilder::init`]:
    ///
    /// - an unknown option makes DPDK exit the whole program with status 234;
    /// - an argument that is not an option (no leading `-`) is silently ignored;
    /// - `--proc-type=secondary` is not supported for now.
    pub fn arg(mut self, raw: &str) -> Self {
        self.args.push(raw.to_string());
        self
    }

    /// Adds several raw EAL arguments, for example the ones given on the command line.
    ///
    /// The same rules as [`EalBuilder::arg`] apply to each of them.
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for arg in args {
            self.args.push(arg.as_ref().to_string());
        }
        self
    }

    /// Initializes the EAL. Only the first call in a process can succeed.
    pub fn init(self) -> Result<Eal, EalError> {
        let program = std::env::args_os().next().map_or_else(
            || "oxidpdk".to_string(),
            |p| p.to_string_lossy().into_owned(),
        );
        let mut argv = Argv::new(std::iter::once(&program).chain(&self.args))?;

        if INITIALIZED
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(EalError::AlreadyInitialized);
        }

        // SAFETY: argv is NULL-terminated and owned by us; INITIALIZED makes this the only call.
        let ret = unsafe { oxidpdk_sys::rte_eal_init(argv.argc(), argv.as_mut_ptr()) };
        if ret < 0 {
            let err = last_error("rte_eal_init");
            // DPDK may still point into argv.
            std::mem::forget(argv);
            return Err(EalError::Dpdk(err));
        }

        Ok(Eal {
            inner: Arc::new(EalInner {
                taken_ports: Mutex::new(HashSet::new()),
                _argv: argv,
            }),
        })
    }
}

/// Handle on the initialized EAL.
///
/// Clones share the same EAL; `rte_eal_cleanup` runs when the last one is dropped.
#[derive(Clone)]
pub struct Eal {
    inner: Arc<EalInner>,
}

impl Eal {
    /// Starts building the EAL arguments.
    pub fn builder() -> EalBuilder {
        EalBuilder::default()
    }

    /// Number of ethernet ports DPDK found.
    pub fn port_count(&self) -> u16 {
        let _taken = self.lock_ports();
        // SAFETY: the EAL is initialized while `self` exists.
        unsafe { oxidpdk_sys::rte_eth_dev_count_avail() }
    }

    /// Locks the ports, and gives the ids that already have an owner.
    ///
    /// DPDK does not promise that its port functions are thread-safe, so each call to one of
    /// them must hold this lock. Receiving and sending packets do not need it.
    pub(crate) fn lock_ports(&self) -> MutexGuard<'_, HashSet<u16>> {
        // No code panics halfway through a change of the set, so it is valid even if poisoned.
        self.inner
            .taken_ports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

struct EalInner {
    /// Ids of the ports that have an owner.
    taken_ports: Mutex<HashSet<u16>>,
    _argv: Argv,
}

impl Drop for EalInner {
    fn drop(&mut self) {
        // SAFETY: last handle on the EAL; argv is dropped after this call.
        unsafe { oxidpdk_sys::rte_eal_cleanup() };
    }
}

struct Argv {
    strings: Vec<*mut [u8]>,
    ptrs: Vec<*mut c_char>,
}

// SAFETY: Rust never dereferences these pointers, it only frees them in Drop.
unsafe impl Send for Argv {}
// SAFETY: `&Argv` gives no access to the pointed-to memory.
unsafe impl Sync for Argv {}

impl Argv {
    fn new<'a>(args: impl IntoIterator<Item = &'a String>) -> Result<Self, EalError> {
        let checked = args
            .into_iter()
            .map(|arg| {
                CString::new(arg.as_str()).map_err(|_| EalError::InvalidArgument(arg.clone()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let strings: Vec<*mut [u8]> = checked
            .into_iter()
            .map(|c| Box::into_raw(c.into_bytes_with_nul().into_boxed_slice()))
            .collect();
        let mut ptrs: Vec<*mut c_char> = strings.iter().map(|&s| s.cast()).collect();
        ptrs.push(std::ptr::null_mut());
        Ok(Self { strings, ptrs })
    }

    fn argc(&self) -> c_int {
        c_int::try_from(self.strings.len()).unwrap_or(c_int::MAX)
    }

    fn as_mut_ptr(&mut self) -> *mut *mut c_char {
        self.ptrs.as_mut_ptr()
    }
}

impl Drop for Argv {
    fn drop(&mut self) {
        for &s in &self.strings {
            // SAFETY: from Box::into_raw in Argv::new, freed once.
            drop(unsafe { Box::from_raw(s) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_produces_eal_arguments() {
        let b = Eal::builder()
            .no_huge()
            .no_pci()
            .in_memory()
            .lcores("0-3")
            .vdev("net_null0");
        assert_eq!(
            b.args,
            [
                "--no-huge",
                "--no-pci",
                "--in-memory",
                "-l",
                "0-3",
                "--vdev=net_null0"
            ]
        );
    }

    #[test]
    fn arg_and_args_pass_text_through() {
        let b = Eal::builder()
            .arg("-a")
            .args(["0000:3b:00.0", "--file-prefix=oxi"]);
        assert_eq!(b.args, ["-a", "0000:3b:00.0", "--file-prefix=oxi"]);
    }

    #[test]
    fn nul_byte_is_rejected() {
        let program = "prog".to_string();
        let bad = "a\0b".to_string();
        let err = Argv::new([&program, &bad]).err();
        assert!(matches!(err, Some(EalError::InvalidArgument(arg)) if arg == "a\0b"));
    }

    #[test]
    fn argv_ends_with_null() {
        let program = "prog".to_string();
        let mut argv = Argv::new([&program]).unwrap();
        assert_eq!(argv.argc(), 1);
        // SAFETY: argv holds argc + 1 pointers.
        assert!(unsafe { *argv.as_mut_ptr().add(1) }.is_null());
    }
}
