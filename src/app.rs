pub mod error;

use std::array::IntoIter;
use std::sync::Arc;
use std::iter::{self, Cycle};
use std::fmt::{Display, Debug};
use anyhow::anyhow;
use vulkano::device::{DeviceExtensions, DeviceFeatures};
use vulkano::instance::InstanceExtensions;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes, WindowId};
use winit::event::{self, DeviceEvent, WindowEvent};
use error::AppError;
use crate::render::info::{Actor, Camera, Mvp, Position, PrimitiveActor, Projection, SimpleMaterial, Transform};
use crate::render::Renderer;
use crate::render::error::RenderError;
#[cfg(windows)]
use windows::core::PCWSTR;

const TITLE: &str = "IdkVulkanApplication";

struct KeyMapping {
    key: KeyCode,
    state: event::ElementState
}

impl KeyMapping {
    fn new(key: KeyCode) -> Self {
        Self {
            key,
            state: event::ElementState::Released
        }
    }
}

struct KeyStates {
    moving_up: KeyMapping,
    moving_down: KeyMapping,
    moving_left: KeyMapping,
    moving_right: KeyMapping,
    changing_color: KeyMapping
}

impl Default for KeyStates {
    fn default() -> Self {
        Self {
            moving_up: KeyMapping::new(KeyCode::KeyW),
            moving_down: KeyMapping::new(KeyCode::KeyS),
            moving_left: KeyMapping::new(KeyCode::KeyA),
            moving_right: KeyMapping::new(KeyCode::KeyD),
            changing_color: KeyMapping::new(KeyCode::Space)
        }
    }
}

pub struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Arc<Renderer>>,
    key_states: KeyStates,
    colors: Cycle<IntoIter<SimpleMaterial, 3>>,
    actors: Vec<Box<dyn Actor>>,
    camera: Camera
}

impl App {
    pub fn try_window(&self) -> anyhow::Result<Arc<Window>> {
        self.window.clone().ok_or(anyhow!(AppError::NotCreated("Window")))
    }
    pub fn try_renderer(&self) -> anyhow::Result<Arc<Renderer>> {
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
        let ctx = renderer.ctx();
        let mut ctx = ctx.borrow_mut();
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

        self.renderer = Some(Arc::new(renderer));

        Ok(())
    }

    fn setup_swapchain(&mut self) -> anyhow::Result<()> {
        let ctx = self.try_renderer()?.ctx();
        let mut ctx = ctx.borrow_mut();

        ctx.create_swapchain(self.try_window()?)?;
        ctx.create_image_views_for_swapchain_images()?;

        let window = self.try_window()?;
        let size = window.inner_size();
        ctx.create_render_process_to_swapchain_images(size.width.try_into()?, size.height.try_into()?)?;

        ctx.create_framebuffers_for_swapchain_images()?;

        ctx.create_memory_allocator()?;

        ctx.create_command_buffer_allocator()?;

        ctx.create_descriptor_set_allocator()?;

        let vertices = self.actors.iter()
            .flat_map(|a| a.vertices()).collect::<Vec<_>>();

        println!("Actors: {:?}", self.actors);

        ctx.create_vertex_buffer_pair(vertices.len() as u64)?;
        let vertex_buffer_pair = unsafe { ctx.try_vertex_buffer_pair().unwrap_unchecked() };
        let host_vertex_buffer = vertex_buffer_pair.clone_host();
        let mut host_vertex_buffer = host_vertex_buffer.write()?;
        vertices.into_iter().enumerate().for_each(|(i, v)| host_vertex_buffer[i] = v);

        ctx.create_material_buffer_pair()?;
        let material_buffer_pair = unsafe { ctx.try_material_buffer_pair().unwrap_unchecked() };
        let host_material_buffer = material_buffer_pair.clone_host();
        *host_material_buffer.write()? = SimpleMaterial::from([1.0, 1.0, 1.0]);

        let indices = self.actors.iter()
            .flat_map(|a| a.indices()).collect::<Vec<_>>();

        ctx.create_index_buffer_pair(indices.len() as u64)?;
        let index_buffer_pair = unsafe { ctx.try_index_buffer_pair().unwrap_unchecked() };
        let host_index_buffer = index_buffer_pair.clone_host();
        let mut host_index_buffer = host_index_buffer.write()?;
        indices.into_iter().enumerate().for_each(|(i, v)| host_index_buffer[i] = v);
        
        ctx.create_mvp_buffer_pair()?;

        ctx.create_frames_in_flight_for_swapchain()?;

        Ok(())
    }

    fn make_mvp(&mut self) -> anyhow::Result<()> {
        let ctx = self.try_renderer()?.ctx();
        let ctx = ctx.borrow();
        let window = self.try_window()?;
        
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Err(anyhow!(AppError::Other(anyhow!("The window's size has zero(s)"))));
        }

        self.camera.size = size.into();
        
        let mvp = Mvp {
            model: self.actors[0].transform().borrow().model_mat().into(),
            view: self.camera.view_mat().into(),
            projection: self.camera.projection_mat().into()
        };
        // println!("{}", mvp);

        let mvp_buffer_pair = ctx.try_mvp_buffer_pair()?;
        let host_mvp_buffer = mvp_buffer_pair.clone_host();
        *host_mvp_buffer.write()? = mvp;

        mvp_buffer_pair.copy_to_device()?;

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

impl Default for App {
    fn default() -> Self {
        Self {
            window: Default::default(),
            renderer: Default::default(),
            key_states: KeyStates::default(),
            colors: [
                SimpleMaterial::from([1.0, 0.0, 0.0]),
                SimpleMaterial::from([0.0, 1.0, 0.0]),
                SimpleMaterial::from([0.0, 0.0, 1.0])
            ].into_iter().cycle(),
            actors: vec![
                PrimitiveActor::square(
                    Transform::identity(),
                    100.0,
                    Some("square".to_string())
                ).boxed()
            ],
            camera: Camera::new(
                Transform {
                    position: Position::new(0.0, 0.0, 0.0),
                    ..Transform::identity()
                },
                [0.0, 0.0],
                Projection::Orthographic,
                Some("main_camera".to_string())
            )
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window = Arc::new(
            event_loop.create_window(
                WindowAttributes::with_visible(Default::default(), false)
                    .with_title(TITLE)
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
                let ctx = unsafe { self.try_renderer().unwrap_unchecked() }.ctx();
                let ctx = ctx.borrow();
                unsafe { ctx.try_vertex_buffer_pair().unwrap_unchecked() }.copy_to_device().unwrap();
                unsafe { ctx.try_material_buffer_pair().unwrap_unchecked() }.copy_to_device().unwrap();
                unsafe { ctx.try_index_buffer_pair().unwrap_unchecked() }.copy_to_device().unwrap();
                // unsafe { ctx.try_mvp_buffer_pair().unwrap_unchecked() }.copy_to_device().unwrap();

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
        let _result = self.make_mvp();

        let renderer = self.try_renderer().unwrap();

        let ctx = renderer.ctx();
        let mut ctx = ctx.borrow_mut();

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

                let result = ctx.recreate_swapchain(window);
                drop(ctx);
                if let Some(_) = self.ok_or_print_err(result) {
                    let result = self.make_mvp();
                    self.ok_or_print_err(result);
                }
            },
            WindowEvent::RedrawRequested => {
                if window.is_minimized().is_some_and(|b| b) {
                    window.request_redraw();
                    return;
                }

                if let Some(_) = self.ok_or_print_err(
                    ctx.create_command_buffers_for_swapchain_framebuffers(self.actors.len() as u32)
                ) {
                    let result = ctx.render();
                    if let Err(err) = result {
                        if let Some(RenderError::SwapchainOutOfDate) = err.downcast_ref() {
                            let result = ctx.recreate_swapchain(window.clone());
                            drop(ctx);
                            if let Some(_) = self.ok_or_print_err(result) {
                                let result = self.make_mvp();
                                self.ok_or_print_err(result);
                            }

                            window.request_redraw();
                        }
                        else {
                            self.print_err(err);
                        }
                    }
                    else {
                        renderer.inc_frame_count();
                        window.set_title(&format!("{} | FPS: {}", TITLE, renderer.fps()));
                        window.request_redraw();
                    }
                }
            },
            _ => ()
        }
    }

    fn device_event(
            &mut self,
            _event_loop: &ActiveEventLoop,
            _device_id: winit::event::DeviceId,
            event: winit::event::DeviceEvent,
        ) {
        let renderer = self.try_renderer().unwrap();

        let ctx = renderer.ctx();
        let ctx = ctx.borrow();

        let _window = unsafe { self.try_window().unwrap_unchecked() };

        match event {
            DeviceEvent::Key(ev) => {
                if let PhysicalKey::Code(key) = ev.physical_key {
                    let material_buffer_pair = ctx.try_material_buffer_pair().unwrap();

                    if key == self.key_states.moving_up.key {
                        self.key_states.moving_up.state = ev.state;

                        if ev.state.is_pressed() {
                            self.actors[0].transform().borrow_mut().position.y += 10.0;
                        }
                    }
                    if key == self.key_states.moving_down.key {
                        self.key_states.moving_down.state = ev.state;

                        if ev.state.is_pressed() {
                            self.actors[0].transform().borrow_mut().position.y -= 10.0;
                        }
                    }
                    if key == self.key_states.moving_left.key {
                        self.key_states.moving_left.state = ev.state;

                        if ev.state.is_pressed() {
                            self.actors[0].transform().borrow_mut().position.x -= 10.0;
                        }
                    }
                    if key == self.key_states.moving_right.key {
                        self.key_states.moving_right.state = ev.state;

                        if ev.state.is_pressed() {
                            self.actors[0].transform().borrow_mut().position.x += 10.0;
                        }
                    }
                    if key == self.key_states.changing_color.key {
                        if ev.state.is_pressed() && !self.key_states.changing_color.state.is_pressed() {
                            let host_material_buffer = material_buffer_pair.clone_host();
                            let color = self.colors.next().unwrap();
                            let mut host_material_buffer = host_material_buffer.write().unwrap();
                            println!("Changed color to {:?}", color);
                            *host_material_buffer = color;
                        }
                        self.key_states.changing_color.state = ev.state;
                    }

                    let result = self.make_mvp();
                    self.ok_or_print_err(result);
                    self.ok_or_print_err(material_buffer_pair.copy_to_device());
                }
            }
            _ => ()
        }
    }
}

#[cfg(windows)]
pub fn to_u16(str: &str) -> Vec<u16> {
    str.encode_utf16().chain(iter::once(0)).collect()
}