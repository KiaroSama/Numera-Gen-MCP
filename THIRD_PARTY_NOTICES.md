# Third-party notices

Current first-party Numera code is GPL-3.0-or-later: GNU GPL version 3 or, at the recipient's
option, any later version. The complete GPLv3 text remains in LICENSE. This grant does not change
third-party licenses or immutable historical distributions. No reference implementation source copied.

## Native distribution

The published 0.2.0 archives include their verified resolved license inventory; see
[the exact release evidence](docs/releases/0.2.0.md). Version 0.3.0 is a separate distribution.
The prior `a4b4600` source passed qualification and six-target signing; its results do not qualify
later license/metadata revisions. Every final Release must identify its own exact qualified source
and original signed artifacts. Current manifests select RMCP3.10.0, rusqlite0.43.0, jiff 1.0.1 (MIT OR Unlicense), UUID1.29.2, flate2 1.1.11 and
ZIP9.6.1. Preparation alone is neither runtime nor license qualification. Every ready archive must
include the actual resolved dependency licenses/notices and bundled SQLite/codec notices; this document
is not a substitute. RMCP, Tokio, reqwest, rusqlite, serde/serde_json, ICU4X, image, Base64, ring, jiff,
hyper, ryu-js, uuid, url, regex, subtle, thiserror, percent-encoding and tokio-util (`chrono` dev-only)
regex, UUID, URL, ring and the tooling archive crates retain their upstream licenses.
The authoritative JSON implementation uses no embedded JavaScript runtime. Removed validation/parser
helpers are not native runtime dependencies; the actual archive license inventory follows the resolved
lockfile, not a historical list.
The published `alloc-stdlib 0.3.0` crate omits its BSD-3-Clause notice. The distribution preserves
[the original upstream notice](docs/licenses/alloc-stdlib-0.3.0/LICENSE) from the archive's exact
source revision. [Supplement provenance](docs/licenses/supplements.json) pins the crate checksum,
source revision and notice hash; an unknown missing notice or mismatched supplement fails packaging.
The published `maud 0.28.0` and `maud_macros 0.28.0` crates also omit their repository-root MIT and
Apache-2.0 license files. Both verbatim upstream notices from revision
`d814806e913e9d20cd1c1ac50105f61e1b979a71` are preserved in
[maud-0.28.0/LICENSE](docs/licenses/maud-0.28.0/LICENSE) and
[maud_macros-0.28.0/LICENSE](docs/licenses/maud_macros-0.28.0/LICENSE) with pinned crate checksums
and hashes in [supplements.json](docs/licenses/supplements.json).
The published `rmcp 3.5.1` crate also omits its repository-root license. Its
[complete original notice](docs/licenses/rmcp-3.5.1/LICENSE), including Apache-2.0/MIT transition
terms and the documentation attribution statement, is preserved verbatim from the archive's source
revision. The package's declared license and the original notice are recorded separately, not
collapsed into a generic Apache text. The inspected published `rmcp 3.10.0` crate is 691461 bytes
with SHA-256 `b5949e504d5ab9944a168259afc0c39ac0230627b6ec5367ace194c59bcbe163`, matching
its registry checksum and the prepared lockfile. Its packaged `LICENSE` is 12227 bytes with SHA-256
`0382b0057770ca05e9c350a50aa3b1c1fea84da0bc81d723bf00b9aa841be58a`; it retains the Apache-2.0
transition, MIT contributions and CC BY 4.0 documentation attribution. Preserve that complete text,
not just the declared Apache-2.0 label. The crate records source revision
`53e64a93c8e32d8f7699af587b9e28566929940c`, path `crates/rmcp`, and contains no separate `NOTICE`.
This byte inspection is not an executed license-collection result. The `3.5.1` supplement remains
historical evidence, not a replacement for the current crate's own license.
The source-side Google dimension table is documented under CC BY 4.0 attribution in the source and
references. Image/model/asset rights remain separate from the software license.

## Native identity test dependency

Windows hosted identity contracts qualify FireDaemon OpenSSL3.5.9 from its fixed upstream archive,
then select only the exact x64 or ARM64 `libcrypto-3` DLL by size, SHA-256 and PE architecture.
OpenSSL is Apache-2.0; retain the upstream distribution's applicable license/notice terms if those
bytes are distributed. This hosted test dependency is not a bundled MCP runtime dependency, a
publisher credential or a local installation. Current source adds no crypto implementation crate and
copies no upstream implementation. Original package: [FireDaemon OpenSSL](https://github.com/firedaemon/openssl).
The priora4b4600 qualification and signing runs passed the applicable hosted Windows identity and
disposable-key checks on both architectures. Final artifacts still require their own exact-source
proof; no test DLL or disposable test key is a publisher credential or a runtime dependency.

## Historical Node implementation / hosted source oracle

The pinned source oracle uses these existing dependency packages only in CI. Their notices remain
required while those packages are distributed; they are not user prerequisites for a native binary.
Runtime dependencies retain their licenses/notices in distributed npm dependency packages:

| Dependency                   | Locked version | License/source                                                            |
| ---------------------------- | -------------- | ------------------------------------------------------------------------- |
| @modelcontextprotocol/server | 2.3.1          | Apache-2.0, modelcontextprotocol/typescript-sdk                           |
| zod                          | 4.6.5          | MIT, colinhacks/zod                                                       |
| sharp                        | 0.35.5         | Apache-2.0, lovell/sharp; bundled libvips and codecs retain their notices |
| undici                       | 8.11.2         | MIT, nodejs/undici                                                        |

Build/test dependencies include TypeScript7.0.2 native compiler and the official
@typescript/typescript6 6.0.2 compatibility package exposing TypeScript6.0.3 API (Apache-2.0),
Vitest/coverage-v8 5.0.3 MIT,
MCP client2.3.1 Apache-2.0, ESLint10.12.0 MIT, typescript-eslint8.71.1 MIT, Prettier3.9.9 MIT.
package-lock.json records resolved versions/integrity. Preserve upstream package license files and
bundled native notices when distributing. Code license does not establish rights to generated images,
input photographs, models/checkpoints or the owner's logo; provider/asset terms remain separate.

## OmniRoute

Numera Gen ports the fal endpoint and proxy family functions from
[OmniRoute at d0bc2234](https://github.com/cheaper-inference/OmniRoute/tree/d0bc223426f631a2e3bf7e22389a2d4155cae736).
The original files are `open-sse/config/falEndpoint.ts` and `open-sse/utils/proxyFamily.ts`.
The following notice covers those functions.

MIT License

Copyright (c) 2026 Cheaper Inference - Created by Diego Souza https://github.com/diegosouzapw

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
