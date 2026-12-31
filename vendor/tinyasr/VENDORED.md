# TinyASR in Bolo

Source: https://github.com/dkaraush/tinyasr
Commit: `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`
License: Apache-2.0, see [LICENSE](LICENSE)

The source is copied because the package on crates.io is an older release under GPL-3.0, and the
upstream Git repository contains about 2 GB of model files.

Changes from upstream:

- `src/kernels.rs`: `x86()` stops at AVX2 unless the new `avx512` feature is on. This keeps the
  AVX-512 kernels out of the app. Results are the same at every level.
- `Cargo.toml`: reduced to what Bolo needs.
- `include/`, `web/` and `README.md` are left out.

To update, copy `src/` and `LICENSE` from a newer commit, apply the change above, and set the commit.
Then check that the models pinned in `src/models.rs` still load.
