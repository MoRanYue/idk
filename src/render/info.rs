use std::cell::RefCell;
use std::fmt::{self, Debug, Display, Formatter};
use nalgebra::{Point3, Scale3, Unit, UnitQuaternion};
use nalgebra_glm::{Mat3, Mat4, Vec2, Vec3};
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

pub fn prim_mat_to_string<T: ToString, const R: usize, const C: usize>(mat: PrimTMat<T, R, C>) -> String {
    let mat: PrimTMat<T, R, C> = mat.into();
    mat.iter().map(|c| {
        format!("[{}]\n",
            c.iter().map(|n| format!(" {} ", n.to_string())).collect::<String>())
    }).collect::<String>()
}

impl Display for Mvp {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!(r"Mvp
    model

{}
    view

{}
    projection

{}
", prim_mat_to_string(self.model), prim_mat_to_string(self.view), prim_mat_to_string(self.projection)))
    }
}

pub type Position = Point3<f32>;
pub type Rotation = UnitQuaternion<f32>;
pub type Scale = Scale3<f32>;

#[derive(Debug, Clone)]
pub struct Transform {
    pub position: Position,
    pub rotation: Rotation,
    pub scale: Scale
}

impl Display for Transform {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!(r"Mvp
    position
{}
    rotation
{}
    scale
{}
",
            self.position.coords,
            self.rotation,
            self.scale
        ))
    }
}

impl Transform {
    pub fn identity() -> Self {
        Self {
            position: Position::origin(),
            rotation: Rotation::identity(),
            scale: Scale::identity()
        }
    }

    // pub fn rodrigues_rotation(axis: Vec3, angle: f32) -> Mat4 {
    //     let k = Unit::new_normalize(axis);

    //     let k_vec = k.into_inner();
    //     let k_cross_mat = k_vec.cross_matrix();

    //     let k_2 = k_cross_mat * k_cross_mat;

    //     let (sin, cos) = angle.sin_cos();

    //     (
    //         Mat3::identity() +
    //             sin * k_cross_mat +
    //             (1.0 - cos) * k_2
    //     ).to_homogeneous()
    // }
    pub fn rotate_around_axis(&mut self, axis: Vec3, angle: f32) {
        let axis_unit = Unit::new_normalize(axis);
        let quat = UnitQuaternion::from_axis_angle(&axis_unit, angle);
        self.rotation = quat * self.rotation;
    }

    pub fn translate_mat(&self) -> Mat4 {
        Mat4::new_translation(&self.position.coords)
    }
    pub fn rotation_mat(&self) -> Mat4 {
        self.rotation.to_homogeneous()
    }
    pub fn scale_mat(&self) -> Mat4 {
        self.scale.to_homogeneous()
    }
    pub fn model_mat(&self) -> Mat4 {
        self.translate_mat() * self.rotation_mat() * self.scale_mat()
    }
    pub fn right_vec(&self) -> Vec3 {
        -self.rotation_mat().column(0).xyz()
    }
    pub fn forward_vec(&self) -> Vec3 {
        self.rotation_mat().column(1).xyz()
    }
    pub fn up_vec(&self) -> Vec3 {
        self.rotation_mat().column(2).xyz()
    }
}

pub trait SceneObject: Debug {
    fn transform(&self) -> &RefCell<Transform>;
    fn unsafe_transform(&self) -> &mut Transform {
        unsafe { &mut *self.transform().as_ptr() }
    }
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

    pub fn cube(transform: Transform, size: Vec3, name: Option<String>) -> Self {
        let size = size * 0.5;
        let vertices = vec![
            SimpleVertex::from(Position::from_slice(&[-size.x, size.y, size.z])),
            SimpleVertex::from(Position::from_slice(&[size.x, size.y, size.z])),
            SimpleVertex::from(Position::from_slice(&[size.x, -size.y, size.z])),
            SimpleVertex::from(Position::from_slice(&[-size.x, -size.y, size.z])),
            SimpleVertex::from(Position::from_slice(&[-size.x, size.y, -size.z])),
            SimpleVertex::from(Position::from_slice(&[size.x, size.y, -size.z])),
            SimpleVertex::from(Position::from_slice(&[size.x, -size.y, -size.z])),
            SimpleVertex::from(Position::from_slice(&[-size.x, -size.y, -size.z])),
        ];
        let indices = vec![
            0, 1, 2,
            3, 0, 2,
            4, 5, 6,
            7, 4, 6,
            0, 3, 7,
            4, 0, 7,
            1, 0, 4,
            5, 1, 4,
            2, 1, 5,
            6, 2, 5,
            3, 2, 6,
            7, 3, 6
        ];

        Self::new(transform, vertices, indices, name)
    }

    pub fn cube_line(transform: Transform, size: Vec3, name: Option<String>) -> Self {
        let size = size * 0.5;
        let vertices = vec![
            SimpleVertex::from(Position::from_slice(&[-size.x, size.y, size.z])),
            SimpleVertex::from(Position::from_slice(&[size.x, size.y, size.z])),
            SimpleVertex::from(Position::from_slice(&[size.x, -size.y, size.z])),
            SimpleVertex::from(Position::from_slice(&[-size.x, -size.y, size.z])),
            SimpleVertex::from(Position::from_slice(&[-size.x, size.y, -size.z])),
            SimpleVertex::from(Position::from_slice(&[size.x, size.y, -size.z])),
            SimpleVertex::from(Position::from_slice(&[size.x, -size.y, -size.z])),
            SimpleVertex::from(Position::from_slice(&[-size.x, -size.y, -size.z])),
        ];
        let indices = vec![
            0, 1,
            1, 2,
            2, 3,
            3, 0,
            0, 4,
            1, 5,
            2, 6,
            3, 7,
            4, 5,
            5, 6,
            6, 7,
            7, 4
        ];

        Self::new(transform, vertices, indices, name)
    }

    pub fn rectangle(transform: Transform, size: Vec2, name: Option<String>) -> Self {
        let size = size * 0.5;
        let vertices = vec![
            SimpleVertex::from(Position::from_slice(&[-size.x, size.y, 0.0])),
            SimpleVertex::from(Position::from_slice(&[size.x, size.y, 0.0])),
            SimpleVertex::from(Position::from_slice(&[size.x, -size.y, 0.0])),
            SimpleVertex::from(Position::from_slice(&[-size.x, -size.y, 0.0]))
        ];
        let indices = vec![
            0, 1, 2,
            3, 0, 2
        ];

        Self::new(transform, vertices, indices, name)
    }

    pub fn square(transform: Transform, width: f32, name: Option<String>) -> Self {
        Self::rectangle(transform, Vec2::from_element(width), name)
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
        (transform.translate_mat() * transform.rotation_mat()).try_inverse().unwrap()
    }
    pub fn projection_mat(&self) -> Mat4 {
        let mut projection = match self.projection {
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
        };

        projection[(1, 1)] *= -1.0;

        projection * Mat4::new(
            1.0, 0.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, -1.0, 0.0, 0.0,
            0.0, 0.0, 0.0, 1.0
        )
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