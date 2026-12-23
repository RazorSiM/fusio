# Changelog

## [0.3.0](https://github.com/RazorSiM/fusio/compare/v0.2.0...v0.3.0) (2026-12-23)


### ⚠ BREAKING CHANGES

* In manifest.json, `materials.textured_abs` has `top_roughness`, `wall_roughness` and `grain` instead of `top` and `walls`, and the `bump_scale` of a camera's `grain_filter` is a list of three, one for each size of dome. In the Rust library, `Grain` replaces `TopSurface` and `WallSurface`. Projects need no change.

### Features

* give the plastic the grain and the inner light of the real one ([589159f](https://github.com/RazorSiM/fusio/commit/589159f150c7f7a5fd37a63fa35357495409c6d6))

## [0.2.0](https://github.com/RazorSiM/fusio/compare/v0.1.0...v0.2.0) (2026-12-23)


### Features

* add fusio guide and a skill for AI agents ([fe6a130](https://github.com/RazorSiM/fusio/commit/fe6a130df44edd933629b6fac112922e3f225088))

## 0.1.0 (2026-12-23)


### Features

* first version of Fusio ([5fc375b](https://github.com/RazorSiM/fusio/commit/5fc375bcc05da3a3158e21f84e48a25d2d6fab1d))
