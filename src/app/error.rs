use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("The window has not been created")]
    WindowHasNotBeenCreated,
    #[error("The renderer has not been created")]
    RendererHasNotBeenCreated,
    #[error("Unknown")]
    Unknown
}