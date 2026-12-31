# Contributing

The native target uses Rust1.101.0 stable/edition2024, a committed Cargo.lock, and
responsibility-based modules below800 lines. Adapters stay pure; tools remain
provider-agnostic. Update related fixtures/docs with behavior changes. Never add paid POST retries,
provider fallback, prompt rewrites, hidden public uploads or unbounded queues/polling.

Studio is a Next.js App Router application with React and strict TypeScript in
`native/studio/web`. Preserve that frontend and the existing Rust authority for jobs, credentials
and provider submission. Pure Rust, a single executable and a Node-free runtime are not architectural
requirements. The current static export remains supported; change deployment only for a concrete
need. Frontend build, test and browser automation scripts may use TypeScript and the pinned Node
toolchain. Run the frontend format, type, lint, unit, export parity and browser checks locally and
in Studio Client CI. Native qualification also exercises the built Rust server under its production
CSP through the separate `test:e2e:native` browser suite.

Rust compilation/builds/tests for this migration run only in hosted CI. The pipeline runs strict
rustfmt/Clippy, native public-boundary fixtures, pinned-source oracles, binary packaging and a separate
nightly coverage job. Production binaries remain stable; >=85% executable regions and >=80% branches
are mandatory and cannot be bypassed by exclusions/skips. Source-only checks are not runtime evidence.

All generated toolchain/dependency/test/cache/temp/target artifacts stay in the owning project/workspace.
Keep tiny deterministic real-source fixtures, bounded network/child lifetimes, two workers and finally
cleanup. No real keys/private files in tracked fixtures. Original returned image bytes/hash/metadata
must be inspected; a mocked success does not prove a wire contract or host GUI behavior.

Published 0.2.0 already uses a native Rust runtime. The 0.3.0 workspace replaces all 51 original
Python/JavaScript/PowerShell tooling files with Rust. Historical source and independently generated
oracle bytes remain immutable data with their original hashes, scenario maps and test categories.
First-party native release tooling is Rust; frontend TypeScript tooling, native third-party libraries
and fixed OS tools remain allowed. Dispatch `CI` with `operation=qualify` on the candidate branch to run all suites and
build release binaries for all six native targets. Confirm the run and checks refer to the tested
commit. Signing remains a separate protected manual operation on `main` using the qualified binaries.
Later edits still require exact-source hosted qualification. Preserve private config,
outputs, receipts/journals, snapshots and history. Local old-runtime cleanup waits owner host cutover
and verified native reconnection. Registration updates only an explicitly selected host entry with
backups; no automatic host settings mutation or runtime/model installation.

Contribute first-party changes under GPL-3.0-or-later: GNU GPL version 3 or, at the recipient's
option, any later version. Preserve the complete GPLv3 text and dependency/reference licenses/notices;
the first-party grant does not relicense third-party code or historical distributions.
Publication and Release require owner authorization and exact final hosted verification; an uncompiled
migration candidate is not a ready Release.
