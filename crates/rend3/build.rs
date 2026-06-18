use std::path::Path;

fn stage_for_shader(name: &str) -> naga::ShaderStage {
    if name.ends_with(".vert") {
        naga::ShaderStage::Vertex
    } else if name.ends_with(".frag") {
        naga::ShaderStage::Fragment
    } else if name.ends_with(".comp") {
        naga::ShaderStage::Compute
    } else {
        panic!("Unknown shader type: {name}")
    }
}

fn main() {
    // (input_file, const_suffix, output_file)
    let shaders: &[(&str, &str)] = &[
        ("triangle.vert", "TRIANGLE_VERT"),
        ("triangle_frag.wgsl", "TRIANGLE_FRAG"),
        ("shadow.vert", "SHADOW_VERT"),
        ("shadow.frag", "SHADOW_FRAG"),
        ("imgui.vert", "IMGUI_VERT"),
        ("imgui_frag.wgsl", "IMGUI_FRAG"),
        ("light_cull.comp", "LIGHT_CULL"),
    ];
    for &(shader, _) in shaders {
        println!("cargo:rerun-if-changed=shaders/{shader}");
    }

    if std::env::var("DOCS_RS").is_ok() {
        return;
    }

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let shader_dir = Path::new("shaders");

    for &(shader, const_tag) in shaders {
        let src = shader_dir.join(shader);
        let source = std::fs::read_to_string(&src)
            .unwrap_or_else(|e| panic!("Failed to read shader {shader}: {e}"));

        let module = if shader.ends_with(".wgsl") {
            let mut frontend = naga::front::wgsl::Frontend::new();
            frontend
                .parse(&source)
                .unwrap_or_else(|e| panic!("Failed to parse {shader}: {e}"))
        } else {
            let mut frontend = naga::front::glsl::Frontend::default();
            let options = naga::front::glsl::Options::from(stage_for_shader(shader));
            frontend
                .parse(&options, &source)
                .unwrap_or_else(|e| panic!("Failed to parse {shader}: {e}"))
        };

        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        let info = validator
            .validate(&module)
            .unwrap_or_else(|e| panic!("Validation failed for {shader}: {e}"));

        let spv =
            naga::back::spv::write_vec(&module, &info, &naga::back::spv::Options::default(), None)
                .unwrap_or_else(|e| panic!("Failed to compile {shader}: {e}"));

        let const_name = format!("{const_tag}_SHADER");
        let out_name = const_tag.to_lowercase();
        let out_path = Path::new(&out_dir).join(format!("{out_name}.rs"));
        std::fs::write(
            &out_path,
            format!("pub const {const_name}: &[u32] = &{:?};", spv),
        )
        .unwrap_or_else(|e| panic!("Failed to write {shader}: {e}"));
    }
}
