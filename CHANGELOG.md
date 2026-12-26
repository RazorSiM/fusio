# Changelog

## [0.5.0](https://github.com/RazorSiM/fusio/compare/v0.4.0...v0.5.0) (2026-12-26)


### Features

* choose the camera of a keyboard ([75b8a9b](https://github.com/RazorSiM/fusio/commit/75b8a9b351d34fb3045f166e57554d6c58d0b066))

## [0.4.0](https://github.com/RazorSiM/fusio/compare/v0.3.0...v0.4.0) (2026-12-24)


### ⚠ BREAKING CHANGES

* A layout file without `case` now has a body in previews, exports and renders. `"case": false` is as before. `"case": "hhkb-7u"` is still read, and means a body round the layout's own keys. The problem `seats-off-case` is gone. In the Rust library, `layout::hhkb::{Case, Design, Plan}` are now `layout::body::{Body, Design, Plan}`, `Layout::body` and `Layout::plan` replace `ExampleBoard::{case, plan, colour}`, and `case` in `LayoutFile` and `Layout` has types of its own.
* `Footprint::overlaps` and `each_overlap` in the library take a `Spare`, which says how much of its place a cap can do without. `Spare::ON_SHEET` is what they went by before.

### Features

* add Alice boards, and bodies round turned keys ([a7e465c](https://github.com/RazorSiM/fusio/commit/a7e465c2bcfe89765023470e000ffd8c3e8f1fc1))
* add example boards for every common shape ([d993bb7](https://github.com/RazorSiM/fusio/commit/d993bb721a0ef4a4963eec271af1144d5773903d))
* give each half of a split keyboard a case of its own ([2ec9a85](https://github.com/RazorSiM/fusio/commit/2ec9a85c5d30dc6e262747052aa711c7fc857f4e))
* give every keyboard a body made round its keys ([f071511](https://github.com/RazorSiM/fusio/commit/f071511e53c2da7a66ed0001c14e10c134710967))
* import keyboards from QMK by name ([c1f0385](https://github.com/RazorSiM/fusio/commit/c1f03857a77a0d1324ea4f1b35104e4fc2f827a2))
* let the starter kit 65 fit the 75 and more 65% boards ([9cb2224](https://github.com/RazorSiM/fusio/commit/9cb22247e6650b65d922da623b80712ea723a0b1))
* say which of QMK's keyboards the kits fit ([a6b5f35](https://github.com/RazorSiM/fusio/commit/a6b5f3566863e0c5db64f516d75382489290a936))

### Bug Fixes

* correct the last findings of the review ([8fb3b88](https://github.com/RazorSiM/fusio/commit/8fb3b88f67d532a40c869a52569972f044a85342))
* correct what the review of the boards found ([3da9633](https://github.com/RazorSiM/fusio/commit/3da9633a150721a57818b1a9c66deac141c8fb8e))
* correct what the review found on the Alices and the splits ([1db6958](https://github.com/RazorSiM/fusio/commit/1db695826f94aa88524ed014371319d8a734b668))
* let AltGr go on the right Alt of an imported board ([c8ee261](https://github.com/RazorSiM/fusio/commit/c8ee2613ba0a63b60af7bf21bbf8252d7c1526fb))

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
