use crate::error::AssetError;
use crate::AssetServer;
use mod_loader::overlay::AssetOverlay;

impl AssetServer {
    pub fn reload_overlay(&mut self, new_overlay: AssetOverlay) -> Result<(), AssetError> {
        self.overlay = Some(new_overlay);
        Ok(())
    }

    pub fn clear_overlay(&mut self) {
        self.overlay = None;
    }

    pub fn has_overlay(&self) -> bool {
        self.overlay.is_some()
    }
}
