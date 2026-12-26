# Changes to rust-glass 0.4.0

A copy of [rust-glass](https://github.com/MasterKPG/rust-glass) 0.4.0 from crates.io, without its
readme and tests. `Cargo.toml` of the browser uses it through `[patch.crates-io]`.

All changes are in `src/app.rs`:

- `App::opening` is new. It runs after `App::setup`, while the graphics are still being set up.
- On Windows the graphics are set up in a thread of their own, as that takes about 300 ms with Vulkan.
  The thread of the window handles messages meanwhile.
- `App::window_created` and `App::setup` run before the graphics are there, no longer after.

For a newer version, copy it here and make these changes again. If rust-glass gets something like
`App::opening`, delete this folder and the patch.
