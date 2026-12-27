//! GLSL shader compilation, pipeline setup, and FBO pyramid management for optical blur.

use egui_glow::glow::{self, HasContext as _};

const VS_QUAD: &str = r#"
out vec2 v_uv;
void main() {
    float x = float((gl_VertexID & 1) << 2) - 1.0;
    float y = float((gl_VertexID & 2) << 1) - 1.0;
    v_uv = vec2(x, y) * 0.5 + 0.5;
    gl_Position = vec4(x, y, 0.0, 1.0);
}
"#;

const FS_DOWNSAMPLE: &str = r#"
in vec2 v_uv;
out vec4 frag_color;
uniform sampler2D u_tex;
uniform vec2 u_halfpixel;
uniform float u_offset;
void main() {
    vec2 o = u_halfpixel * u_offset;
    vec4 sum = texture(u_tex, v_uv) * 4.0;
    sum += texture(u_tex, v_uv - o);
    sum += texture(u_tex, v_uv + o);
    sum += texture(u_tex, v_uv + vec2(o.x, -o.y));
    sum += texture(u_tex, v_uv - vec2(o.x, -o.y));
    frag_color = sum / 8.0;
}
"#;

const FS_UPSAMPLE: &str = r#"
in vec2 v_uv;
out vec4 frag_color;
uniform sampler2D u_tex;
uniform vec2 u_halfpixel;
uniform float u_offset;
void main() {
    vec2 hp = u_halfpixel * u_offset;
    vec4 sum = texture(u_tex, v_uv + vec2(-hp.x * 2.0, 0.0));
    sum += texture(u_tex, v_uv + vec2(-hp.x, hp.y)) * 2.0;
    sum += texture(u_tex, v_uv + vec2(0.0, hp.y * 2.0));
    sum += texture(u_tex, v_uv + vec2(hp.x, hp.y)) * 2.0;
    sum += texture(u_tex, v_uv + vec2(hp.x * 2.0, 0.0));
    sum += texture(u_tex, v_uv + vec2(hp.x, -hp.y)) * 2.0;
    sum += texture(u_tex, v_uv + vec2(0.0, -hp.y * 2.0));
    sum += texture(u_tex, v_uv + vec2(-hp.x, -hp.y)) * 2.0;
    frag_color = sum / 12.0;
}
"#;

const VS_COMPOSITE: &str = r#"
void main() {
    float x = float((gl_VertexID & 1) << 2) - 1.0;
    float y = float((gl_VertexID & 2) << 1) - 1.0;
    gl_Position = vec4(x, y, 0.0, 1.0);
}
"#;

const FS_COMPOSITE: &str = r#"
out vec4 frag_color;
uniform sampler2D u_tex;
uniform vec2 u_rect_center;
uniform vec2 u_half_size;
uniform vec2 u_cap_origin;
uniform vec2 u_cap_size;
uniform float u_feather;
uniform float u_presence;
float sd_box(vec2 p, vec2 b) {
    vec2 q = abs(p) - b;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0));
}
void main() {
    vec2 p = gl_FragCoord.xy - u_rect_center;
    float d = sd_box(p, u_half_size);
    float edge_a = 1.0 - smoothstep(-u_feather, 0.0, d);
    float alpha = edge_a * u_presence;
    if (alpha <= 0.001) { discard; }
    vec2 uv = clamp((gl_FragCoord.xy - u_cap_origin) / u_cap_size, vec2(0.0), vec2(1.0));
    frag_color = vec4(texture(u_tex, uv).rgb * alpha, alpha);
}
"#;

pub(super) struct BlurLevel {
    pub w: i32,
    pub h: i32,
    pub tex: glow::Texture,
    pub fbo: glow::Framebuffer,
}

pub(super) struct BlurPyramid {
    pub key: (i32, i32),
    pub last_used: u64,
    pub levels: Vec<BlurLevel>,
}

pub(super) struct DownUpProg {
    pub program: glow::Program,
    pub u_tex: Option<glow::UniformLocation>,
    pub u_halfpixel: Option<glow::UniformLocation>,
    pub u_offset: Option<glow::UniformLocation>,
}

pub(super) struct CompProg {
    pub program: glow::Program,
    pub u_tex: Option<glow::UniformLocation>,
    pub u_rect_center: Option<glow::UniformLocation>,
    pub u_half_size: Option<glow::UniformLocation>,
    pub u_cap_origin: Option<glow::UniformLocation>,
    pub u_cap_size: Option<glow::UniformLocation>,
    pub u_feather: Option<glow::UniformLocation>,
    pub u_presence: Option<glow::UniformLocation>,
}

pub(super) struct Pipeline {
    pub vao: glow::VertexArray,
    pub down: DownUpProg,
    pub up: DownUpProg,
    pub comp: CompProg,
}

pub(super) fn create_pipeline(gl: &glow::Context) -> Result<Pipeline, String> {
    let header = if gl.version().is_embedded {
        "#version 300 es\nprecision highp float;\n"
    } else {
        "#version 330 core\n"
    };
    let down_p = compile_program(gl, header, VS_QUAD, FS_DOWNSAMPLE)?;
    let up_p = compile_program(gl, header, VS_QUAD, FS_UPSAMPLE)?;
    let comp_p = compile_program(gl, header, VS_COMPOSITE, FS_COMPOSITE)?;
    let vao = unsafe { gl.create_vertex_array() }?;
    let down = unsafe {
        DownUpProg {
            u_tex: gl.get_uniform_location(down_p, "u_tex"),
            u_halfpixel: gl.get_uniform_location(down_p, "u_halfpixel"),
            u_offset: gl.get_uniform_location(down_p, "u_offset"),
            program: down_p,
        }
    };
    let up = unsafe {
        DownUpProg {
            u_tex: gl.get_uniform_location(up_p, "u_tex"),
            u_halfpixel: gl.get_uniform_location(up_p, "u_halfpixel"),
            u_offset: gl.get_uniform_location(up_p, "u_offset"),
            program: up_p,
        }
    };
    let comp = unsafe {
        CompProg {
            u_tex: gl.get_uniform_location(comp_p, "u_tex"),
            u_rect_center: gl.get_uniform_location(comp_p, "u_rect_center"),
            u_half_size: gl.get_uniform_location(comp_p, "u_half_size"),
            u_cap_origin: gl.get_uniform_location(comp_p, "u_cap_origin"),
            u_cap_size: gl.get_uniform_location(comp_p, "u_cap_size"),
            u_feather: gl.get_uniform_location(comp_p, "u_feather"),
            u_presence: gl.get_uniform_location(comp_p, "u_presence"),
            program: comp_p,
        }
    };
    Ok(Pipeline {
        vao,
        down,
        up,
        comp,
    })
}

fn compile_program(
    gl: &glow::Context,
    header: &str,
    vs_src: &str,
    fs_src: &str,
) -> Result<glow::Program, String> {
    let vs = compile_shader(gl, glow::VERTEX_SHADER, &format!("{header}{vs_src}"))?;
    let fs = match compile_shader(gl, glow::FRAGMENT_SHADER, &format!("{header}{fs_src}")) {
        Ok(s) => s,
        Err(err) => {
            unsafe { gl.delete_shader(vs) };
            return Err(err);
        }
    };
    unsafe {
        let prog = gl.create_program()?;
        gl.attach_shader(prog, vs);
        gl.attach_shader(prog, fs);
        gl.link_program(prog);
        let ok = gl.get_program_link_status(prog);
        let log = if ok {
            String::new()
        } else {
            gl.get_program_info_log(prog)
        };
        gl.detach_shader(prog, vs);
        gl.detach_shader(prog, fs);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        if !ok {
            gl.delete_program(prog);
            return Err(log);
        }
        Ok(prog)
    }
}

fn compile_shader(gl: &glow::Context, ty: u32, src: &str) -> Result<glow::Shader, String> {
    unsafe {
        let shader = gl.create_shader(ty)?;
        gl.shader_source(shader, src);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            return Err(log);
        }
        Ok(shader)
    }
}

pub(super) fn create_pyramid(
    gl: &glow::Context,
    key: (i32, i32),
    stamp: u64,
    restore_fbo: Option<glow::Framebuffer>,
) -> Result<BlurPyramid, String> {
    let mut levels = Vec::with_capacity(5);
    let (mut w, mut h) = key;
    for _ in 0..5 {
        match create_level(gl, w, h, restore_fbo) {
            Ok(lvl) => levels.push(lvl),
            Err(err) => {
                unsafe {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, restore_fbo);
                    for l in levels {
                        gl.delete_framebuffer(l.fbo);
                        gl.delete_texture(l.tex);
                    }
                }
                return Err(err);
            }
        }
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, restore_fbo) };
    Ok(BlurPyramid {
        key,
        last_used: stamp,
        levels,
    })
}

fn create_level(
    gl: &glow::Context,
    w: i32,
    h: i32,
    restore_fbo: Option<glow::Framebuffer>,
) -> Result<BlurLevel, String> {
    unsafe {
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_S,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_T,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w,
            h,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        let fbo = match gl.create_framebuffer() {
            Ok(f) => f,
            Err(err) => {
                gl.delete_texture(tex);
                return Err(err);
            }
        };
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            gl.bind_framebuffer(glow::FRAMEBUFFER, restore_fbo);
            gl.delete_framebuffer(fbo);
            gl.delete_texture(tex);
            return Err("incomplete FBO".to_owned());
        }
        Ok(BlurLevel { w, h, tex, fbo })
    }
}

pub(super) unsafe fn delete_pyramid(gl: &glow::Context, pyr: BlurPyramid) {
    unsafe {
        for lvl in pyr.levels {
            gl.delete_framebuffer(lvl.fbo);
            gl.delete_texture(lvl.tex);
        }
    }
}
