use thiserror::Error;

#[derive(Error, Debug)]
pub enum RenderError {
    #[error("This swapchain is out of date")]
    SwapchainOutOfDate,
    #[error("Failed to pack subpass because of the ID {id} is out of bound")]
    SubpassIdOutOfBound { id: u32 },
    #[error("This surface is unsupported")]
    UnsupportedSurface,
    #[error("{0} has not been created yet")]
    NotCreated(&'static str),
    #[error("No available {0} is found")]
    Unavailable(&'static str),
    #[error(transparent)]
    Other(#[from] anyhow::Error)
}