use vulkano::buffer::BufferContents;

#[derive(BufferContents, Clone)]
#[repr(C)]
pub struct SimpleMaterial {
    color: [f32; 3]
}

impl From<[f32; 3]> for SimpleMaterial {
    fn from(value: [f32; 3]) -> Self {
        Self { color: value }
    }
}