use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("{0} has not been created yet")]
    NotCreated(&'static str),
    #[error("There is something else using this reference")]
    ReferenceIsUsingByOthers,
    #[error(transparent)]
    Other(#[from] anyhow::Error)
}