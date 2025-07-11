use thiserror::Error;

#[derive(Error, Debug)]
pub enum RenderError {
    #[error("Failed to create a renderer, is there an available Vulkan library?")]
    UnavailableVulkanLibrary,
    #[error("A valid physical device does not exist")]
    UnavailablePhysicalDevice,
    #[error("The device does not exist, has it created?")]
    DeviceNotFound,
    #[error("A queue does not exist")]
    UnavailableQueue,
    #[error("A surface does not exist")]
    UnavailableSurface,
    #[error("A swapchain does not exist")]
    SwapchainNotFound,
    #[error("The swapchain is out of date")]
    SwapchainOutOfDate,
    #[error("Image views for the images of swapchain have not been created")]
    SwapchainImageViewsHaveNotBeenCreated,
    #[error("Framebuffers for the images of swapchain have not been created")]
    SwapchainFramebuffersHaveNotBeenCreated,
    #[error("Command buffers for the framebuffers of swapchain images have not been created")]
    SwapchainCommandBuffersHaveNotBeenCreated,
    #[error("Failed to pack subpass because of the ID {id} is out of bound")]
    SubpassIdOutOfBound { id: u32 },
    #[error("A render process does not exist")]
    RenderProcessNotFound,
    #[error("A memory allocator has not been created")]
    MemoryAllocatorHasNotBeenCreated,
    #[error("A command allocator has not been created")]
    CommandAllocatorHasNotBeenCreated,
    #[error("The surface is unsupported")]
    UnsupportedSurface,
    #[error("Frame index `{index}` is out of bound")]
    FrameIndexOutOfBound { index: usize },
    #[error("Frames in flight has not been created")]
    FramesInFlightHasNotBeenCreated,
    #[error("The vertex buffer is not found")]
    VertexBufferNotFound
}