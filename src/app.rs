pub mod error;

use std::sync::Arc;
use vulkano::device::{DeviceExtensions, DeviceFeatures};
use vulkano::instance::{Instance, InstanceExtensions};
use vulkano::swapchain::Surface;
use winit::application::ApplicationHandler;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowId};
use winit::event::WindowEvent;
use error::AppError;
use crate::render::Renderer;
use crate::render::shaders::SimpleShader;

#[derive(Default)]
pub struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Arc<Renderer>>,
    surface: Option<Arc<Surface>>
}

impl App {
    pub fn try_window(&self) -> anyhow::Result<Arc<Window>> {
        Ok(self.window.as_ref().ok_or(AppError::WindowHasNotBeenCreated)?.clone())
    }
    pub fn try_renderer(&self) -> anyhow::Result<Arc<Renderer>> {
        Ok(self.renderer.as_ref().ok_or(AppError::RendererHasNotBeenCreated)?.clone())
    }

    fn setup_window_info(&mut self) -> anyhow::Result<()> {
        let window = self.try_window()?;
        window.set_title("IdkVulkanApplication");

        Ok(())
    }

    fn create_renderer(&mut self) -> anyhow::Result<()> {
        let inst_extensions = InstanceExtensions {
            khr_surface: true,
            ..Renderer::get_platform_surface_inst_extensions(
                &self.try_window()?.window_handle()?.as_raw()
            )
        };

        let mut renderer = Renderer::new(Some(inst_extensions), None)?;
        let ctx = renderer.ctx();
        // ctx.print_all_extensions_name()?;
        // ctx.print_all_layers_name()?;

        let device_extensions = DeviceExtensions {
            khr_swapchain: true,
            ..DeviceExtensions::empty()
        };
        let device_features = DeviceFeatures::empty();

        self.create_surface(ctx.inst())?;

        ctx.select_suitable_physical_device(self.surface.clone(), device_extensions, device_features)?;
        ctx.print_physical_device_info()?;
        ctx.create_device(device_extensions, device_features)?;
        ctx.create_swapchain(self.try_window()?)?;
        ctx.create_image_views_for_swapchain_images()?;

        // let shader = SimpleShader::load(ctx.try_device()?)?;

        self.renderer = Some(Arc::new(renderer));

        Ok(())
    }

    fn create_surface(&mut self, inst: Arc<Instance>) -> anyhow::Result<()> {
        self.surface = Some(Surface::from_window(
            inst,
            self.try_window()?
        )?);

        Ok(())
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.window = Some(Arc::new(
            event_loop.create_window(Window::default_attributes())
                .expect("Failed to create a window")
        ));

        self.setup_window_info().unwrap();
        self.create_renderer().expect("Failed to create a renderer");
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                println!("User issued a closing request");
                event_loop.exit();
            },
            WindowEvent::RedrawRequested => {
                self.window.as_ref().unwrap().request_redraw();
            }
            _ => ()
        }
    }
}