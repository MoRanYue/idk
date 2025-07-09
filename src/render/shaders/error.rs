use thiserror::Error;

#[derive(Error, Debug)]
pub enum ShaderError {
    #[error("Failed to use `{name}` as an entry point")]
    InvalidEntryPoint { name: String }
}