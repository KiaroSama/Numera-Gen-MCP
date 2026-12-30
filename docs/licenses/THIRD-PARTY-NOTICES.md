# Third-Party Frontend Notices (`native/studio/web/`)

The embedded Studio web bundle (`native/studio/web_bundle.zip`) compiles the following open-source
packages into static browser assets shipped inside `Numera-Gen`:

- **next** (`16.5.3`) — MIT License, Copyright (c) Vercel, Inc.
- **react** (`19.3.1`) — MIT License, Copyright (c) Meta Platforms, Inc. and affiliates.
- **react-dom** (`19.3.1`) — MIT License, Copyright (c) Meta Platforms, Inc. and affiliates.
- **tailwindcss** (`4.3.5`) — MIT License, Copyright (c) Tailwind Labs, Inc.
- **three** (`0.188.0`) — MIT License, Copyright (c) three.js authors.
- **lucide-react** (`1.96.0`) — ISC License, Copyright (c) Lucide Contributors.

Build-time development tools (not bundled into runtime binaries):

- **oxlint** (`1.99.0`), **oxfmt** (`0.84.0`) — MIT License, Copyright (c) Oxc Contributors.
- **@cloudflare/oxlint-config** (`0.4.0`) — Apache-2.0 / MIT License.
- **typescript** (`^5.9.3`) — Apache-2.0 License, Copyright (c) Microsoft Corporation.
- **@playwright/test**, **playwright**, **playwright-core** (`1.66.1`) — Apache-2.0 License,
  Copyright (c) Microsoft Corporation. Browser tests only; neither the test runner nor its downloaded
  browsers are included in the Studio runtime bundle.

## Provider preview transport

The Rust provider preview path also uses these locked dependencies:

- **tokio-tungstenite** (`0.28.0`) — MIT License, from
  <https://github.com/snapview/tokio-tungstenite>.
- **tungstenite** (`0.28.0`) — MIT OR Apache-2.0, from
  <https://github.com/snapview/tungstenite-rs>.
- **futures-util** (`0.3.34`) — MIT OR Apache-2.0, from
  <https://github.com/rust-lang/futures-rs>.

Their package license declarations and registry archive checksums were inspected while preparing
the preview changes. The native qualification `licenses` task collects their license files and all
transitive runtime dependency notices into the distribution. `Cargo.lock` is authoritative for
those versions; the HTTP upgrade continues to use the application's existing reqwest transport.

The waiting effects and media lifecycle components are original GPL-3.0-or-later application code
using the already listed Three.js APIs. No proprietary UI reference components or remote executable
assets are copied into this bundle. The reference-project list in the generation specification is
design and protocol research, not an assertion of source-code inclusion.

Font notices live under `docs/licenses/fonts/`. First-party Numera Gen code remains
`GPL-3.0-or-later`.
