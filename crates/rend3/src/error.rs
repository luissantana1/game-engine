use thiserror::Error;

#[derive(Error, Debug)]
pub enum RenderError {
    #[error("failed to initialize rendering backend: {0}")]
    InitFailed(String),
    #[error("GPU out of memory")]
    OutOfMemory,
    #[error("device lost")]
    DeviceLost,
    #[error("shader compilation failed: {0}")]
    ShaderCompile(String),
    #[error("resource not found: {0}")]
    ResourceNotFound(String),
}
