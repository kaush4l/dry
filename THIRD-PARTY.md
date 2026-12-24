# What dry carries that others wrote

The parts of the app that are not dry's own, under which licence each is, and where its exact source
is. dry itself has no licence yet: that is its owner's to choose, and this file does not say one.

Read on 2026-12-22 from the files in `unkernel/vendor/`, from the package list inside the Alpine
image (`/lib/apk/db/installed`, read in the running machine), and from the crates' own manifests.
What could not be established is listed at the end.

## The Linux machine

An instance's commands run in a Linux kernel compiled to WebAssembly. A browser fetches these files
when a machine is first started; the Mac app has them inside it.

### The kernel: `unkernel/vendor/unkernel/dist/unkernel.wasm`

The npm package [unkernel](https://www.npmjs.com/package/unkernel) 0.3.0-261130-3ef745b, by Pooya
Parsa. Its version names the commit it was built from:
[3ef745b](https://github.com/pithings/unkernel/tree/3ef745b6d1bbe3c0af1f96cb0ed5591bf7ea2d56).

| Part | Licence | Source |
|---|---|---|
| Linux 7.3.4, with unkernel's patches | GPL-2.0 | [kernel.org, commit 7595a62d45ee](https://git.kernel.org/pub/scm/linux/kernel/git/stable/linux.git/commit/?id=7595a62d45ee1a2297eafa5f2ef5d0a45142d84d), then [the patches, in the order of `series`](https://github.com/pithings/unkernel/tree/3ef745b6d1bbe3c0af1f96cb0ed5591bf7ea2d56/kernel/patches/linux); [how it is built](https://github.com/pithings/unkernel/blob/3ef745b6d1bbe3c0af1f96cb0ed5591bf7ea2d56/kernel/build.sh) |
| BusyBox 1.37.0 (Alpine's `busybox-static` 1.37.0-r31), in the first disk the kernel starts from | GPL-2.0 | [the pinned package](https://github.com/pithings/unkernel/blob/3ef745b6d1bbe3c0af1f96cb0ed5591bf7ea2d56/guest/base/pins.sh); [Alpine's recipe and patches](https://gitlab.alpinelinux.org/alpine/aports/-/tree/c3ef5d10e6ef6528852c51f0564963e2f8c1be19/main/busybox); [busybox.net](https://busybox.net/downloads/busybox-1.37.0.tar.bz2) |
| unkernel's own programs in it | GPL-2.0-or-later | [the same commit](https://github.com/pithings/unkernel/tree/3ef745b6d1bbe3c0af1f96cb0ed5591bf7ea2d56) |
| unkernel's JavaScript (`dist/web.mjs`, `dist/_chunks/`) | MIT | the same commit |

The texts: `unkernel/vendor/unkernel/LICENSE` (GPL-2.0), `LICENSE-MIT`, and unkernel's own list of
what it carries, `unkernel/vendor/unkernel/THIRD-PARTY.md`. All three are published with the web app,
in `unkernel/vendor/unkernel/`.

Three more files of the package are in this repository and are not sent to a browser
(`scripts/kernel-web.sh` leaves them out): `virgl.mjs` and `virgl.wasm` (virglrenderer; as a whole
GPL-2.0-or-later), and `kwvk-naga.wasm` (GPL-2.0-or-later, with naga and other Rust crates). Their
parts and notices are in the same `THIRD-PARTY.md`.

### The system it starts: `unkernel/vendor/alpine.erofs`

Alpine Linux 3.24.4 for aarch64, with a few files of unkernel's own (GPL-2.0-or-later;
[how it is made](https://github.com/pithings/unkernel/tree/3ef745b6d1bbe3c0af1f96cb0ed5591bf7ea2d56/guest/distro/alpine)). Each link is Alpine's recipe
at the commit the package says it was built from: it names the source it downloads, and holds the
patches.

| Package | Version | Licence | Source |
|---|---|---|---|
| alpine-baselayout, alpine-baselayout-data | 3.7.2-r1 | GPL-2.0-only | [main/alpine-baselayout](https://gitlab.alpinelinux.org/alpine/aports/-/tree/60a7585bbab2fa0f762504eb617dbca90216e31f/main/alpine-baselayout) |
| alpine-keys | 2.6-r0 | MIT | [main/alpine-keys](https://gitlab.alpinelinux.org/alpine/aports/-/tree/b9f23becced4d7b3ccc0fa0f28530243ccd314a0/main/alpine-keys) |
| alpine-release | 3.24.4-r0 | MIT | [main/alpine-base](https://gitlab.alpinelinux.org/alpine/aports/-/tree/105b835acd9971b9770fb61f5a1ddcc133c180dc/main/alpine-base) |
| apk-tools, libapk | 3.0.9-r0 | GPL-2.0-only | [main/apk-tools](https://gitlab.alpinelinux.org/alpine/aports/-/tree/13685e8f2cf1c103cbba2fb9efcfcf19f4918df0/main/apk-tools) |
| busybox, busybox-binsh, ssl_client | 1.37.0-r31 | GPL-2.0-only | [main/busybox](https://gitlab.alpinelinux.org/alpine/aports/-/tree/c3ef5d10e6ef6528852c51f0564963e2f8c1be19/main/busybox) |
| ca-certificates-bundle | 20261020-r0 | MPL-2.0 AND MIT | [main/ca-certificates](https://gitlab.alpinelinux.org/alpine/aports/-/tree/e78f5987166c6ffbe23f6472e2e8f040298fe2da/main/ca-certificates) |
| doas | 6.8.2-r8 | ISC | [main/doas](https://gitlab.alpinelinux.org/alpine/aports/-/tree/3a55d7eb7b4b1e865bb0742590c2090e16f25fb9/main/doas) |
| doas-sudo-shim | 0.2.0-r0 | ISC | [main/doas-sudo-shim](https://gitlab.alpinelinux.org/alpine/aports/-/tree/7d542baf1918b3245e8b7283ea2559064136eba8/main/doas-sudo-shim) |
| libcrypto3, libssl3 | 3.5.9-r0 | Apache-2.0 | [main/openssl](https://gitlab.alpinelinux.org/alpine/aports/-/tree/29b9ec24b1b5b39aeef51fa2a044210e2ec5258e/main/openssl) |
| musl | 1.2.6-r3 | MIT | [main/musl](https://gitlab.alpinelinux.org/alpine/aports/-/tree/8f79d39391b46d6dbf1800fb68b8212a21d5ee2e/main/musl) |
| musl-utils | 1.2.6-r3 | MIT AND BSD-2-Clause AND GPL-2.0-or-later | [main/musl](https://gitlab.alpinelinux.org/alpine/aports/-/tree/8f79d39391b46d6dbf1800fb68b8212a21d5ee2e/main/musl) |
| scanelf | 1.3.9-r1 | GPL-2.0-only | [main/pax-utils](https://gitlab.alpinelinux.org/alpine/aports/-/tree/c61801eeacb3ffcd9c2025b09e402153bb93fb39/main/pax-utils) |
| zlib | 1.3.2-r1 | Zlib | [main/zlib](https://gitlab.alpinelinux.org/alpine/aports/-/tree/0afa2da0e8c8051c6f8f64a7a388e5a259904245/main/zlib) |

### Python: `unkernel/vendor/instance-tools.erofs`

Packages of Alpine 3.24 (aarch64), unchanged; `scripts/instance-image.py` has each one's version and
SHA-256, and makes the image. The licence texts are in `unkernel/vendor/instance-tools.LICENSES.txt`,
which is published beside the image. Their recipes are in
[aports, 3.24-stable](https://gitlab.alpinelinux.org/alpine/aports/-/tree/3.24-stable/main).

| Package | Version | Licence |
|---|---|---|
| python3, python3-pycache-pyc0 | 3.14.11-r0 | PSF-2.0 |
| sqlite-libs | 3.54.1-r1 | public domain |
| libffi | 3.8.3-r0 | MIT |
| libexpat | 2.11.0-r0 | MIT |
| libbz2 | 1.0.8-r6 | bzip2-1.0.6 |
| xz-libs | 5.8.5-r0 | 0BSD |
| mpdecimal | 4.0.1-r0 | BSD-2-Clause |
| libncursesw, libpanelw | 6.6_p20260516-r0 | X11 |

## Fonts, inside the app

| Font | Licence | Text |
|---|---|---|
| Amarante, © 2012 Sorkin Type Co | OFL-1.1, "Amarante" is a reserved name | `fonts/amarante/OFL.txt` |
| Inter, © 2016 The Inter Project Authors | OFL-1.1 | `fonts/inter/OFL.txt` |
| JetBrains Mono, © 2020 The JetBrains Mono Project Authors | OFL-1.1 | `fonts/jetbrains-mono/OFL.txt` |
| DejaVu Sans Mono, © Bitstream, Tavmjong Bah | Bitstream Vera and Arev licences; DejaVu's changes are public domain | `fonts/dejavu-sans-mono/LICENSE.txt` |

## Rust crates, inside the app

`Cargo.lock` names each crate and its exact version; each one's source is at
`https://crates.io/crates/NAME/VERSION`. The drawing is done by
[GPUI](https://github.com/zed-industries/gpui) and
[gpui-component](https://github.com/longbridge/gpui-kit), both Apache-2.0. By their own manifests,
the crates in the web app are under MIT, Apache-2.0, BSD (2 and 3 clauses), ISC, Zlib, 0BSD, BSL-1.0,
CC0-1.0, Unlicense or Unicode-3.0, or a choice that includes one of these. One, `self_cell`, offers
Apache-2.0 or GPL-2.0-only: Apache-2.0 is the one taken. None is under a GPL alone.

SQLite, compiled in through `sqlite-wasm-rs` and `libsqlite3-sys` (both MIT), is in the
[public domain](https://sqlite.org/copyright.html).

## Not established

- That the vendored `unkernel.wasm` is, byte for byte, what that commit builds. It was not built
  again, nor compared with the file npm has. Its SHA-256 is
  `a0a4efd7c0d321fab7fb1d287659550586fc7aad0cd41c645fe0e3f090ba12ab`. The kernel says of itself:
  Linux 7.3.4+, built on 2026-11-30.
- Which "GPL-2.0" is meant for unkernel's own programs: `package.json` says `GPL-2.0-only`, its files
  say `GPL-2.0-or-later`.
- That Alpine still has every source its recipes download: the links were not each followed to the end.
- The exact commit of each package in `instance-tools.erofs`: only the release branch is named, and it
  moves on.
- A few Rust crates carry no licence file of their own: `licences.txt` names their licence as their
  manifest states it.

The web app is published with `licences.txt`: this file, the fonts' texts and those of every Rust
crate in it. `scripts/licences.py` makes it from what the build used.
