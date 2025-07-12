pub mod error;

use std::sync::{Arc, RwLock};
use std::iter;
use std::fmt::{Display, Debug};
use anyhow::anyhow;
use vulkano::device::{DeviceExtensions, DeviceFeatures};
use vulkano::instance::InstanceExtensions;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes, WindowId};
use winit::event::WindowEvent;
use error::AppError;
use crate::render::material::SimpleMaterial;
use crate::render::vertex::SimpleVertex;
use crate::render::Renderer;
use crate::render::error::RenderError;
#[cfg(windows)]
use windows::core::PCWSTR;

#[derive(Default)]
pub struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Arc<RwLock<Renderer>>>
}

impl App {
    pub fn try_window(&self) -> anyhow::Result<Arc<Window>> {
        self.window.clone().ok_or(anyhow!(AppError::NotCreated("Window")))
    }
    pub fn try_renderer(&self) -> anyhow::Result<Arc<RwLock<Renderer>>> {
        self.renderer.clone().ok_or(anyhow!(AppError::NotCreated("Renderer")))
    }

    fn create_renderer(&mut self) -> anyhow::Result<()> {
        let window = self.try_window()?;

        let inst_extensions = InstanceExtensions {
            khr_surface: true,
            ..Renderer::get_platform_surface_inst_extensions(
                &window.window_handle()?.as_raw()
            )
        };

        let mut renderer = Renderer::new(Some(inst_extensions), None)?;
        let ctx = renderer.mut_ctx();
        // ctx.print_all_extensions_name()?;
        // ctx.print_all_layers_name()?;

        let device_extensions = DeviceExtensions {
            khr_swapchain: true,
            ..DeviceExtensions::empty()
        };
        let device_features = DeviceFeatures::empty();

        ctx.select_suitable_physical_device(Some(window), device_extensions, device_features)?;
        ctx.print_physical_device_info()?;
        ctx.create_device(device_extensions, device_features)?;

        renderer.start_fps_thread();

        self.renderer = Some(Arc::new(RwLock::new(renderer)));

        Ok(())
    }

    fn setup_swapchain(&mut self) -> anyhow::Result<()> {
        let renderer = self.try_renderer()?;
        let mut temp = renderer.write().map_err(|_| AppError::ReferenceIsUsingByOthers)?;
        let ctx = temp.mut_ctx();

        ctx.create_swapchain(self.try_window()?)?;
        ctx.create_image_views_for_swapchain_images()?;

        let window = self.try_window()?;
        let size = window.inner_size();
        ctx.create_render_process_to_swapchain_images(size.width.try_into()?, size.height.try_into()?)?;

        ctx.create_framebuffers_for_swapchain_images()?;

        ctx.create_memory_allocator()?;

        ctx.create_command_buffer_allocator()?;

        ctx.create_descriptor_set_allocator()?;

        ctx.create_vertex_buffers_and_copy(vec![
            SimpleVertex::from([0.0, -0.5]),
            SimpleVertex::from([0.5, 0.5]),
            SimpleVertex::from([-0.5, 0.5])
        ])?;
        ctx.create_material_buffers_and_copy(vec![
            SimpleMaterial::from([1.0, 1.0, 0.0]); 3
            // SimpleMaterial::from([0.5, 0.5, 0.5]),
            // SimpleMaterial::from([1.0, 1.0, 1.0])
        ])?;

        ctx.create_command_buffers_for_swapchain_framebuffers()?;

        ctx.create_frames_in_flight_for_swapchain()?;

        Ok(())
    }
    
    #[cfg(windows)]
    pub fn message_box(&self, caption: &str, text: &str) {
        use std::ffi::c_void;
        use windows::Win32::UI::WindowsAndMessaging::{self, MB_ICONERROR};
        use windows::Win32::Foundation::HWND;

        unsafe {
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
                PCWSTR(to_u16(text).as_ptr()),
                PCWSTR(to_u16(caption).as_ptr()),
                MB_ICONERROR
            );
        }
    }

    pub fn print_err<E: Display + Debug>(&self, err: E) {
        eprintln!("Error: {:?}", err);

        if cfg!(windows) {
            self.message_box("Error", err.to_string().as_str());
        }
    }

    pub fn ok_or_print_err<T, E: Display + Debug>(&self, result: Result<T, E>) -> Option<T> {
        match result {
            Ok(v) => Some(v),
            Err(err) => {
                self.print_err(err);

                None
            },
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window = Arc::new(
            event_loop.create_window(
                WindowAttributes::with_visible(Default::default(), false)
                    .with_title("IdkVulkanApplication")
                    .with_min_inner_size(PhysicalSize::new(1, 1))
            )
                .expect("Failed to create a window")
        );
        self.window = Some(window.clone());

        let result = self.create_renderer();
        if let Some(_) = self.ok_or_print_err(result) {
            println!("Succesfully created a renderer");

            let result = self.setup_swapchain();
            if let Some(_) = self.ok_or_print_err(result) {
                window.set_visible(true);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let renderer = self.try_renderer().unwrap();
        let window = unsafe { self.try_window().unwrap_unchecked() };

        match event {
            WindowEvent::CloseRequested => {
                println!("User issued a closing request");
                event_loop.exit();
            },
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }

                let result = renderer.write().unwrap().mut_ctx().recreate_swapchain(window);
                self.ok_or_print_err(result);
            },
            WindowEvent::RedrawRequested => {
                if window.is_minimized().is_some_and(|b| b) {
                    window.request_redraw();
                    return;
                }

                let result = renderer.write().unwrap().mut_ctx().render();
                if let Err(err) = result {
                    if let Some(RenderError::SwapchainOutOfDate) = err.downcast_ref() {
                        self.ok_or_print_err(renderer.write().unwrap().mut_ctx().recreate_swapchain(window.clone()));
                        window.request_redraw();
                    }
                    else {
                        self.print_err(err);
                    }
                }
                else {
                    let mut renderer = renderer.read().unwrap();
                    renderer.inc_frame_count();
                    print!("\rFPS: {}                          ", renderer.fps());
                    window.request_redraw();
                }
            },
            _ => ()
        }
    }
}

#[cfg(windows)]
pub fn to_u16(str: &str) -> Vec<u16> {
    str.encode_utf16().chain(iter::once(0)).collect()
}