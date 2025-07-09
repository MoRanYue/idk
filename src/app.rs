pub mod error;

use std::sync::Arc;
use std::iter;
use std::fmt::Display;
use vulkano::device::{DeviceExtensions, DeviceFeatures};
use vulkano::instance::{Instance, InstanceExtensions};
use vulkano::swapchain::Surface;
use winit::application::ApplicationHandler;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};
use winit::event::WindowEvent;
use error::AppError;
use crate::render::Renderer;
use crate::render::error::RenderError;
#[cfg(windows)]
use windows::core::PCWSTR;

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

        let window = unsafe { self.try_window().unwrap_unchecked() };
        
        let size = window.inner_size();
        ctx.create_render_process_to_swapchain_images(size.width.try_into()?, size.height.try_into()?)?;

        let device = unsafe { ctx.try_device().unwrap_unchecked() };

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
    
    #[cfg(windows)]
    pub fn message_box(&self, caption: &str, text: &str) {
        unsafe {
            use std::ffi::c_void;
            use windows::Win32::UI::WindowsAndMessaging::{self, MESSAGEBOX_STYLE};
            use windows::Win32::Foundation::HWND;

            WindowsAndMessaging::MessageBoxW(
                self.try_window().unwrap().window_handle().ok()
                    .and_then(|handle| {
                        if let RawWindowHandle::Win32(handle) = handle.as_raw() {
                            Some(HWND(isize::from(handle.hwnd) as *mut c_void))
                        }
                        else {
                            None
                        }
                    }),
                to_pcwstr(text),
                to_pcwstr(caption),
                MESSAGEBOX_STYLE::default()
            );
        }
    }

    pub fn ok_or_print_err<T, E: Display>(&self, result: Result<T, E>) -> Option<T> {
        match result {
            Ok(v) => Some(v),
            Err(err) => {
                if cfg!(windows) {
                    self.message_box("Error", err.to_string().as_str());
                }

                eprintln!("Error: {}", err);

                None
            },
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.window = Some(Arc::new(
            event_loop.create_window(Window::default_attributes())
                .expect("Failed to create a window")
        ));

        self.setup_window_info().unwrap();

        let result = self.create_renderer();
        self.ok_or_print_err(result);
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

#[cfg(windows)]
pub fn to_pcwstr(str: &str) -> PCWSTR {
    PCWSTR(str.encode_utf16().chain(iter::once(0)).collect::<Vec<u16>>().as_ptr())
}