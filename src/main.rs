//! GPU-accelerated Conway's Game of Life and SmoothLife.
//!
//! The simulation and the drawing both run on the GPU with `wgpu`. The CPU only handles
//! the window, keyboard input, timing and seeding. Settings come from `gol.toml`.
//!
//! See the [`maintenance_guide`] for how to set up a development environment.

mod config;
mod gpu_context;
mod gpu_renderer;
mod gpu_sim;
mod grid;
mod patterns;

#[cfg(doc)]
#[doc = include_str!("../docs/maintenance_guide.md")]
mod maintenance_guide {}

use config::Config;
use gpu_context::GpuContext;
use gpu_renderer::{GpuRenderer, VisualParams};
use gpu_sim::{GpuSim, Params};
use grid::Grid;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, KeyEvent, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

fn main() {
    env_logger::init(); // RUST_LOG=wgpu=warn cargo run  for GPU validation messages
    let event_loop = EventLoop::new().expect("failed to create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut App::new()).unwrap();
}

struct App {
    window: Option<Arc<Window>>,
    // Drop order: sim → renderer → context → window (declaration order).
    gpu: Option<(GpuContext, GpuRenderer, GpuSim)>,
    grid: Grid,
    paused: bool,
    last_tick: Instant,
    tick_interval: Duration,
    generation: u64,
    fps: f64,
    last_frame: Instant,
    blur_enabled: bool,
    blur_radius: f32,
    smoothlife_mode: bool,
    cfg: Config,
}

impl App {
    fn new() -> Self {
        let cfg = Config::load();
        let mut grid = Grid::new(cfg.grid.width as usize, cfg.grid.height as usize);
        grid.seed_random(cfg.simulation.initial_density);
        Self {
            window: None,
            gpu: None,
            grid,
            paused: false,
            last_tick: Instant::now(),
            tick_interval: Duration::from_secs_f64(1.0 / cfg.simulation.ticks_per_second),
            generation: 0,
            fps: 0.0,
            last_frame: Instant::now(),
            blur_enabled: cfg.visuals.blur_enabled,
            blur_radius: cfg.visuals.blur_radius,
            smoothlife_mode: cfg.smoothlife.enabled,
            cfg,
        }
    }

    fn reset_to(&mut self, seed: impl FnOnce(&mut Grid)) {
        self.grid.clear();
        seed(&mut self.grid);
        self.generation = 0;
        if let Some((ctx, _, sim)) = &self.gpu {
            sim.upload_cells(&ctx.queue, &self.grid.cells);
        }
    }

    fn step_once(&mut self) {
        if !self.paused {
            return;
        }
        if let Some((ctx, _, sim)) = &mut self.gpu {
            sim.step(&ctx.device, &ctx.queue);
            self.generation += 1;
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let win_w = self.cfg.window.width;
        let win_h = self.cfg.window.height;
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Conway's Game of Life")
                        .with_inner_size(LogicalSize::new(win_w, win_h))
                        .with_resizable(false),
                )
                .expect("window creation failed"),
        );
        let ctx = pollster::block_on(GpuContext::new(Arc::clone(&window), win_w, win_h));
        let renderer = GpuRenderer::new(
            &ctx,
            VisualParams {
                bg_r: self.cfg.visuals.background_color[0],
                bg_g: self.cfg.visuals.background_color[1],
                bg_b: self.cfg.visuals.background_color[2],
                start_hue: self.cfg.visuals.start_hue,
                end_hue: self.cfg.visuals.end_hue,
                max_lifetime: self.cfg.visuals.max_lifetime,
                sat_min: self.cfg.visuals.sat_min,
                sat_max: self.cfg.visuals.sat_max,
                val_min: self.cfg.visuals.val_min,
                val_max: self.cfg.visuals.val_max,
                ..Default::default()
            },
            self.blur_enabled,
            self.blur_radius,
        );
        let sim = GpuSim::new(
            &ctx,
            renderer.cell_bind_group_layout(),
            Params {
                grid_w: self.cfg.grid.width,
                grid_h: self.cfg.grid.height,
                toroidal: self.cfg.grid.toroidal as u32,
                mode: self.smoothlife_mode as u32,
                birth_mask: self.cfg.birth_mask(),
                survive_mask: self.cfg.survive_mask(),
                _pad0: 0,
                _pad1: 0,
                inner_radius: self.cfg.smoothlife.inner_radius,
                outer_radius: self.cfg.smoothlife.outer_radius,
                birth_lo: self.cfg.smoothlife.birth_lo,
                birth_hi: self.cfg.smoothlife.birth_hi,
                survive_lo: self.cfg.smoothlife.survive_lo,
                survive_hi: self.cfg.smoothlife.survive_hi,
                sigmoid_sharpness: self.cfg.smoothlife.sigmoid_sharpness,
                age_threshold: self.cfg.smoothlife.age_threshold,
            },
        );
        sim.upload_cells(&ctx.queue, &self.grid.cells);
        self.window = Some(window);
        self.gpu = Some((ctx, renderer, sim));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => self.handle_key(code, event_loop),
            WindowEvent::RedrawRequested => self.render(event_loop),
            _ => {}
        }
    }
}

impl App {
    fn handle_key(&mut self, code: KeyCode, event_loop: &ActiveEventLoop) {
        match code {
            KeyCode::Escape => event_loop.exit(),
            KeyCode::Space => self.paused = !self.paused,
            KeyCode::Enter => self.step_once(),
            KeyCode::KeyR => {
                let density = self.cfg.simulation.initial_density;
                self.reset_to(|g| g.seed_random(density));
            }
            KeyCode::KeyG => self.reset_to(|g| {
                g.seed_pattern(
                    patterns::GLIDER,
                    g.width as isize / 4,
                    g.height as isize / 4,
                    200.0,
                );
            }),
            KeyCode::KeyB => self.reset_to(|g| {
                g.seed_pattern(
                    patterns::BLINKER,
                    g.width as isize / 2,
                    g.height as isize / 2,
                    120.0,
                );
            }),
            KeyCode::KeyT => self.reset_to(|g| {
                g.seed_pattern(
                    patterns::TOAD,
                    g.width as isize / 2,
                    g.height as isize / 2,
                    60.0,
                );
            }),
            KeyCode::KeyP => self.reset_to(|g| {
                g.seed_pattern(
                    patterns::R_PENTOMINO,
                    g.width as isize / 2,
                    g.height as isize / 2,
                    300.0,
                );
            }),
            KeyCode::KeyC => self.reset_to(|g| {
                g.seed_pattern(
                    patterns::BEACON,
                    g.width as isize / 2,
                    g.height as isize / 2,
                    160.0,
                );
            }),
            KeyCode::ArrowUp => {
                let tps = 1.0 / self.tick_interval.as_secs_f64();
                self.tick_interval = Duration::from_secs_f64(1.0 / (tps * 2.0).min(500.0));
            }
            KeyCode::ArrowDown => {
                let tps = 1.0 / self.tick_interval.as_secs_f64();
                self.tick_interval = Duration::from_secs_f64(1.0 / (tps / 2.0).max(0.5));
            }
            KeyCode::KeyF => {
                self.blur_enabled = !self.blur_enabled;
                if let Some((ctx, renderer, _)) = &mut self.gpu {
                    renderer.set_blur_enabled(&ctx.queue, self.blur_enabled);
                }
            }
            KeyCode::BracketLeft => {
                self.blur_radius = (self.blur_radius - 0.5).max(0.0);
                if let Some((ctx, renderer, _)) = &mut self.gpu {
                    renderer.set_blur_radius(&ctx.queue, self.blur_radius);
                }
            }
            KeyCode::BracketRight => {
                self.blur_radius = (self.blur_radius + 0.5).min(10.0);
                if let Some((ctx, renderer, _)) = &mut self.gpu {
                    renderer.set_blur_radius(&ctx.queue, self.blur_radius);
                }
            }
            KeyCode::KeyM => {
                self.smoothlife_mode = !self.smoothlife_mode;
                if let Some((ctx, _, sim)) = &mut self.gpu {
                    sim.set_mode(&ctx.queue, self.smoothlife_mode as u32);
                }
            }
            _ => {}
        }
    }

    fn render(&mut self, event_loop: &ActiveEventLoop) {
        // FPS: exponential moving average over recent frames.
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64();
        self.last_frame = now;
        if dt > 0.0 {
            let inst = 1.0 / dt;
            self.fps = if self.fps == 0.0 {
                inst
            } else {
                self.fps * 0.9 + inst * 0.1
            };
        }

        let Some((ctx, renderer, sim)) = &mut self.gpu else {
            return;
        };

        if !self.paused && self.last_tick.elapsed() >= self.tick_interval {
            sim.step(&ctx.device, &ctx.queue);
            self.generation += 1;
            self.last_tick = Instant::now();
        }

        let output = match ctx.surface.get_current_texture() {
            Ok(o) => o,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                ctx.reconfigure();
                return;
            }
            Err(e) => {
                eprintln!("surface error: {e}");
                event_loop.exit();
                return;
            }
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        renderer.render(&mut encoder, &view, sim.display_bind_group());
        ctx.queue.submit(std::iter::once(encoder.finish()));
        output.present();

        let tps = (1.0 / self.tick_interval.as_secs_f64()).round() as u32;
        let rule = rule_notation(self.cfg.birth_mask(), self.cfg.survive_mask());
        let mode_label = if self.smoothlife_mode {
            "SmoothLife"
        } else {
            "GoL"
        };
        let blur_info = if self.blur_enabled {
            format!("Blur:{:.1}px", self.blur_radius)
        } else {
            "Blur:OFF".to_string()
        };
        if let Some(w) = &self.window {
            w.set_title(&format!(
                "{mode} [{rule}]  Gen {gen}  {tps}tps  {state}  {blur}\
                 \u{2003}  |  Space=Pause  Enter=Step  R=Random  ↑↓=TPS  M=Mode  F=Blur  [/]=Radius\
                 \u{2003}  |  G=Glider  B=Blinker  T=Toad  P=R-pentomino  C=Beacon",
                mode  = mode_label,
                gen   = self.generation,
                state = if self.paused { "PAUSED" } else { "RUNNING" },
                blur  = blur_info,
            ));
            w.request_redraw();
        }
    }
}

/// Format birth/survive bitmasks as standard B/S notation (e.g. "B3/S23").
fn rule_notation(birth: u32, survive: u32) -> String {
    let fmt = |mask: u32| -> String {
        (0u32..=8)
            .filter(|&n| (mask >> n) & 1 != 0)
            .map(|n| n.to_string())
            .collect()
    };
    format!("B{}/S{}", fmt(birth), fmt(survive))
}
