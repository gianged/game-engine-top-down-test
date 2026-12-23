use std::sync::Arc;

use wgpu::{
    Color, CommandBuffer, CommandEncoderDescriptor, CurrentSurfaceTexture, Device,
    DeviceDescriptor, Instance, InstanceDescriptor, LoadOp, Operations, Queue,
    RenderPassColorAttachment, RenderPassDescriptor, RequestAdapterOptions, StoreOp, Surface,
    TextureView, wgc::command, wgt::TextureViewDescriptor,
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

#[derive(Default)]
pub struct App {
    window: Option<Arc<Window>>,
    graphics: Option<GraphicState>,
}

struct GraphicState {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self
            .window
            .is_some()
        {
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
        if size.width != 0 && size.height != 0 {
            let config = surface
                .get_default_config(&adapter, size.width, size.height)
                .expect("No default config");
            surface.configure(&device, &config);
            window.request_redraw();
        }

        self.window = Some(window);
        self.graphics = Some(GraphicState {
            surface,
            device,
            queue,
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
            WindowEvent::RedrawRequested => {
                let (Some(window), Some(graphics)) = (
                    self.window.as_ref(),
                    self.graphics
                        .as_ref(),
                ) else {
                    return;
                };

                if window.id() != window_id
                    || graphics
                        .surface
                        .get_configuration()
                        .is_none()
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

                let view = frame
                    .texture
                    .create_view(&TextureViewDescriptor::default());
                let commands = encode_black_clear(&graphics.device, &view);

                let _ = graphics
                    .queue
                    .submit([commands]);

                window.pre_present_notify();
                graphics
                    .queue
                    .present(frame);
            }
            _ => {}
        }
    }
}

fn encode_black_clear(device: &Device, view: &TextureView) -> CommandBuffer {
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("Black frame encoder"),
    });

    {
        let _ = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Black clear pass"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
    }

    encoder.finish()
}
