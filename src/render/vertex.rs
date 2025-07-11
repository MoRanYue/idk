use vulkano::buffer::BufferContents;
use vulkano::pipeline::graphics::vertex_input::{Vertex, VertexDefinition};

#[derive(BufferContents, Vertex)]
#[repr(C)]
pub struct SimpleVertex {
    #[format(R32G32_SFLOAT)]
    pos: [f32; 2]
}

impl From<[f32; 2]> for SimpleVertex {
    fn from(value: [f32; 2]) -> Self {
        SimpleVertex { pos: value }
    }
}