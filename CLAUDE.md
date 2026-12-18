# GoL Rust

GPU-accelerated Conway's Game of Life and SmoothLife. Both the simulation and the drawing run on the GPU with `wgpu`; the CPU only handles the window, keyboard input, timing and seeding.
Repository files such as the CI workflows come from [template-rust](https://github.com/javidahmed64592/template-rust). This project has its own copies, so copy changes across by hand.

## Layout

- `src/main.rs` - The window (`winit`), keyboard controls and tick timing
- `src/config.rs` - Loads and checks `gol.toml`, with a default for every setting
- `src/gpu_context.rs` - `GpuContext`: the GPU device, queue and window surface
- `src/gpu_sim.rs` - `GpuSim`: both cell buffers, the `Params` uniform and the compute pipeline
- `src/gpu_renderer.rs` - `GpuRenderer`: draws the cells into an offscreen texture, then blurs or copies it to the window
- `src/grid.rs`, `src/patterns.rs` - The starting cells, made on the CPU and uploaded once
- `src/shaders/` - `sim.wgsl` (Game of Life and SmoothLife), `render.wgsl` (colouring) and `blur.wgsl`
- `src/render.rs` - Old CPU renderer, not compiled
- `gol.toml` - The settings
- `docs/maintenance_guide.md` - Development guide, included in the published documentation

## Rules That Are Easy to Break

- **Structs shared with shaders must match byte for byte.** `Params` (64 bytes) is declared in `gpu_sim.rs`, `sim.wgsl` and `render.wgsl`, and `VisualParams` and `BlurParams` in `gpu_renderer.rs` and `render.wgsl` or `blur.wgsl`. Change them together, and keep the padding.
- **Each cell is a `vec4<f32>`:** energy, age, hue, and one unused value. The buffer sizes in `gpu_sim.rs` assume four floats.
- **The cell buffers take turns.** Each tick reads one and writes the other, then swaps. The renderer always reads the one written last.
- **Cells are only uploaded when seeding.** After that the state stays on the GPU; nothing reads it back.
- **Ticks don't follow frames.** The window redraws every frame, and `GpuSim::step` only runs when a tick is due.
- **Shaders are compiled into the binary** with `include_wgsl!`, from paths relative to the `.rs` file that includes them.
- **`.github/workflows/release.yml` is generated.** Change `dist-workspace.toml` and run `dist generate` instead of editing it. CI fails if they don't match.
- **The IDs in `Cargo.toml` and `wix/main.wxs` must match,** and every project needs its own. Windows treats applications with the same IDs as one application.
- **Pushing a version tag publishes a release.** Merging doesn't.

## Commands

```sh
cargo run --release                          # Open the window
RUST_LOG=wgpu=warn cargo run                 # Show wgpu's validation messages
cargo test                                   # Run tests
cargo clippy --all-targets -- -D warnings    # Linting
cargo fmt                                    # Formatting
cargo deny check                             # Check dependencies
cargo doc --no-deps --open                   # Build and open the documentation
dist generate --check                        # Check that the release workflow is up to date
```

## Conventions

- Doc comments on everything, including modules and tests. `missing_docs` is a warning, and CI treats warnings as errors.
- The version must match in `Cargo.toml` and `Cargo.lock`.
