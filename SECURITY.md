# Security policy

## Supported versions

oxidpdk has no release yet. Until 0.1.0, only the `main` branch is supported.
After that, only the latest release receives fixes.

## What counts as a security issue

- Any way to cause undefined behavior (use-after-free, data race, out-of-bounds
  access...) using only safe oxidpdk code. In Rust these are called soundness
  bugs, and they are treated as security issues.
- Any memory-safety bug in the C shim of `oxidpdk-sys`.

Bugs in DPDK itself should be reported to the DPDK project.

## How to report

Please **do not open a public issue**. Use GitHub's private reporting instead:
go to the **Security** tab of the repository and click
**Report a vulnerability**.

Include, if you can:

- the oxidpdk commit or version, and the DPDK version
- a minimal program that triggers the problem
- what you expected and what happened

You will get an answer within 7 days. Once a fix is ready, the issue will be
disclosed publicly together with the fix.
