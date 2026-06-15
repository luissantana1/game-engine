use thiserror::Error;

#[derive(Error, Debug)]
pub enum AssetError {
    #[error("asset not found: {0}")]
    NotFound(String),
    #[error("failed to load asset: {0}")]
    LoadFailed(String),
    #[error("unsupported format: {0}")]
    UnsupportedFormat(String),
}
