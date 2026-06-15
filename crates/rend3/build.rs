use std::path::Path;

fn stage_for_shader(name: &str) -> naga::ShaderStage {
    if name.ends_with(".vert") {
        naga::ShaderStage::Vertex
    } else if name.ends_with(".frag") {
        naga::ShaderStage::Fragment
    } else {
        panic!("Unknown shader type: {name}")
    }
}

fn main() {
    let shaders = ["triangle.vert", "triangle.frag"];
    for shader in &shaders {
        println!("cargo:rerun-if-changed=shaders/{shader}");
    }

    if std::env::var("DOCS_RS").is_ok() {
        return;
    }

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let shader_dir = Path::new("shaders");

    for shader in &shaders {
        let src = shader_dir.join(shader);
        let glsl = std::fs::read_to_string(&src).unwrap_or_else(|e| {
            panic!("Failed to read shader {shader}: {e}")
        });

        let mut frontend = naga::front::glsl::Frontend::default();
        let options = naga::front::glsl::Options::from(stage_for_shader(shader));
        let module = frontend
            .parse(&options, &glsl)
            .unwrap_or_else(|e| panic!("Failed to parse {shader}: {e}"));

        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        let info = validator
            .validate(&module)
            .unwrap_or_else(|e| panic!("Validation failed for {shader}: {e}"));

        let spv = naga::back::spv::write_vec(
            &module,
            &info,
            &naga::back::spv::Options::default(),
            None,
        )
        .unwrap_or_else(|e| panic!("Failed to compile {shader}: {e}"));

        let const_name = format!("{}_SHADER", shader.replace('.', "_").to_uppercase());
        let out_name = shader.replace('.', "_");
        let out_path = Path::new(&out_dir).join(format!("{out_name}.rs"));
        std::fs::write(&out_path, format!("pub const {const_name}: &[u32] = &{:?};", spv))
            .unwrap_or_else(|e| panic!("Failed to write {shader}: {e}"));
    }
}
