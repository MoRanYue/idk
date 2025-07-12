vulkano_shaders::shader! {
    ty: "fragment",
    src: r"
        #version 460

        layout(location = 0) out vec4 out_color;

        layout(set = 0, binding = 0) uniform SimpleMaterial {
            vec3 color;
        } material;

        void main() {
            out_color = vec4(material.color, 1.0);
        }
    "
}