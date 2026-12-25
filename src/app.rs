use std::{sync::Arc, time::Instant};

use wgpu::{
    Color, CommandBuffer, CommandEncoder, CommandEncoderDescriptor, CurrentSurfaceTexture, Device,
    DeviceDescriptor, Extent3d, Instance, InstanceDescriptor, LoadOp, Operations, Origin3d, Queue,
    RenderPassColorAttachment, RenderPassDescriptor, RequestAdapterOptions, StoreOp, Surface,
    SurfaceConfiguration, TexelCopyTextureInfo, Texture, TextureDescriptor, TextureDimension,
    TextureFormat, TextureUsages, TextureView, wgt::TextureViewDescriptor,
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

#[derive(Default)]
pub struct App {
    window: Option<Arc<Window>>,
    graphics: Option<GraphicState>,
    keybroad: KeybroadState,
    dot: DotState,
}

struct GraphicState {
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    dot_texture: Texture,
}

#[derive(Debug, Default)]
struct KeybroadState {
    w_held: bool,
    a_held: bool,
    s_held: bool,
    d_held: bool,
}

#[derive(Default)]
struct DotState {
    x: f32,
    y: f32,
    last_update: Option<Instant>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let window = Arc::new(
            event_loop
                .create_window(Window::default_attributes())
                .expect("Failed to create window"),
        );
        let display = event_loop.owned_display_handle();
        let instance = Instance::new(InstanceDescriptor::new_with_display_handle(Box::new(
            display,
        )));
        let surface = instance
            .create_surface(Arc::clone(&window))
            .expect("Failed to create graphic surface");
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("No graphics adapter can present to this window");

        let info = adapter.get_info();
        println!("Graphics info: {} ({:?})", info.name, info.backend);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))
                .expect("Failed to create graphic device and queue");
        println!("Graphic device ready");

        let size = window.inner_size();

        let capac = surface.get_capabilities(&adapter);
        if !capac
            .usages
            .contains(TextureUsages::COPY_DST)
        {
            eprintln!("This window does not support COPT_DST");
            event_loop.exit();
            return;
        }

        let mut config = surface
            .get_default_config(&adapter, size.width, size.height)
            .expect("No config");
        config.usage |= TextureUsages::COPY_DST;

        let dot_texture = create_white_dot(&device, &queue, config.format);
        if size.width != 0 && size.height != 0 {
            surface.configure(&device, &config);
            window.request_redraw();
        }

        self.window = Some(window);
        self.dot = DotState {
            x: 16.0,
            y: 16.0,
            last_update: None,
        };
        self.graphics = Some(GraphicState {
            surface,
            config,
            device,
            queue,
            dot_texture,
        });
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => {
                let held = event.state.is_pressed();
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::KeyW) => self.keybroad.w_held = held,
                    PhysicalKey::Code(KeyCode::KeyA) => self.keybroad.a_held = held,
                    PhysicalKey::Code(KeyCode::KeyS) => self.keybroad.s_held = held,
                    PhysicalKey::Code(KeyCode::KeyD) => self.keybroad.d_held = held,
                    _ => return,
                }
                if self.keybroad.any_held() {
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                } else {
                    self.dot.reset_update_time();
                }
                println!("{:?}", self.keybroad)
            }
            WindowEvent::Focused(false) => {
                self.keybroad = KeybroadState::default();
                self.dot.reset_update_time();
                println!("{:?}", self.keybroad)
            }
            WindowEvent::Resized(size) => {
                let (Some(window), Some(graphics)) = (self.window.as_ref(), self.graphics.as_mut())
                else {
                    return;
                };
                if window.id() != window_id {
                    return;
                }

                graphics.config.width = size.width;
                graphics.config.height = size.height;
                if size.width == 0 || size.height == 0 {
                    self.dot.reset_update_time();
                    return;
                }

                graphics
                    .surface
                    .configure(&graphics.device, &graphics.config);
                let dot_size = graphics.dot_texture.size();
                let bounds = (
                    size.width
                        .saturating_sub(dot_size.width),
                    size.height
                        .saturating_sub(dot_size.height),
                );
                self.dot
                    .clamp_to_bounds(bounds);
                window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let (Some(window), Some(graphics)) = (self.window.as_ref(), self.graphics.as_ref())
                else {
                    return;
                };

                if window.id() != window_id
                    || graphics.config.width == 0
                    || graphics.config.height == 0
                {
                    return;
                }

                let frame = match graphics
                    .surface
                    .get_current_texture()
                {
                    CurrentSurfaceTexture::Success(texture)
                    | CurrentSurfaceTexture::Suboptimal(texture) => texture,
                    other => {
                        eprintln!("Skiping redraw: {other:?}");
                        return;
                    }
                };

                let movement_key_held = self.keybroad.any_held();
                if movement_key_held {
                    let horizontal =
                        i8::from(self.keybroad.d_held) - i8::from(self.keybroad.a_held);
                    let vertical = i8::from(self.keybroad.s_held) - i8::from(self.keybroad.w_held);
                    let velocity = (120.0 * f32::from(horizontal), 120.0 * f32::from(vertical));
                    let dot_size = graphics.dot_texture.size();
                    let max_x = frame
                        .texture
                        .width()
                        .saturating_sub(dot_size.width);
                    let max_y = frame
                        .texture
                        .height()
                        .saturating_sub(dot_size.height);

                    self.dot
                        .update(velocity, (max_x, max_y));
                }

                let commands = encode_frame(
                    &graphics.device,
                    &frame.texture,
                    &graphics.dot_texture,
                    (self.dot.x, self.dot.y),
                );

                let _ = graphics
                    .queue
                    .submit([commands]);

                window.pre_present_notify();
                graphics.queue.present(frame);
                if movement_key_held {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

impl KeybroadState {
    fn any_held(&self) -> bool {
        self.w_held || self.a_held || self.s_held || self.d_held
    }
}

impl DotState {
    fn update(&mut self, velocity: (f32, f32), bounds: (u32, u32)) {
        let now = Instant::now();
        let pre = self
            .last_update
            .replace(now)
            .unwrap_or(now);
        let elapse = now
            .duration_since(pre)
            .as_secs_f32();
        let (vel_x, vel_y) = velocity;
        self.x += vel_x * elapse;
        self.y += vel_y * elapse;
        self.clamp_to_bounds(bounds);
    }

    fn clamp_to_bounds(&mut self, bounds: (u32, u32)) {
        let (max_x, max_y) = bounds;
        self.x = self
            .x
            .clamp(0.0, max_x as f32);
        self.y = self
            .y
            .clamp(0.0, max_y as f32);
    }

    fn reset_update_time(&mut self) {
        self.last_update = None;
    }
}

fn create_white_dot(device: &Device, queue: &Queue, format: TextureFormat) -> Texture {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("White dot"),
        size: Extent3d {
            width: 16,
            height: 16,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("Dot init"),
    });

    record_clear(&mut encoder, &view, Color::WHITE);

    let _ = queue.submit([encoder.finish()]);
    texture
}

fn encode_frame(
    device: &Device,
    frame_texture: &Texture,
    dot_texture: &Texture,
    dot_position: (f32, f32),
) -> CommandBuffer {
    let view = frame_texture.create_view(&TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("Frame encoder"),
    });

    record_clear(&mut encoder, &view, Color::BLACK);

    let origin = Origin3d {
        x: dot_position.0 as u32,
        y: dot_position.1 as u32,
        z: 0,
    };
    let dot_size = dot_texture.size();

    if origin.x + dot_size.width <= frame_texture.width()
        && origin.y + dot_size.height <= frame_texture.height()
    {
        let destination = TexelCopyTextureInfo {
            origin,
            ..frame_texture.as_image_copy()
        };
        encoder.copy_texture_to_texture(dot_texture.as_image_copy(), destination, dot_size);
    }

    encoder.finish()
}

fn record_clear(encoder: &mut CommandEncoder, view: &TextureView, color: Color) {
    let _ = encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("Color clear"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(color),
                store: StoreOp::Store,
            },
        })],
        ..Default::default()
    });
}
