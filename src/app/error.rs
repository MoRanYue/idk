use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("{0} has not been created yet")]
    NotCreated(&'static str),
    #[error("{0} is now using by others")]
    ReferenceIsUsing(&'static str),
    #[error(transparent)]
    Other(#[from] anyhow::Error)
}