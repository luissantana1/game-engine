use thiserror::Error;

#[derive(Error, Debug)]
pub enum ModError {
    #[error("failed to parse mod manifest: {0}")]
    ManifestParse(String),
    #[error("mod not found: {0}")]
    ModNotFound(String),
    #[error("asset path traversal detected: {0}")]
    PathTraversal(String),
}
