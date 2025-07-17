pub mod error;
pub mod shaders;
pub mod info;

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use anyhow::anyhow;
use vulkano::shader::ShaderStages;
use winit::window::Window;
use winit::raw_window_handle::RawWindowHandle;
use vulkano::buffer::{Buffer, BufferCreateInfo, BufferUsage, Subbuffer};
use vulkano::descriptor_set::allocator::{StandardDescriptorSetAllocator, StandardDescriptorSetAllocatorCreateInfo};
use vulkano::descriptor_set::{DescriptorSet, WriteDescriptorSet};
use vulkano::memory::allocator::{AllocationCreateInfo, MemoryTypeFilter, StandardMemoryAllocator};
use vulkano::format::Format;
use vulkano::render_pass::{Framebuffer, FramebufferCreateInfo, RenderPass};
use vulkano::pipeline::graphics::viewport::{Scissor, Viewport, ViewportState};
use vulkano::pipeline::graphics::input_assembly::{InputAssemblyState, PrimitiveTopology};
use vulkano::pipeline::graphics::vertex_input::{Vertex, VertexDefinition};
use vulkano::pipeline::graphics::multisample::MultisampleState;
use vulkano::pipeline::graphics::rasterization::{CullMode, FrontFace, PolygonMode, RasterizationState};
use vulkano::pipeline::graphics::color_blend::{ColorBlendAttachmentState, ColorBlendState};
use vulkano::pipeline::graphics::GraphicsPipelineCreateInfo;
use vulkano::pipeline::layout::{PipelineDescriptorSetLayoutCreateInfo, PipelineLayoutCreateInfo, PushConstantRange};
use vulkano::pipeline::{GraphicsPipeline, Pipeline, PipelineBindPoint, PipelineLayout, PipelineShaderStageCreateInfo};
use vulkano::image::view::{ImageView, ImageViewCreateInfo};
use vulkano::image::{Image, ImageUsage, SampleCount};
use vulkano::swapchain::{self, Surface, Swapchain, SwapchainCreateInfo, SwapchainPresentInfo};
use vulkano::{Validated, Version, VulkanError, VulkanLibrary};
use vulkano::instance::{Instance, InstanceCreateFlags, InstanceCreateInfo, InstanceExtensions};
use vulkano::device::physical::{PhysicalDevice, PhysicalDeviceType};
use vulkano::device::{Device, DeviceCreateInfo, DeviceExtensions, DeviceFeatures, Queue, QueueCreateInfo, QueueFlags};
use vulkano::command_buffer::allocator::{StandardCommandBufferAllocator, StandardCommandBufferAllocatorCreateInfo};
use vulkano::command_buffer::{AutoCommandBufferBuilder, CommandBufferUsage, CopyBufferInfo, PrimaryAutoCommandBuffer, RenderPassBeginInfo, SubpassBeginInfo, SubpassContents};
use vulkano::sync::future::FenceSignalFuture;
use vulkano::sync::{self, GpuFuture};
use error::RenderError;
use crate::app::error::AppError;
use shaders::SimpleShader;
use info::{SimpleMaterial, SimpleVertex, Mvp};

pub struct FramesInFlight {
    futures: Vec<Arc<FenceSignalFuture<Box<dyn GpuFuture>>>>,
    max_frames_count: usize,
    index: usize,
    previous_index: usize
}

impl FramesInFlight {
    pub fn new(max_frames_count: usize) -> Self {
        Self {
            futures: Vec::with_capacity(max_frames_count),
            index: 0,
            previous_index: 0,
            max_frames_count
        }
    }

    fn cycled_index(&self, index: usize) -> usize {
        index % self.max_frames_count
    }

    pub fn set_index(&mut self, index: usize) {
        self.index = self.cycled_index(index);
    }
    pub fn set_previous_index(&mut self, index: usize) {
        self.previous_index = self.cycled_index(index);
    }

    pub fn get(&self, index: usize) -> Option<Arc<FenceSignalFuture<Box<dyn GpuFuture>>>> {
        self.futures.get(index).map(|f| f.clone())
    }

    pub fn set_index_and_get(&mut self, index: usize) -> Option<Arc<FenceSignalFuture<Box<dyn GpuFuture>>>> {
        self.set_index(index);
        self.get(index)
    }

    pub fn set(&mut self, index: usize, future: Arc<FenceSignalFuture<Box<dyn GpuFuture>>>) {
        if let Some(f) = self.futures.get_mut(index) {
            *f = future;
        }
        else {
            self.futures.insert(index, future);
        }
    }

    pub fn get_previous(&self) -> Option<Arc<FenceSignalFuture<Box<dyn GpuFuture>>>> {
        if self.index == self.previous_index {
            return None;
        }

        self.get(self.previous_index)
    }
}

#[derive(Debug, Clone)]
pub struct BufferPair<T: ?Sized> {
    ctx: Weak<RefCell<RenderContext>>,
    host: Subbuffer<T>,
    device: Subbuffer<T>
}

impl<T: ?Sized> BufferPair<T> {
    fn new(
        ctx: Weak<RefCell<RenderContext>>,
        host: Subbuffer<T>,
        device: Subbuffer<T>
    ) -> Self {
        Self { ctx, device, host }
    }

    pub fn clone_host(&self) -> Subbuffer<T> {
        self.host.clone()
    }

    pub fn clone_device(&self) -> Subbuffer<T> {
        self.device.clone()
    }

    pub fn copy_to_device(&self) -> anyhow::Result<()> {
        let ctx = RenderContext::upgrade_weak_self(self.ctx.clone())?;
        let ctx = ctx.try_borrow()?;

        let mut builder = ctx.create_auto_command_buffer_builder(CommandBufferUsage::OneTimeSubmit)?;

        builder.copy_buffer(CopyBufferInfo::buffers(
            self.host.clone(),
            self.device.clone()
        ))?;

        let command_buffer = builder.build()?;

        let future = sync::now(ctx.try_device()?)
            .then_execute(ctx.try_queue()?, command_buffer)?
            .then_signal_fence_and_flush()?;

        future.wait(None)?;

        Ok(())
    }
}

pub struct QueueFamilyIndices {
    graphics: u32,
}

impl QueueFamilyIndices {
    fn new(
        graphics_queue_family_index: u32,
    ) -> Self {
        Self {
            graphics: graphics_queue_family_index,
        }
    }

    pub fn graphics(&self) -> u32 {
        self.graphics
    }
    // pub fn present(&self) -> u32 {
    //     self.present
    // }
}

#[allow(unused)]
pub struct RenderContext {
    this: Weak<RefCell<Self>>,
    lib: Arc<VulkanLibrary>,
    inst: Arc<Instance>,
    surface: Option<Arc<Surface>>,
    physical_device: Option<Arc<PhysicalDevice>>,
    device: Option<Arc<Device>>,
    queue_family_indices: Option<QueueFamilyIndices>,
    queue: Option<Arc<Queue>>,
    swapchain: Option<Arc<Swapchain>>,
    swapchain_images: Option<Vec<Arc<Image>>>,
    swapchain_image_views: Option<Vec<Arc<ImageView>>>,
    swapchain_framebuffers: Option<Vec<Arc<Framebuffer>>>,
    swapchain_command_buffers: Option<Vec<Vec<Arc<PrimaryAutoCommandBuffer>>>>,
    frames_in_flight: Option<Rc<RefCell<FramesInFlight>>>,
    render_process: Option<Arc<RenderProcess>>,
    memory_allocator: Option<Arc<StandardMemoryAllocator>>,
    command_buffer_allocator: Option<Arc<StandardCommandBufferAllocator>>,
    descriptor_set_allocator: Option<Arc<StandardDescriptorSetAllocator>>,
    vertex_buffer_pair: Option<BufferPair<[SimpleVertex]>>,
    material_buffer_pair: Option<BufferPair<SimpleMaterial>>,
    index_buffer_pair: Option<BufferPair<[u32]>>,
    mvp_buffer_pair: Option<BufferPair<Mvp>>,
}

impl RenderContext {
    fn new(
        enabled_extensions: InstanceExtensions,
        enabled_layers: Vec<String>
    ) -> anyhow::Result<Rc<RefCell<Self>>> {
        let lib = VulkanLibrary::new()?;
        let inst = Instance::new(
            lib.clone(),
            InstanceCreateInfo {
                application_name: Some("idk".to_string()),
                application_version: Version { major: 0, minor: 1, patch: 0 },
                engine_name: Some("winit".to_string()),
                enabled_extensions,
                enabled_layers,
                flags: InstanceCreateFlags::ENUMERATE_PORTABILITY,
                ..Default::default()
            }
        )?;

        Ok(Rc::new_cyclic(|this| RefCell::new(Self {
            this: this.clone(),
            lib,
            inst,
            surface: None,
            physical_device: None,
            device: None,
            queue_family_indices: None,
            queue: None,
            swapchain: None,
            swapchain_images: None,
            swapchain_image_views: None,
            swapchain_framebuffers: None,
            swapchain_command_buffers: None,
            frames_in_flight: None,
            render_process: None,
            memory_allocator: None,
            command_buffer_allocator: None,
            descriptor_set_allocator: None,
            vertex_buffer_pair: None,
            material_buffer_pair: None,
            index_buffer_pair: None,
            mvp_buffer_pair: None
        })))
    }

    fn upgrade_weak_self(this: Weak<RefCell<Self>>) -> anyhow::Result<Rc<RefCell<Self>>> {
        this.upgrade().ok_or(anyhow!(AppError::ReferenceIsUsing("RenderContext")))
    }
    fn weak_self(&self) -> Weak<RefCell<Self>> {
        self.this.clone()
    }
    pub fn inst(&self) -> Arc<Instance> {
        self.inst.clone()
    }
    pub fn try_physical_device(&self) -> anyhow::Result<Arc<PhysicalDevice>> {
        self.physical_device.clone().ok_or(anyhow!(RenderError::NotCreated("PhysicalDevice")))
    }
    pub fn try_device(&self) -> anyhow::Result<Arc<Device>> {
        self.device.clone().ok_or(anyhow!(RenderError::NotCreated("Device (logical)")))
    }
    pub fn try_queue_family_indices(&self) -> anyhow::Result<&QueueFamilyIndices> {
        self.queue_family_indices.as_ref().ok_or(anyhow!(RenderError::NotCreated("PhysicalDevice")))
    }
    pub fn try_surface(&self) -> anyhow::Result<Arc<Surface>> {
        self.surface.clone().ok_or(anyhow!(RenderError::NotCreated("Surface")))
    }
    pub fn try_swapchain(&self) -> anyhow::Result<Arc<Swapchain>> {
        self.swapchain.clone().ok_or(anyhow!(RenderError::NotCreated("Swapchain")))
    }
    pub fn try_swapchain_images(&self) -> anyhow::Result<Vec<Arc<Image>>> {
        self.swapchain_images.clone().ok_or(anyhow!(RenderError::NotCreated("Vec<Image> (creating by Swapchain)")))
    }
    pub fn try_swapchain_image_views(&self) -> anyhow::Result<Vec<Arc<ImageView>>> {
        self.swapchain_image_views.clone().ok_or(anyhow!(RenderError::NotCreated("Vec<ImageView> (creating from Vec<Image> creating by Swapchain)")))
    }
    pub fn try_swapchain_framebuffers(&self) -> anyhow::Result<Vec<Arc<Framebuffer>>> {
        self.swapchain_framebuffers.clone().ok_or(anyhow!(RenderError::NotCreated("Vec<Framebuffer> (creating from Vec<Image> creating by Swapchain)")))
    }
    fn try_swapchain_command_buffers(&self) -> anyhow::Result<Vec<Vec<Arc<PrimaryAutoCommandBuffer>>>> {
        self.swapchain_command_buffers.clone().ok_or(anyhow!(RenderError::NotCreated("Vec<Vec<PrimaryAutoCommandBuffer>> (creating from Vec<Framebuffer> creating from Vec<Image> creating by Swapchain)")))
    }
    pub fn try_queue(&self) -> anyhow::Result<Arc<Queue>> {
        self.queue.clone().ok_or(anyhow!(RenderError::NotCreated("Device (logical)")))
    }
    pub fn try_frames_in_flight(&self) -> anyhow::Result<Rc<RefCell<FramesInFlight>>> {
        self.frames_in_flight.clone().ok_or(anyhow!(RenderError::NotCreated("FramesInFlight")))
    }
    fn try_render_process(&self) -> anyhow::Result<Arc<RenderProcess>> {
        self.render_process.clone().ok_or(anyhow!(RenderError::NotCreated("RenderProcess")))
    }
    fn try_memory_allocator(&self) -> anyhow::Result<Arc<StandardMemoryAllocator>> {
        self.memory_allocator.clone().ok_or(anyhow!(RenderError::NotCreated("StandardMemoryAllocator")))
    }
    fn try_descriptor_set_allocator(&self) -> anyhow::Result<Arc<StandardDescriptorSetAllocator>> {
        self.descriptor_set_allocator.clone().ok_or(anyhow!(RenderError::NotCreated("StandardDescriptorSetAllocator")))
    }
    fn try_command_buffer_allocator(&self) -> anyhow::Result<Arc<StandardCommandBufferAllocator>> {
        self.command_buffer_allocator.clone().ok_or(anyhow!(RenderError::NotCreated("StandardCommandBufferAllocator")))
    }
    pub fn try_vertex_buffer_pair(&self) -> anyhow::Result<&BufferPair<[SimpleVertex]>> {
        self.vertex_buffer_pair.as_ref().ok_or(anyhow!(RenderError::NotCreated("BufferPair<[SimpleVertex]>")))
    }
    pub fn try_material_buffer_pair(&self) -> anyhow::Result<&BufferPair<SimpleMaterial>> {
        self.material_buffer_pair.as_ref().ok_or(anyhow!(RenderError::NotCreated("BufferPair<SimpleMaterial>")))
    }
    pub fn try_index_buffer_pair(&self) -> anyhow::Result<&BufferPair<[u32]>> {
        self.index_buffer_pair.as_ref().ok_or(anyhow!(RenderError::NotCreated("BufferPair<[u16]> (index buffer pair)")))
    }
    pub fn try_mvp_buffer_pair(&self) -> anyhow::Result<&BufferPair<Mvp>> {
        self.mvp_buffer_pair.as_ref().ok_or(anyhow!(RenderError::NotCreated("BufferPair<Mvp>")))
    }

    pub fn print_all_extensions_name(&self) -> anyhow::Result<()> {
        self.lib.extension_properties().iter().for_each(|props| println!("{}", props.extension_name));

        Ok(())
    }
    pub fn print_all_layers_name(&self) -> anyhow::Result<()> {
        self.lib.layer_properties()?.for_each(|props| println!("{}", props.name()));

        Ok(())
    }

    pub fn select_suitable_physical_device(
        &mut self,
        window: Option<Arc<Window>>,
        device_extensions: DeviceExtensions,
        device_features: DeviceFeatures
    ) -> anyhow::Result<()> {
        if let Some(window) = window.as_ref() {
            self.create_surface_unchecked(window.clone())?;
        }

        let (
            physical_device,
            graphics_queue_family_index
        ) = self.inst.enumerate_physical_devices()?
            .filter(|p| p.supported_extensions().contains(&device_extensions) &&
                p.supported_features().contains(&device_features))
            .filter_map(|p| p.queue_family_properties().iter().enumerate()
                .position(|(i, q)| q.queue_flags.contains(QueueFlags::GRAPHICS) &&
                    (window.is_none() || self.try_surface().is_ok_and(|s| p.surface_support(i as u32, &s).unwrap_or_default())))
                .map(|q| (p, q as u32))
            ).min_by_key(|(p, _)| match p.properties().device_type {
                PhysicalDeviceType::DiscreteGpu => 0,
                PhysicalDeviceType::IntegratedGpu => 1,
                PhysicalDeviceType::VirtualGpu => 2,
                PhysicalDeviceType::Cpu => 3,
                _ => 4
            }).ok_or(RenderError::Unavailable("PhysicalDevice"))?;

        self.physical_device = Some(physical_device);
        self.queue_family_indices = Some(QueueFamilyIndices::new(graphics_queue_family_index));

        Ok(())
    }

    pub fn create_surface(&mut self, window: Arc<Window>) -> anyhow::Result<()> {
        self.set_surface(Surface::from_window(
            self.inst(),
            window
        )?)
    }

    fn create_surface_unchecked(&mut self, window: Arc<Window>) -> anyhow::Result<()> {
        self.surface = Some(Surface::from_window(
            self.inst(),
            window
        )?);

        Ok(())
    }

    pub fn set_surface(&mut self, surface: Arc<Surface>) -> anyhow::Result<()> {
        if self.try_physical_device()?.surface_support(
            self.try_queue_family_indices()?.graphics(),
            surface.as_ref()
        )? {
            self.surface = Some(surface);

            Ok(())
        }
        else {
            Err(RenderError::UnsupportedSurface.into())
        }
    }

    pub fn print_physical_device_info(&self) -> anyhow::Result<()> {
        let physical_device = self.try_physical_device()?;
        let props = physical_device.properties();
        println!(
            "Physical device: `{}` (Driver: `{} {}`, Vulkan API version: {})",
            props.device_name,
            props.driver_name.clone().unwrap_or("Unknown".to_string()),
            props.driver_info.clone().unwrap_or("Unknown".to_string()),
            props.api_version
        );

        Ok(())
    }

    pub fn create_device(
        &mut self,
        device_extensions: DeviceExtensions,
        device_features: DeviceFeatures
    ) -> anyhow::Result<()> {
        let physical_device = self.try_physical_device()?;

        let indices = self.try_queue_family_indices()?;
        let queue_create_infos = vec![
            QueueCreateInfo {
                queue_family_index: indices.graphics(),
                ..Default::default()
            }
        ];
        // if self.surface.is_some() && indices.graphics() != indices.present() {
        //     queue_create_infos.push(
        //         QueueCreateInfo {
        //             queue_family_index: indices.present(),
        //             ..Default::default()
        //         }
        //     );
        // }

        let (device, mut queues) = Device::new(
            physical_device.clone(),
            DeviceCreateInfo {
                queue_create_infos,
                enabled_extensions: device_extensions,
                enabled_features: device_features,
                ..Default::default()
            }
        )?;

        self.device = Some(device);
        self.queue = Some(queues.next().ok_or(RenderError::Unavailable("Queue"))?);

        Ok(())
    }

    pub fn create_swapchain(&mut self, window: Arc<Window>) -> anyhow::Result<()> {
        let caps = self.try_physical_device()?
            .surface_capabilities(self.try_surface()?.as_ref(), Default::default())?;
        
        let dims = window.inner_size();
        let composite_alpha = caps.supported_composite_alpha.into_iter().next().unwrap();
        let image_format = self.try_physical_device()?
            .surface_formats(self.try_surface()?.as_ref(), Default::default())
            .unwrap()[0].0;

        let (swapchain, images) = Swapchain::new(
            self.try_device()?,
            self.try_surface()?,
            SwapchainCreateInfo {
                min_image_count: caps.min_image_count + 1,
                image_format,
                image_extent: dims.into(),
                image_usage: ImageUsage::COLOR_ATTACHMENT,
                composite_alpha,
                clipped: true,
                ..Default::default()
            }
        )?;

        self.swapchain = Some(swapchain);
        self.swapchain_images = Some(images);

        Ok(())
    }

    pub fn recreate_swapchain(&mut self, window: Arc<Window>) -> anyhow::Result<()> {
        let size = window.inner_size();

        let old_swapchain = self.try_swapchain()?;
        let (swapchain, images) = match old_swapchain.recreate(SwapchainCreateInfo {
            image_extent: size.into(),
            ..old_swapchain.create_info()
        }) {
            Ok(s) => s,
            Err(Validated::Error(VulkanError::SurfaceLost)) => {
                self.create_surface(window.clone())?;
                return self.recreate_swapchain(window);
            },
            Err(err) => return Err(anyhow!(err))
        };

        self.swapchain = Some(swapchain);
        self.swapchain_images = Some(images);

        if self.try_swapchain_image_views().is_ok() {
            self.create_image_views_for_swapchain_images()?;
        }
        if self.try_swapchain_framebuffers().is_ok() {
            self.create_framebuffers_for_swapchain_images()?;
        }
        if self.try_render_process().is_ok() {
            self.create_render_process_to_swapchain_images(size.width as u16, size.height as u16)?;
        }

        Ok(())
    }

    pub fn create_image_view(image: Arc<Image>) -> anyhow::Result<Arc<ImageView>> {
        // ImageViewCreateInfo {
        //     view_type: Dim2d,
        //     format: B8G8R8A8_UNORM,
        //     component_mapping: ComponentMapping {
        //         r: Identity,
        //         g: Identity,
        //         b: Identity,
        //         a: Identity
        //     },
        //     subresource_range: ImageSubresourceRange {
        //         aspects: COLOR,
        //         mip_levels: 0..1,
        //         array_layers: 0..1
        //     },
        //     usage: empty(),
        //     sampler_ycbcr_conversion: None
        // }

        ImageView::new(
            image.clone(),
            ImageViewCreateInfo::from_image(image.as_ref())
        ).map_err(|err| anyhow!(err))
    }

    pub fn create_image_views_for_swapchain_images(&mut self) -> anyhow::Result<()> {
        self.swapchain_image_views = {
            let mut image_views = vec![];
            for i in self.try_swapchain_images()? {
                let image_view = match RenderContext::create_image_view(i.clone()) {
                    Ok(i) => i,
                    Err(err) => {
                        return Err(err);
                    }
                };
                image_views.push(image_view);
            }

            Some(image_views)
        };

        Ok(())
    }

    pub fn create_render_process_to_swapchain_images(&mut self, width: u16, height: u16) -> anyhow::Result<()> {
        self.render_process = Some(Arc::new(RenderProcess::new(
            self.try_device()?,
            width,
            height,
            self.try_swapchain()?.image_format()
        )?));

        Ok(())
    }

    pub fn create_framebuffer(render_pass: Arc<RenderPass>, image_view: Arc<ImageView>) -> anyhow::Result<Arc<Framebuffer>> {
        Framebuffer::new(
            render_pass,
            FramebufferCreateInfo {
                attachments: vec![image_view],
                // extent: [0, 0],
                // layers: 1,
                ..Default::default()
            }
        ).map_err(|err| anyhow!(err))
    }

    pub fn create_framebuffers_for_swapchain_images(&mut self) -> anyhow::Result<()> {
        self.swapchain_framebuffers = {
            let mut framebuffers = vec![];
            for i in self.try_swapchain_image_views()? {
                let framebuffer = match RenderContext::create_framebuffer(
                    self.try_render_process()?.render_pass(),
                    i
                ) {
                    Ok(f) => f,
                    Err(err) => {
                        return Err(err);
                    }
                };
                framebuffers.push(framebuffer);
            }

            Some(framebuffers)
        };

        Ok(())
    }

    // pub fn create_command_pool(&mut self) -> anyhow::Result<()> {
    //     self.command_pool = Some(Arc::new(CommandPool::new(
    //         self.try_device()?,
    //         CommandPoolCreateInfo {
    //             flags: CommandPoolCreateFlags::RESET_COMMAND_BUFFER,
    //             queue_family_index: self.try_queue_family_indices()?.graphics(),
    //             ..Default::default()
    //         }
    //     )?));

    //     Ok(())
    // }

    pub fn create_command_buffer_allocator(&mut self) -> anyhow::Result<()> {
        self.command_buffer_allocator = Some(Arc::new(StandardCommandBufferAllocator::new(
            self.try_device()?,
            StandardCommandBufferAllocatorCreateInfo::default()
        )));

        Ok(())
    }

    pub fn create_auto_command_buffer_builder(&self, usage: CommandBufferUsage) -> anyhow::Result<AutoCommandBufferBuilder<PrimaryAutoCommandBuffer>> {
        AutoCommandBufferBuilder::primary(
            self.try_command_buffer_allocator()?,
            self.try_queue_family_indices()?.graphics(),
            usage
        ).map_err(|err| anyhow!(err))
    }

    pub fn create_command_buffers_for_swapchain_framebuffers(&mut self, offsets: Vec<[u32; 3]>) -> anyhow::Result<()> {
        self.swapchain_command_buffers = {
            let mut command_buffers_per_frame = vec![];
            for f in self.try_swapchain_framebuffers()? {
                let mut command_buffers = vec![];
                for (i, o) in offsets.iter().enumerate() {
                    let mut builder = self.create_auto_command_buffer_builder(CommandBufferUsage::MultipleSubmit)?;

                    let render_pass_begin_info = RenderPassBeginInfo {
                        clear_values: vec![Some([0.25, 0.25, 0.25, 1.0].into())],
                        ..RenderPassBeginInfo::framebuffer(f.clone())
                    };
                    // println!("{:?}", render_pass_begin_info);

                    let vertex_buffer = self.try_vertex_buffer_pair()?.clone_device();
                    // let vertex_count = vertex_buffer.len();

                    let index_buffer = self.try_index_buffer_pair()?.clone_device();
                    let index_count = index_buffer.len();

                    let pipeline = self.try_render_process()?.pipeline();
                    let layout = pipeline.layout().clone();
                    
                    const DESCRIPTOR_SET_LAYOUT_INDEX: usize = 0;
                    let descriptor_set_layout = layout.set_layouts().get(DESCRIPTOR_SET_LAYOUT_INDEX).unwrap().clone();
                    let descriptor_set = DescriptorSet::new(
                        self.try_descriptor_set_allocator()?,
                        descriptor_set_layout,
                        [
                            WriteDescriptorSet::buffer(
                                0,
                                self.try_mvp_buffer_pair()?.clone_device()
                            ),
                            // WriteDescriptorSet::buffer(
                            //     1,
                            //     self.try_material_buffer_pair()?.clone_device()
                            // )
                        ],
                        []
                    )?;
                    
                    unsafe {
                        builder
                            .begin_render_pass(
                                render_pass_begin_info,
                                SubpassBeginInfo {
                                    contents: SubpassContents::Inline,
                                    ..Default::default()
                                }
                            )?
                            .bind_pipeline_graphics(pipeline.clone())?
                            .bind_vertex_buffers(0, vertex_buffer.clone())?
                            .bind_descriptor_sets(
                                PipelineBindPoint::Graphics,
                                layout.clone(),
                                0,
                                descriptor_set
                            )?
                            .bind_index_buffer(index_buffer)?
                            .push_constants(
                                layout,
                                0,
                                (*self.try_material_buffer_pair()?.clone_host().read()?).clone()
                            )?
                            .draw_indexed(o[2],
                                1,
                                o[1],
                                o[0] as i32,
                                0
                            )?
                            .end_render_pass(Default::default())?;
                    }

                    command_buffers.push(builder.build()?);
                }
                
                command_buffers_per_frame.push(command_buffers);
            }

            Some(command_buffers_per_frame)
        };

        Ok(())
    }

    pub fn create_frames_in_flight_for_swapchain(&mut self) -> anyhow::Result<()> {
        self.frames_in_flight = Some(Rc::new(RefCell::new(
            FramesInFlight::new(self.try_swapchain()?.image_count() as usize)
        )));

        Ok(())
    }

    pub fn create_memory_allocator(&mut self) -> anyhow::Result<()> {
        self.memory_allocator = Some(Arc::new(StandardMemoryAllocator::new_default(
            self.try_device()?
        )));

        Ok(())
    }

    pub fn create_descriptor_set_allocator(&mut self) -> anyhow::Result<()> {
        self.descriptor_set_allocator = Some(Arc::new(StandardDescriptorSetAllocator::new(
            self.try_device()?,
            StandardDescriptorSetAllocatorCreateInfo::default()
        )));

        Ok(())
    }

    pub fn create_vertex_buffer_pair(&mut self, len: u64) -> anyhow::Result<()> {
        let host_vertex_buffer = Buffer::new_slice(
            self.try_memory_allocator()?,
            BufferCreateInfo {
                usage: BufferUsage::TRANSFER_SRC,
                ..Default::default()
            },
            AllocationCreateInfo {
                memory_type_filter: MemoryTypeFilter::PREFER_HOST | MemoryTypeFilter::HOST_SEQUENTIAL_WRITE,
                ..Default::default()
            },
            len
        )?;

        let device_vertex_buffer = Buffer::new_slice(
            self.try_memory_allocator()?,
            BufferCreateInfo {
                usage: BufferUsage::TRANSFER_DST | BufferUsage::VERTEX_BUFFER,
                ..Default::default()
            },
            AllocationCreateInfo {
                memory_type_filter: MemoryTypeFilter::PREFER_DEVICE,
                ..Default::default()
            },
            len
        )?;

        let buffer_pair = BufferPair::new(
            self.weak_self(),
            host_vertex_buffer.clone(),
            device_vertex_buffer
        );

        self.vertex_buffer_pair = Some(buffer_pair);

        Ok(())
    }

    pub fn create_material_buffer_pair(&mut self) -> anyhow::Result<()> {
        let host_material_buffer = Buffer::new_sized(
            self.try_memory_allocator()?,
            BufferCreateInfo {
                usage: BufferUsage::TRANSFER_SRC,
                ..Default::default()
            },
            AllocationCreateInfo {
                memory_type_filter: MemoryTypeFilter::PREFER_HOST | MemoryTypeFilter::HOST_SEQUENTIAL_WRITE,
                ..Default::default()
            }
        )?;

        let device_material_buffer = Buffer::new_sized(
            self.try_memory_allocator()?,
            BufferCreateInfo {
                usage: BufferUsage::TRANSFER_DST | BufferUsage::UNIFORM_BUFFER,
                ..Default::default()
            },
            AllocationCreateInfo {
                memory_type_filter: MemoryTypeFilter::PREFER_DEVICE,
                ..Default::default()
            }
        )?;

        let buffer_pair = BufferPair::new(
            self.weak_self(),
            host_material_buffer.clone(),
            device_material_buffer
        );

        self.material_buffer_pair = Some(buffer_pair);

        Ok(())
    }

    pub fn create_index_buffer_pair(&mut self, len: u64) -> anyhow::Result<()> {
        let host_index_buffer = Buffer::new_slice(
            self.try_memory_allocator()?,
            BufferCreateInfo {
                usage: BufferUsage::TRANSFER_SRC,
                ..Default::default()
            },
            AllocationCreateInfo {
                memory_type_filter: MemoryTypeFilter::PREFER_HOST | MemoryTypeFilter::HOST_SEQUENTIAL_WRITE,
                ..Default::default()
            },
            len
        )?;

        let device_index_buffer = Buffer::new_slice(
            self.try_memory_allocator()?,
            BufferCreateInfo {
                usage: BufferUsage::TRANSFER_DST | BufferUsage::INDEX_BUFFER,
                ..Default::default()
            },
            AllocationCreateInfo {
                memory_type_filter: MemoryTypeFilter::PREFER_DEVICE,
                ..Default::default()
            },
            len
        )?;

        let buffer_pair = BufferPair::new(
            self.weak_self(),
            host_index_buffer.clone(),
            device_index_buffer
        );

        self.index_buffer_pair = Some(buffer_pair);

        Ok(())
    }

    pub fn create_mvp_buffer_pair(&mut self) -> anyhow::Result<()> {
        let host_mvp_buffer = Buffer::new_sized(
            self.try_memory_allocator()?,
            BufferCreateInfo {
                usage: BufferUsage::TRANSFER_SRC,
                ..Default::default()
            },
            AllocationCreateInfo {
                memory_type_filter: MemoryTypeFilter::PREFER_HOST | MemoryTypeFilter::HOST_SEQUENTIAL_WRITE,
                ..Default::default()
            }
        )?;

        let device_mvp_buffer = Buffer::new_sized(
            self.try_memory_allocator()?,
            BufferCreateInfo {
                usage: BufferUsage::TRANSFER_DST | BufferUsage::UNIFORM_BUFFER,
                ..Default::default()
            },
            AllocationCreateInfo {
                memory_type_filter: MemoryTypeFilter::PREFER_DEVICE,
                ..Default::default()
            }
        )?;

        let buffer_pair = BufferPair::new(
            self.weak_self(),
            host_mvp_buffer,
            device_mvp_buffer
        );

        self.mvp_buffer_pair = Some(buffer_pair);

        Ok(())
    }

    pub fn render(&mut self) -> anyhow::Result<()> {
        let (image_index, suboptimal, acquire_future) =
            match swapchain::acquire_next_image(self.try_swapchain()?, None) {
                Ok(r) => r,
                Err(Validated::Error(VulkanError::OutOfDate)) => return Err(RenderError::SwapchainOutOfDate.into()),
                Err(err) => return Err(err.into())
            };

        if suboptimal {
            return Err(RenderError::SwapchainOutOfDate.into());
        }

        let device = self.try_device()?;
        let frames_in_flight = self.try_frames_in_flight()?;

        // println!("Acquired image index: {}", image_index);
        if let Some(future) = frames_in_flight.borrow_mut().set_index_and_get(image_index as usize) {
            // println!("Waiting future index: {}", image_index);
            future.wait(None)?;
        }

        // println!("Previous future index: {}", frames_in_flight.borrow().previous_index);
        let previous_future = match frames_in_flight.borrow().get_previous() {
            Some(f) => {
                // f.wait(None)?;

                f.boxed()
            },
            None => {
                let mut now = sync::now(device);
                now.cleanup_finished();

                // println!("New future created");
                
                now.boxed()
            }
        };

        let queue = self.try_queue()?;

        let mut future = previous_future
            .join(acquire_future).boxed();
        
        for c in self.try_swapchain_command_buffers()?[image_index as usize].iter() {
            future = future
                .then_execute(queue.clone(), c.clone())?.boxed();
        }

        let future = future
            .then_swapchain_present(
                self.try_queue()?,
                SwapchainPresentInfo::swapchain_image_index(self.try_swapchain()?, image_index)
            ).boxed()
            .then_signal_fence_and_flush()?;

        frames_in_flight.borrow_mut().set(image_index as usize, Arc::new(future));
        frames_in_flight.borrow_mut().set_previous_index(image_index as usize);

        Ok(())
    }
}

#[allow(unused)]
struct RenderProcess {
    shader: SimpleShader,
    pipeline: Arc<GraphicsPipeline>,
    render_pass: Arc<RenderPass>
}

impl RenderProcess {
    fn new<T: Into<f32> + Into<u32> + Copy>(device: Arc<Device>, width: T, height: T, format: Format) -> anyhow::Result<Self> {
        let shader = SimpleShader::load(device.clone())?;

        let vs = shader.vs_entry_point()?;
        let fs = shader.fs_entry_point()?;

        let vertex_input_state = SimpleVertex::per_vertex().definition(&vs)?;
        // println!("{:?}", vertex_input_state);

        let stages = [
            PipelineShaderStageCreateInfo::new(vs),
            PipelineShaderStageCreateInfo::new(fs)
        ].into_iter().collect();

        let layout_create_info = PipelineLayoutCreateInfo {
            push_constant_ranges: vec![PushConstantRange {
                stages: ShaderStages::VERTEX,
                size: size_of::<SimpleMaterial>() as u32,
                ..Default::default()
            }],
            ..PipelineDescriptorSetLayoutCreateInfo::from_stages(&stages)
            .into_pipeline_layout_create_info(device.clone())?
        };
        // println!("{:?}", layout_create_info);
        let layout = PipelineLayout::new(
            device.clone(),
            layout_create_info
            // PipelineLayoutCreateInfo::default()
        )?;

        let render_pass = vulkano::single_pass_renderpass!(
            device.clone(),
            attachments: {
                color: {
                    format: format,
                    samples: 1,
                    load_op: Clear,
                    store_op: Store
                }
            },
            pass: {
                color: [color],
                depth_stencil: {}
            }
        )?;

        // let subpass = Subpass::from(render_pass.clone(), 0)
        //     .ok_or(RenderError::SubpassIdOutOfBound { id: 0 })?;
        let subpass = render_pass.clone().first_subpass();

        let pipeline = GraphicsPipeline::new(
            device,
            None,
            GraphicsPipelineCreateInfo {
                stages,
                input_assembly_state: Some(InputAssemblyState {
                    topology: PrimitiveTopology::LineList,
                    ..Default::default()
                }),
                vertex_input_state: Some(vertex_input_state),
                rasterization_state: Some(RasterizationState {
                    cull_mode: CullMode::None,
                    front_face: FrontFace::Clockwise,
                    polygon_mode: PolygonMode::Fill,
                    ..Default::default()
                }),
                multisample_state: Some(MultisampleState {
                    rasterization_samples: SampleCount::Sample1,
                    ..Default::default()
                }),
                color_blend_state: Some(ColorBlendState::with_attachment_states(
                    subpass.num_color_attachments(),
                    ColorBlendAttachmentState::default(),
                )),
                viewport_state: Some(ViewportState {
                    viewports: [Viewport {
                        offset: [0.0, 0.0],
                        extent: [width.into(), height.into()],
                        depth_range: 0.0..=1.0
                    }].into_iter().collect(),
                    scissors: [Scissor {
                        offset: [0, 0],
                        extent: [width.into(), height.into()],
                        ..Default::default()
                    }].into_iter().collect(),
                    ..Default::default()
                }),
                subpass: Some(subpass.into()),
                ..GraphicsPipelineCreateInfo::layout(layout)
            }
        )?;

        Ok(Self {
            shader,
            pipeline,
            render_pass
        })
    }

    fn render_pass(&self) -> Arc<RenderPass> {
        self.render_pass.clone()
    }
    fn pipeline(&self) -> Arc<GraphicsPipeline> {
        self.pipeline.clone()
    }
}

pub struct Renderer {
    ctx: Rc<RefCell<RenderContext>>,
    fps_thread: Option<JoinHandle<()>>,
    fps: Arc<AtomicU32>,
    frame_count: Arc<AtomicU32>
}

impl Renderer {
    pub fn new(
        enabled_extensions: Option<InstanceExtensions>,
        enabled_layers: Option<Vec<String>>
    ) -> anyhow::Result<Self> {
        Ok(Self {
            ctx: RenderContext::new(
                enabled_extensions.unwrap_or(InstanceExtensions {
                    khr_surface: true,
                    ..InstanceExtensions::empty()
                }),
                enabled_layers.unwrap_or(vec![])
            )?,
            fps_thread: None,
            fps: Arc::new(AtomicU32::new(0)),
            frame_count: Arc::new(AtomicU32::new(0))
        })
    }

    pub fn ctx(&self) -> Rc<RefCell<RenderContext>> {
        self.ctx.clone()
    }
    pub fn unsafe_ctx(&self) -> &mut RenderContext {
        unsafe { &mut *self.ctx.as_ptr() }
    }

    pub fn start_fps_thread(&mut self) {
        let fps = self.fps.clone();
        let frame_count = self.frame_count.clone();

        let func = move || loop {
            let count = frame_count.swap(0, Ordering::Relaxed);
            fps.store(count, Ordering::Relaxed);

            thread::sleep(Duration::from_secs(1));
        };
        self.fps_thread = Some(thread::spawn(func));
    }

    pub fn fps(&self) -> u32 {
        self.fps.load(Ordering::Relaxed)
    }

    pub fn inc_frame_count(&self) {
        self.frame_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn get_platform_surface_inst_extensions(raw_window_handle: &RawWindowHandle) -> InstanceExtensions {
        match raw_window_handle {
            RawWindowHandle::Win32(_) |
            RawWindowHandle::WinRt(_) => InstanceExtensions { khr_win32_surface: true, ..InstanceExtensions::empty() },
            RawWindowHandle::Xcb(_) => InstanceExtensions { khr_xcb_surface: true, ..InstanceExtensions::empty() },
            RawWindowHandle::Xlib(_) => InstanceExtensions { khr_xlib_surface: true, ..InstanceExtensions::empty() },
            RawWindowHandle::Wayland(_) => InstanceExtensions { khr_wayland_surface: true, ..InstanceExtensions::empty() },
            RawWindowHandle::AppKit(_) => InstanceExtensions { ext_metal_surface: true, ..InstanceExtensions::empty() },
            RawWindowHandle::UiKit(_) => InstanceExtensions { mvk_ios_surface: true, ..InstanceExtensions::empty() },
            RawWindowHandle::AndroidNdk(_) => InstanceExtensions { khr_android_surface: true, ..InstanceExtensions::empty() },
            _ => InstanceExtensions::empty()
        }
    }
}