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
    #[error("`ImageView`s for the images of swapchain have not been created")]
    SwapchainImageViewsHaveNotBeenCreated,
    #[error("`Framebuffers`s for the images of swapchain have not been created")]
    SwapchainFramebuffersHaveNotBeenCreated,
    #[error("Failed to pack subpass because of the ID {id} is out of bound")]
    SubpassIdOutOfBound { id: u32 },
    #[error("A render process does not exist")]
    RenderProcessNotFound
}