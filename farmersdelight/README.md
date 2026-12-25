# Farmer's Delight for Horizon

Farmer's Delight: stove, cooking pot, skillet, cutting board, crops, rich soil and 170 foods.

A port of [Farmer's Delight](https://github.com/MehVahdJukaar/FarmersDelight) 1.20.1-2.4.1+refabricated by vectorwing, MehVahdJukaar, MerchantPug to [Horizon](https://github.com/horizon-rust/horizon) 26.4.1, under the original's licence (MIT, in `LICENSE`; see `NOTICE`).

This folder is the package source: one native mod with its content (`horizon-mod.toml`, `src/`, `data/`, `assets/`). The rules are written on Horizon's mod API only (no game module, no mixins). Release [`farmersdelight-v0.5.5`](https://github.com/lavoide/horizon-ports/releases/tag/farmersdelight-v0.5.5) holds `farmersdelight.hmod`, built from this folder with Horizon's exact-build SDK `ee172b7b26ebc080a62d0914363e5e3c4de68c84` (Horizon Mixins `4b21053b491513f3991272cca1898e39889de06c`).

Build: `cargo horizon-mod build` (cargo-horizon-mod at c666da0 or later), or `horizon-launcher native-build <folder>` against Nightly ee172b7.

Earlier versions (0.3.1 native + 2.4.1-horizon.3 content, two packages on Horizon `fdc87ae`) are in this folder's history.
