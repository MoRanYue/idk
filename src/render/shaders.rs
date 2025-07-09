mod vs;
mod fs;
pub mod error;

use std::sync::Arc;
use vulkano::shader::{EntryPoint, ShaderModule};
use vulkano::device::Device;
use error::ShaderError;

pub struct SimpleShader {
    vs: Arc<ShaderModule>,
    fs: Arc<ShaderModule>
}

impl SimpleShader {
    pub fn load(device: Arc<Device>) -> anyhow::Result<Self> {
        Ok(Self {
            vs: vs::load(device.clone())?,
            fs: fs::load(device)?
        })
    }
    
    pub fn vs_entry_point(&self) -> anyhow::Result<EntryPoint> {
        Ok(self.vs().entry_point("main").ok_or(ShaderError::InvalidEntryPoint { name: "main".to_string() })?)
    }
    pub fn fs_entry_point(&self) -> anyhow::Result<EntryPoint> {
        Ok(self.fs().entry_point("main").ok_or(ShaderError::InvalidEntryPoint { name: "main".to_string() })?)
    }


    pub fn vs(&self) -> Arc<ShaderModule> {
        self.vs.clone()
    }
    pub fn fs(&self) -> Arc<ShaderModule> {
        self.fs.clone()
    }
}