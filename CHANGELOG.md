# Changelog

## [0.13.0](https://github.com/RazorSiM/fusio/compare/v0.12.0...v0.13.0) (2027-01-02)


### ⚠ BREAKING CHANGES

* Removed `fusio qmk`, `fusio import qmk`, and `fusio coverage --qmk` (and the `fusio_core::qmk` / `fusio_studio::catalogue` APIs). Use offline `fusio coverage --all` against the curated built-in catalog, or bring custom boards via `layout.json` / `fusio import kle`.

### Features

* replace QMK/Vial scraping with curated 64-board catalog and layout-driven kit builder ([#49](https://github.com/RazorSiM/fusio/issues/49)) ([67ab12c](https://github.com/RazorSiM/fusio/commit/67ab12c855ddfd9b05ca9836b13c9b2a27ec968f))

## [0.12.0](https://github.com/RazorSiM/fusio/compare/v0.11.1...v0.12.0) (2027-01-01)


### Features

* add composable ISO and international kit support ([#46](https://github.com/RazorSiM/fusio/issues/46)) ([14d08d9](https://github.com/RazorSiM/fusio/commit/14d08d98cf6f83e1fb345083c69dab5710509a3b))

## [0.11.1](https://github.com/RazorSiM/fusio/compare/v0.11.0...v0.11.1) (2027-01-01)


### Bug Fixes

* **ui:** keep focus and widen hit target in searchable key picker ([660024a](https://github.com/RazorSiM/fusio/commit/660024a3d9435a36ac776911f6890e246fd9fcd0))

## [0.11.0](https://github.com/RazorSiM/fusio/compare/v0.10.1...v0.11.0) (2027-01-01)


### ⚠ BREAKING CHANGES

* in the JSON of `fusio coverage --layout` and `fusio preview`, `covered` in `totals` is now `as_designed` and `could_fit`, and the status `covered` of a seat is `as-designed` or `could-fit`. The exit code of `fusio coverage --layout` is also 2 if a key only has a cap of a wrong row. In the JSON of `fusio coverage --qmk`, `covered` is now `as_designed` and `could_fit` in `totals` and `families`, `status` for a keyboard, and `fitting` in a step of the `advice`, and the `wrong_row` of a keyboard is a list of caps. In the Rust library, `SeatStatus::Covered` is `AsDesigned` or `CouldFit`, the fields called `covered` are gone, and `Worn` has the new field `fit`.

### Features

* name the caps that would make QMK's keyboards as designed ([a2428c2](https://github.com/RazorSiM/fusio/commit/a2428c2f1c48930b69ccfe2248468e26bad055c8))
* say which caps could fit a keyboard, and which it was designed with ([#39](https://github.com/RazorSiM/fusio/issues/39)) ([a2428c2](https://github.com/RazorSiM/fusio/commit/a2428c2f1c48930b69ccfe2248468e26bad055c8))
* show in Fusio Studio which caps could fit a keyboard ([a2428c2](https://github.com/RazorSiM/fusio/commit/a2428c2f1c48930b69ccfe2248468e26bad055c8))
* **studio:** direct manipulation, board-first kitting, and deep UX overhaul ([#41](https://github.com/RazorSiM/fusio/issues/41)) ([653a4cb](https://github.com/RazorSiM/fusio/commit/653a4cba23d8d1a93d272699545fae3f2276bd80))

## [0.10.1](https://github.com/RazorSiM/fusio/compare/v0.10.0...v0.10.1) (2026-12-30)


### Bug Fixes

* give the 2.25u Enter its legend in every layout of a QMK board ([2467ae2](https://github.com/RazorSiM/fusio/commit/2467ae207ae77ea5ad55e98c994c56c5472c4d2c))
* give the keys of ISO layouts from QMK their own legends ([2467ae2](https://github.com/RazorSiM/fusio/commit/2467ae207ae77ea5ad55e98c994c56c5472c4d2c))
* keep a project whole when a key gets a legend without an icon ([#37](https://github.com/RazorSiM/fusio/issues/37)) ([2467ae2](https://github.com/RazorSiM/fusio/commit/2467ae207ae77ea5ad55e98c994c56c5472c4d2c))
* keep the switches of a new keyset in sight in a narrow window ([2467ae2](https://github.com/RazorSiM/fusio/commit/2467ae207ae77ea5ad55e98c994c56c5472c4d2c))

## [0.10.0](https://github.com/RazorSiM/fusio/compare/v0.9.2...v0.10.0) (2026-12-30)


### ⚠ BREAKING CHANGES

* in `manifest.json`, `materials.metallic_abs` has the new parts `sheen`, `folds`, `swirls` and `flow_lines` and no longer `marbling` and `weld_lines`, and the fields of `flakes` are others. Metallic caps have `flow_marks`. In the Rust library, `MetallicAbs`, `Flakes` and `CapInstance` change with them.
* in the Rust library, `MeshFormat::encode`, `mesh::export::glb` and `mesh::export::gltf::cap_material` also take the profile of the cap.

### Features

* give SA caps a plastic of their own ([#34](https://github.com/RazorSiM/fusio/issues/34)) ([15ecd23](https://github.com/RazorSiM/fusio/commit/15ecd23921298cd23dce3721c08a3bc7b700c06f))
* make metallic plastic look like the real one ([#36](https://github.com/RazorSiM/fusio/issues/36)) ([26cea18](https://github.com/RazorSiM/fusio/commit/26cea189af4d2cb6031a14c4efe994b1c14e6fc5))

## [0.9.2](https://github.com/RazorSiM/fusio/compare/v0.9.1...v0.9.2) (2026-12-30)


### Bug Fixes

* give a form only to keys that can have one ([#30](https://github.com/RazorSiM/fusio/issues/30)) ([f24ea76](https://github.com/RazorSiM/fusio/commit/f24ea766a5fbd1054aa3b86479bbdf4df96734c3))
* give every layout of a QMK board its Enter and its Backspace ([#29](https://github.com/RazorSiM/fusio/issues/29)) ([5d382ff](https://github.com/RazorSiM/fusio/commit/5d382ff1c166822b4097099cf815d79557be19e5))
* give the kits of a new keyset room for their words ([#31](https://github.com/RazorSiM/fusio/issues/31)) ([8438aff](https://github.com/RazorSiM/fusio/commit/8438aff9895a401ae55341d55dbab7a980778215))
* import Lower and Raise from QMK as legends of their own ([#28](https://github.com/RazorSiM/fusio/issues/28)) ([6c876f8](https://github.com/RazorSiM/fusio/commit/6c876f85078d0a6ea2bd345e97983d1dcf7796d9))
* measure no colours where a round dish is steep ([#32](https://github.com/RazorSiM/fusio/issues/32)) ([d8eaeed](https://github.com/RazorSiM/fusio/commit/d8eaeed434edfcb0d153f09010d0fc2aecbaaec8))

## [0.9.1](https://github.com/RazorSiM/fusio/compare/v0.9.0...v0.9.1) (2026-12-30)


### Bug Fixes

* raise the version of Fusio Studio with every release ([6d2e829](https://github.com/RazorSiM/fusio/commit/6d2e829c526ec018cdaa153354ff82fb9921895e))

## [0.9.0](https://github.com/RazorSiM/fusio/compare/v0.8.0...v0.9.0) (2026-12-30)


### ⚠ BREAKING CHANGES

* in the Rust library, `PaletteColour` has a new field and is no longer `Copy`, `PlacedLayout`, `Backend` and `ColourCheck` have new fields, and the camera of a placement is a `KeyboardCameras`.

### Features

* add Fusio Studio, a window on a keyset project ([#25](https://github.com/RazorSiM/fusio/issues/25)) ([64cce15](https://github.com/RazorSiM/fusio/commit/64cce157ed8833aee2e64305a09aeb2f8c95cc52))
* load unfinished projects, draw previews as pixels, and stop ([64cce15](https://github.com/RazorSiM/fusio/commit/64cce157ed8833aee2e64305a09aeb2f8c95cc52))
* name the physical swatch of a palette colour ([64cce15](https://github.com/RazorSiM/fusio/commit/64cce157ed8833aee2e64305a09aeb2f8c95cc52))
* take a keyboard from several cameras ([64cce15](https://github.com/RazorSiM/fusio/commit/64cce157ed8833aee2e64305a09aeb2f8c95cc52))


### Bug Fixes

* set Cyrillic and Greek in the font that `fonts.scripts` gives them ([64cce15](https://github.com/RazorSiM/fusio/commit/64cce157ed8833aee2e64305a09aeb2f8c95cc52))

## [0.8.0](https://github.com/RazorSiM/fusio/compare/v0.7.0...v0.8.0) (2026-12-28)


### ⚠ BREAKING CHANGES

* in the Rust library, standard legends, homing, kit presets, project templates and layouts now take a profile, and `Profile`, `Keyset` and `KeysetFile` have new fields.
* a layout with R5 in front of the lower letters wants R4 caps there, unless the keyset has `"bottom_row": "R5"`.

### Features

* add the SA profile ([#23](https://github.com/RazorSiM/fusio/issues/23)) ([4ce2680](https://github.com/RazorSiM/fusio/commit/4ce2680897877e0c37eb2eb1143ef9681bac5a7c))
* bundle Fusio Gorton, a variable font for spherical keycaps ([4ce2680](https://github.com/RazorSiM/fusio/commit/4ce2680897877e0c37eb2eb1143ef9681bac5a7c))
* let a keyset choose the row of its bottom row ([4ce2680](https://github.com/RazorSiM/fusio/commit/4ce2680897877e0c37eb2eb1143ef9681bac5a7c))


### Bug Fixes

* keep Japanese and Korean words on L-shaped Cherry Enters ([4ce2680](https://github.com/RazorSiM/fusio/commit/4ce2680897877e0c37eb2eb1143ef9681bac5a7c))
* leave the homing of F, J and Num 5 in imported layouts to the kit ([4ce2680](https://github.com/RazorSiM/fusio/commit/4ce2680897877e0c37eb2eb1143ef9681bac5a7c))

## [0.7.0](https://github.com/RazorSiM/fusio/compare/v0.6.0...v0.7.0) (2026-12-28)


### Features

* compare the colourways of a keyset in one picture ([20b1be1](https://github.com/RazorSiM/fusio/commit/20b1be1fa6708c2499e3fa0d579aa54e5ea27121))


### Bug Fixes

* keep an @ in the name of a seat that has no cap ([98e9e82](https://github.com/RazorSiM/fusio/commit/98e9e82153d4781d50a2244bc84993c5e6dfe5ba))
* let the backdrop of a preview reach its last pixels ([e7ad345](https://github.com/RazorSiM/fusio/commit/e7ad34549274f244fdd7bf61e68fb83e1e29c7a6))

## [0.6.0](https://github.com/RazorSiM/fusio/compare/v0.5.0...v0.6.0) (2026-12-27)


### ⚠ BREAKING CHANGES

* `blender::Backend` in the Rust library has `renderer` instead of `cpu`:
* In the library, `manifest::Export::new`, `manifest::fingerprint` and `layout::scene::add_caps` take an `Underside`, and `blender::Backend` has one. `Underside::Closed` is what there was before.

### Features

* add OctaneRender backend for Blender ([7c09474](https://github.com/RazorSiM/fusio/commit/7c09474bdafdecc31aee73dac3e14c736f0c945c))
* give caps an underside for who turns them over ([41fc95a](https://github.com/RazorSiM/fusio/commit/41fc95a094c960a20a385cc2ac0a3109942b86e7))
* render with OctaneRender by fusio blender --octane ([313f6a5](https://github.com/RazorSiM/fusio/commit/313f6a5859abca77975a03c31e483e9c35167860))


### Bug Fixes

* align OctaneRender backend with Cycles parity and shared helpers ([a421bab](https://github.com/RazorSiM/fusio/commit/a421bab8ba6707e0fd9d5b214f429e065a59e296))
* keep Octane's atlas in its folder, and leave nothing behind when its server hangs ([808f364](https://github.com/RazorSiM/fusio/commit/808f364a9e01d763f64ac8c35ef55bbd2427b76a))
* keep the stems of wide stepped caps inside them ([c008583](https://github.com/RazorSiM/fusio/commit/c0085832e619d33237c30ba552d879f9295fae18))
* run Blender's scripts outside of projects, and make Octane render whole keysets ([8506b76](https://github.com/RazorSiM/fusio/commit/8506b76dc110d55cfae71188bdbd6806b3b1d5e1))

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
