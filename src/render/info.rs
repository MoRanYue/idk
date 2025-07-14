use std::cell::RefCell;
use std::fmt::{self, Debug, Display, Formatter};
use nalgebra::{Point3, Scale3};
use nalgebra_glm::{Mat4, Vec3};
use vulkano::buffer::BufferContents;
use vulkano::pipeline::graphics::vertex_input::Vertex;

pub type PrimTMat<T, const R: usize, const C: usize> = [[T; C]; R];

pub type PrimTMat4<T> = PrimTMat<T, 4, 4>;

pub type PrimMat4 = PrimTMat4<f32>;

pub type PrimTVec<T, const N: usize> = [T; N];

pub type PrimTVec2<T> = PrimTVec<T, 2>;
pub type PrimTVec3<T> = PrimTVec<T, 3>;
pub type PrimTVec4<T> = PrimTVec<T, 4>;

pub type PrimVec2 = PrimTVec2<f32>;
pub type PrimVec3 = PrimTVec3<f32>;
pub type PrimVec4 = PrimTVec4<f32>;

#[derive(BufferContents, Vertex, Debug, Clone)]
#[repr(C)]
pub struct SimpleVertex {
    #[format(R32G32B32_SFLOAT)]
    pub position: PrimVec3
}

impl From<PrimVec3> for SimpleVertex {
    fn from(value: PrimVec3) -> Self {
        Self { position: value }
    }
}
impl From<Position> for SimpleVertex {
    fn from(value: Position) -> Self {
        Self { position: value.into() }
    }
}

#[derive(BufferContents, Debug, Clone, Default, PartialEq)]
#[repr(C)]
pub struct SimpleMaterial {
    pub color: PrimVec3
}

impl From<PrimVec3> for SimpleMaterial {
    fn from(value: PrimVec3) -> Self {
        Self { color: value }
    }
}

#[derive(BufferContents, Debug, Clone, Default)]
#[repr(C)]
pub struct Mvp {
    pub model: PrimMat4,
    pub view: PrimMat4,
    pub projection: PrimMat4
}

impl Mvp {
    pub fn new<T: Into<PrimMat4>>(
        model: T,
        view: T,
        project: T
    ) -> Self {
        Self {
            model: model.into(),
            view: view.into(),
            projection: project.into()
        }
    }
}

impl Display for Mvp {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let stringify = |mat: PrimMat4| {
            mat.iter().map(|c| {
                format!("[{}]\n",
                    c.iter().map(|n| format!(" {} ", n.to_string())).collect::<String>())
            }).collect::<String>()
        };

        f.write_fmt(format_args!(r"Mvp
    model

{}
    view

{}
    projection

{}
", stringify(self.model), stringify(self.view), stringify(self.projection)))
    }
}

pub type Position = Point3<f32>;
pub type Rotation = Vec3;
pub type Scale = Scale3<f32>;

#[derive(Debug, Clone)]
pub struct Transform {
    pub position: Position,
    pub rotation: Rotation,
    pub scale: Scale
}

impl Transform {
    pub fn identity() -> Self {
        Self {
            position: Position::origin(),
            rotation: Rotation::zeros(),
            scale: Scale::identity()
        }
    }

    pub fn translate_mat(&self) -> Mat4 {
        Mat4::new_translation(&self.position.coords)
    }
    pub fn rotation_mat(&self) -> Mat4 {
        Mat4::new_rotation(self.rotation)
    }
    pub fn scale_mat(&self) -> Mat4 {
        self.scale.to_homogeneous()
    }
    pub fn model_mat(&self) -> Mat4 {
        self.translate_mat() * self.rotation_mat() * self.scale_mat()
    }
}

pub trait SceneObject: Debug {
    fn transform(&self) -> &RefCell<Transform>;
    fn name(&self) -> Option<&String>;
}

pub trait Actor: SceneObject {
    fn vertices(&self) -> Vec<SimpleVertex>;
    fn indices(&self) -> Vec<u32>;
}

#[derive(Debug)]
pub struct PrimitiveActor {
    transform: RefCell<Transform>,
    vertices: Vec<SimpleVertex>,
    indices: Vec<u32>,
    name: Option<String>
}

impl PrimitiveActor {
    pub fn new(
        transform: Transform,
        vertices: Vec<SimpleVertex>,
        indices: Vec<u32>,
        name: Option<String>
    ) -> Self {
        Self {
            transform: RefCell::new(transform),
            vertices,
            indices,
            name
        }
    }

    pub fn square(transform: Transform, width: f32, name: Option<String>) -> Self {
        let vertices = vec![
            SimpleVertex::from(Position::from_slice(&[-1.0, 1.0, 0.0]) * width),
            SimpleVertex::from(Position::from_slice(&[1.0, 1.0, 0.0]) * width),
            SimpleVertex::from(Position::from_slice(&[1.0, -1.0, 0.0]) * width),
            SimpleVertex::from(Position::from_slice(&[-1.0, -1.0, 0.0]) * width)
        ];
        let indices = vec![
            0, 1, 3,
            1, 2, 3
        ];

        Self::new(transform, vertices, indices, name)
    }

    pub fn boxed(self) -> Box<dyn Actor> {
        Box::new(self)
    }
}

impl SceneObject for PrimitiveActor {
    fn transform(&self) -> &RefCell<Transform> {
        &self.transform
    }

    fn name(&self) -> Option<&String> {
        self.name.as_ref()
    }
}
impl Actor for PrimitiveActor {
    fn vertices(&self) -> Vec<SimpleVertex> {
        self.vertices.clone()
    }
    
    fn indices(&self) -> Vec<u32> {
        self.indices.clone()
    }
}

#[derive(Debug)]
pub enum Projection {
    Orthographic,
    Perspective {
        fov: f32
    }
}

#[derive(Debug)]
pub struct Camera {
    transform: RefCell<Transform>,
    pub size: PrimVec2,
    pub projection: Projection,
    name: Option<String>
}

impl Camera {
    pub fn new(
        transform: Transform,
        size: PrimVec2,
        projection: Projection,
        name: Option<String>
    ) -> Self {
        println!("{:?}", transform);
        Self {
            transform: RefCell::new(transform),
            size,
            projection,
            name
        }
    }

    pub fn view_mat(&self) -> Mat4 {
        let transform = self.transform.borrow();
        transform.rotation_mat().transpose() * transform.translate_mat()
    }
    pub fn projection_mat(&self) -> Mat4 {
        match self.projection {
            Projection::Orthographic => Mat4::new_orthographic(
                0.0,
                self.size[0],
                self.size[1],
                0.0,
                -1.0,
                1.0
            ),
            Projection::Perspective { fov } => Mat4::new_perspective(
                self.size[0] / self.size[1],
                fov,
                -1.0,
                1.0
            )
        }
    }
}

impl SceneObject for Camera {
    fn transform(&self) -> &RefCell<Transform> {
        &self.transform
    }

    fn name(&self) -> Option<&String> {
        self.name.as_ref()
    }
}