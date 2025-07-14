vulkano_shaders::shader! {
    ty: "vertex",
    src: r"
        #version 460

        layout(location = 0) in vec3 position;
        // layout(location = 1) in vec2 in_tex_cord;
        
        layout(location = 0) out vec4 out_tex_cord;

        layout(set = 0, binding = 0) uniform Mvp {
            mat4 model;
            mat4 view;
            mat4 projection;
        } mvp;

        void main() {
            gl_Position = mvp.projection * mvp.view * mvp.model * vec4(position, 1.0);

            vec3 np = normalize(position);
            out_tex_cord = vec4(
                max(np.x, 0),
                max(np.y, 0),
                max(np.z, 0),
                1.0
            );
        }
    "
}