mod vs;
mod fs;

use std::sync::Arc;
use vulkano::shader::ShaderModule;
use vulkano::device::Device;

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

    pub fn vs(&self) -> Arc<ShaderModule> {
        self.vs.clone()
    }
    pub fn fs(&self) -> Arc<ShaderModule> {
        self.fs.clone()
    }
}