vulkano_shaders::shader! {
    ty: "fragment",
    src: r"
        #version 460

        layout(location = 0) in vec4 tex_cord;

        layout(location = 0) out vec4 out_color;

        // layout(set = 1, binding = 0) uniform sampler2D Sampler;

        layout(push_constant) uniform PushConstant {
            vec3 color;
        } pc;

        void main() {
            out_color = vec4(pc.color, 1.0);
            // out_color = vec4(pc.color, 1.0) * texture(Sampler, tex_cord);
        }
    "
}