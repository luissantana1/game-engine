use thiserror::Error;

#[derive(Error, Debug)]
pub enum EcsError {
    #[error("entity {0} not found")]
    EntityNotFound(u64),
    #[error("component type not found on entity {0}")]
    ComponentNotFound(u64),
}
