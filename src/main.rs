mod app;

use winit::{
    error::EventLoopError,
    event_loop::{self, EventLoop},
};

use crate::app::App;

fn main() -> Result<(), EventLoopError> {
    let event = EventLoop::new()?;
    let mut app = App::default();

    event.run_app(&mut app)
}
