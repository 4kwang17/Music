//! The GPU half of the lyrics view: the drifting blurred cover behind
//! everything, the frosted lyrics pane, and the cover / video cards. One paint
//! callback per frame does all of it, before egui draws the text on top.
//!
//! Blur is dual Kawase on half-size targets: a few cheap passes, whatever the
//! radius, which is how native compositors (KDE's, for one) blur.

use std::collections::VecDeque;

use eframe::egui_glow::ShaderVersion;
use eframe::glow::{self, HasContext};

const VERTEX: &str = r#"
out vec2 v_uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const COMMON: &str = r#"
in vec2 v_uv;
out vec4 o;
vec3 sat(vec3 c, float s) { float l = dot(c, vec3(0.2126, 0.7152, 0.0722)); return mix(vec3(l), c, s); }
float sd_round(vec2 p, vec2 b, float r) { vec2 q = abs(p) - b + r; return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r; }
"#;

/// `.lv-backdrop::before`: the cover, 160% of the view, turned and scaled, saturate(1.7).
const COVER: &str = r#"
uniform sampler2D u_tex;
uniform vec2 u_view;
uniform float u_angle;
uniform float u_scale;
uniform float u_img_aspect;
uniform vec3 u_bg;
uniform vec3 u_accent;
uniform float u_has_cover;
void main() {
    vec2 px = v_uv * u_view;
    // .lv-backdrop's own gradients (seen where the turned cover doesn't reach)
    vec2 a = vec2(0.18, 0.88) * u_view, b = vec2(0.88, 0.08) * u_view;
    float ra = length(max(a, u_view - a)), rb = length(max(b, u_view - b));
    vec3 c = u_bg;
    c = mix(c, u_accent, 0.20 * (1.0 - clamp(length(px - b) / (0.50 * rb), 0.0, 1.0)));
    c = mix(c, u_accent, 0.34 * (1.0 - clamp(length(px - a) / (0.55 * ra), 0.0, 1.0)));
    if (u_has_cover > 0.5) {
        vec2 p = px - 0.5 * u_view;
        float ca = cos(u_angle), sa = sin(u_angle);
        vec2 q = mat2(ca, sa, -sa, ca) * p / u_scale;
        vec2 box = 1.6 * u_view;
        if (abs(q.x) <= 0.5 * box.x && abs(q.y) <= 0.5 * box.y) {
            vec2 size = box.x / box.y > u_img_aspect ? vec2(box.x, box.x / u_img_aspect) : vec2(box.y * u_img_aspect, box.y);
            vec2 t = q / size + 0.5;
            c = sat(texture(u_tex, vec2(t.x, 1.0 - t.y)).rgb, 1.7);
        }
    }
    o = vec4(c, 1.0);
}
"#;

const DOWN: &str = r#"
uniform sampler2D u_tex;
uniform vec2 u_half;
void main() {
    vec4 s = texture(u_tex, v_uv) * 4.0;
    s += texture(u_tex, v_uv - u_half);
    s += texture(u_tex, v_uv + u_half);
    s += texture(u_tex, v_uv + vec2(u_half.x, -u_half.y));
    s += texture(u_tex, v_uv - vec2(u_half.x, -u_half.y));
    o = s / 8.0;
}
"#;

const UP: &str = r#"
uniform sampler2D u_tex;
uniform vec2 u_half;
void main() {
    vec2 h = u_half;
    vec4 s = texture(u_tex, v_uv + vec2(-2.0 * h.x, 0.0));
    s += texture(u_tex, v_uv + vec2(-h.x, h.y)) * 2.0;
    s += texture(u_tex, v_uv + vec2(0.0, 2.0 * h.y));
    s += texture(u_tex, v_uv + vec2(h.x, h.y)) * 2.0;
    s += texture(u_tex, v_uv + vec2(2.0 * h.x, 0.0));
    s += texture(u_tex, v_uv + vec2(h.x, -h.y)) * 2.0;
    s += texture(u_tex, v_uv + vec2(0.0, -2.0 * h.y));
    s += texture(u_tex, v_uv + vec2(-h.x, -h.y)) * 2.0;
    o = s / 12.0;
}
"#;

/// `.lv-backdrop::after`: the veil, then the whole backdrop onto the screen.
const VEIL: &str = r#"
uniform sampler2D u_tex;
uniform vec3 u_bg;
void main() {
    vec3 c = texture(u_tex, v_uv).rgb;
    c = mix(c, u_bg, 0.48);
    float r = length((v_uv - 0.5) * 2.0) / 1.41421356;
    c = mix(c, u_bg, 0.35 * clamp((r - 0.4) / 0.6, 0.0, 1.0));
    o = vec4(c, 1.0);
}
"#;

const BLIT: &str = r#"
uniform sampler2D u_tex;
void main() { o = vec4(texture(u_tex, v_uv).rgb, 1.0); }
"#;

/// A rounded card: the frosted pane (mode 0, the blurred backdrop under it,
/// saturate(1.6), 22% of the background over it) or a picture (mode 1).
/// With its outer shadow, its rim, inset highlights and the pane's glow.
const CARD: &str = r#"
uniform sampler2D u_tex;
uniform vec2 u_view;
uniform vec4 u_rect;      // x, y (from the bottom), w, h in px
uniform float u_radius;
uniform float u_ppp;
uniform float u_mode;
uniform float u_flip;
uniform float u_img_aspect;
uniform float u_fit_cover;
uniform vec3 u_bg;
uniform vec4 u_shadow;    // y offset (down), blur, spread, alpha (in points)
uniform float u_rim;      // rim alpha (1px)
uniform vec2 u_inset;     // top / bottom inset highlight alpha (1px)
uniform float u_sheen;
uniform float u_glow;
void main() {
    vec2 px = v_uv * u_view;
    vec2 half_size = 0.5 * u_rect.zw;
    vec2 p = px - (u_rect.xy + half_size);
    float d = sd_round(p, half_size, u_radius);
    float one = u_ppp;

    vec2 ps = p + vec2(0.0, u_shadow.x * one);
    vec2 bs = max(half_size + u_shadow.z * one, vec2(0.0));
    float ds = sd_round(ps, bs, max(u_radius + u_shadow.z * one, 0.0));
    float blur = max(u_shadow.y * one, 1.0);
    float shadow = u_shadow.w * (1.0 - smoothstep(-0.5 * blur, 0.5 * blur, ds));

    float inside = clamp(0.5 - d, 0.0, 1.0);
    if (inside <= 0.0) { o = vec4(0.0, 0.0, 0.0, shadow); return; }

    vec2 lp = (px - u_rect.xy) / u_rect.zw;   // 0..1, y up
    vec2 tp = vec2(lp.x, 1.0 - lp.y);         // y down, as CSS
    vec3 c;
    if (u_mode < 0.5) {
        c = sat(texture(u_tex, px / u_view).rgb, 1.6);
        c = mix(c, u_bg, 0.22);
    } else {
        vec2 t = tp;
        float ra = u_rect.z / u_rect.w;
        if (u_fit_cover > 0.5) {
            if (u_img_aspect > ra) t.x = (t.x - 0.5) * ra / u_img_aspect + 0.5;
            else t.y = (t.y - 0.5) * u_img_aspect / ra + 0.5;
        }
        if (u_flip > 0.5) t.y = 1.0 - t.y;   // GL-drawn textures start at the bottom
        c = texture(u_tex, t).rgb;
    }
    float g1 = 0.16 * u_glow * (1.0 - clamp(length((tp - vec2(0.12, 0.0)) / vec2(1.2, 0.6)) / 0.6, 0.0, 1.0));
    float g2 = 0.06 * u_glow * (1.0 - clamp(length((tp - vec2(1.0, 1.0)) / vec2(0.8, 0.5)) / 0.7, 0.0, 1.0));
    float sheen = u_sheen * (1.0 - clamp(dot(tp, vec2(0.7071)) / (0.38 * 1.41421356), 0.0, 1.0));
    c = mix(c, vec3(1.0), clamp(g1 + g2 + sheen, 0.0, 1.0));
    float top = step(0.0, sd_round(p + vec2(0.0, one), half_size, u_radius)) * u_inset.x;
    float bottom = step(0.0, sd_round(p - vec2(0.0, one), half_size, u_radius)) * u_inset.y;
    float rim = (1.0 - clamp(-d / one, 0.0, 1.0)) * u_rim;
    c = mix(c, vec3(1.0), clamp(top + bottom + rim, 0.0, 1.0));
    // the card over its own shadow
    o = vec4(c * inside, inside + shadow * (1.0 - inside));
}
"#;

struct Target {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    w: i32,
    h: i32,
}

impl Target {
    unsafe fn new(gl: &glow::Context, w: i32, h: i32) -> Target {
        unsafe {
            let tex = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            set_linear(gl);
            let fbo = gl.create_framebuffer().unwrap();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
            Target { fbo, tex, w, h }
        }
    }

    unsafe fn delete(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.fbo);
            gl.delete_texture(self.tex);
        }
    }
}

unsafe fn set_linear(gl: &glow::Context) {
    unsafe {
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    }
}

/// A chain of halving targets for dual Kawase; the result lands in `levels[0]`.
struct Chain {
    levels: Vec<Target>,
}

impl Chain {
    unsafe fn new(gl: &glow::Context, w: i32, h: i32, count: usize) -> Chain {
        let levels = (0..=count).map(|i| unsafe { Target::new(gl, (w >> i).max(1), (h >> i).max(1)) }).collect();
        Chain { levels }
    }

    unsafe fn delete(&self, gl: &glow::Context) {
        for level in &self.levels {
            unsafe { level.delete(gl) };
        }
    }
}

pub struct Image {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

impl Image {
    pub fn aspect(&self) -> f32 {
        self.w as f32 / self.h.max(1) as f32
    }
}

struct Program {
    id: glow::Program,
}

impl Program {
    unsafe fn new(gl: &glow::Context, header: &str, fragment: &str) -> Program {
        unsafe {
            let program = gl.create_program().unwrap();
            let sources = [(glow::VERTEX_SHADER, format!("{header}{VERTEX}")), (glow::FRAGMENT_SHADER, format!("{header}{COMMON}{fragment}"))];
            let shaders: Vec<_> = sources
                .iter()
                .map(|(kind, source)| {
                    let shader = gl.create_shader(*kind).unwrap();
                    gl.shader_source(shader, source);
                    gl.compile_shader(shader);
                    assert!(gl.get_shader_compile_status(shader), "shader: {}", gl.get_shader_info_log(shader));
                    gl.attach_shader(program, shader);
                    shader
                })
                .collect();
            gl.link_program(program);
            assert!(gl.get_program_link_status(program), "link: {}", gl.get_program_info_log(program));
            for shader in shaders {
                gl.detach_shader(program, shader);
                gl.delete_shader(shader);
            }
            Program { id: program }
        }
    }

    unsafe fn use_with(&self, gl: &glow::Context, tex: glow::Texture) {
        unsafe {
            gl.use_program(Some(self.id));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            self.i1(gl, "u_tex", 0);
        }
    }

    unsafe fn f1(&self, gl: &glow::Context, name: &str, v: f32) {
        unsafe { gl.uniform_1_f32(gl.get_uniform_location(self.id, name).as_ref(), v) }
    }
    unsafe fn f2(&self, gl: &glow::Context, name: &str, v: [f32; 2]) {
        unsafe { gl.uniform_2_f32(gl.get_uniform_location(self.id, name).as_ref(), v[0], v[1]) }
    }
    unsafe fn f3(&self, gl: &glow::Context, name: &str, v: [f32; 3]) {
        unsafe { gl.uniform_3_f32(gl.get_uniform_location(self.id, name).as_ref(), v[0], v[1], v[2]) }
    }
    unsafe fn f4(&self, gl: &glow::Context, name: &str, v: [f32; 4]) {
        unsafe { gl.uniform_4_f32(gl.get_uniform_location(self.id, name).as_ref(), v[0], v[1], v[2], v[3]) }
    }
    unsafe fn i1(&self, gl: &glow::Context, name: &str, v: i32) {
        unsafe { gl.uniform_1_i32(gl.get_uniform_location(self.id, name).as_ref(), v) }
    }
}

/// A card to draw, in points from the top left (as egui lays it out).
#[derive(Clone, Copy)]
pub struct Card {
    pub rect: [f32; 4],
    pub radius: f32,
    pub source: Source,
    pub shadow: [f32; 4],
    pub rim: f32,
    pub inset: [f32; 2],
    pub sheen: f32,
    pub glow: f32,
}

#[derive(Clone, Copy)]
pub enum Source {
    /// The frosted pane: the backdrop under it, blurred again.
    Glass,
    /// The cover, cropped to fill the card.
    Cover,
    /// A GL texture (the video), drawn whole into its card.
    Texture(glow::Texture),
}

/// What one frame draws.
pub struct Frame {
    /// The frame's number, to match the GPU's timing to it later.
    pub number: u64,
    pub time_s: f32,
    pub cards: Vec<Card>,
    pub bg: [f32; 3],
    pub accent: [f32; 3],
}

pub struct Gfx {
    header: String,
    vao: glow::VertexArray,
    cover_prog: Program,
    down: Program,
    up: Program,
    veil: Program,
    blit: Program,
    card: Program,
    small_cover: Option<glow::Texture>,
    full_cover: Option<glow::Texture>,
    cover_aspect: f32,
    size: (i32, i32),
    back: Option<Chain>,
    veiled: Option<Target>,
    frost: Option<Chain>,
    /// Timer queries in flight: (query, frame number).
    pending: VecDeque<(glow::Query, u64)>,
    spare: Vec<glow::Query>,
    /// GPU time of this layer per frame (ms), newest last.
    pub gpu_ms: VecDeque<(u64, f32)>,
    /// Our render targets were (re)made; the trace reads and clears it.
    pub uploads: u32,
}

/// Blur levels: the backdrop's blur(72px) and the pane's blur(28px), at half size.
const BACK_LEVELS: usize = 4;
const FROST_LEVELS: usize = 3;

impl Gfx {
    pub fn new(gl: &glow::Context, cover: Option<&Image>) -> Gfx {
        let version = ShaderVersion::get(gl);
        assert!(version.is_new_shader_interface(), "needs GLSL 1.40 / ES 3.00, got {version:?}");
        let mut header = version.version_declaration().to_string();
        header.push('\n');
        if version.is_embedded() {
            header.push_str("precision highp float;\n");
        }
        unsafe {
            let vao = gl.create_vertex_array().unwrap();
            let (small_cover, full_cover, cover_aspect) = match cover {
                Some(image) => {
                    // Drawn tiny and stretched, the cover is already most of its blur.
                    let small = shrink(image, 96);
                    (Some(upload(gl, &small)), Some(upload(gl, image)), image.aspect())
                }
                None => (None, None, 1.0),
            };
            Gfx {
                vao,
                cover_prog: Program::new(gl, &header, COVER),
                down: Program::new(gl, &header, DOWN),
                up: Program::new(gl, &header, UP),
                veil: Program::new(gl, &header, VEIL),
                blit: Program::new(gl, &header, BLIT),
                card: Program::new(gl, &header, CARD),
                header,
                small_cover,
                full_cover,
                cover_aspect,
                size: (0, 0),
                back: None,
                veiled: None,
                frost: None,
                pending: VecDeque::new(),
                spare: Vec::new(),
                gpu_ms: VecDeque::new(),
                uploads: 0,
            }
        }
    }

    #[allow(dead_code)]
    pub fn header(&self) -> &str {
        &self.header
    }

    fn resize(&mut self, gl: &glow::Context, w: i32, h: i32) {
        if self.size == (w, h) {
            return;
        }
        unsafe {
            for chain in [self.back.take(), self.frost.take()].into_iter().flatten() {
                chain.delete(gl);
            }
            if let Some(target) = self.veiled.take() {
                target.delete(gl);
            }
            let (hw, hh) = ((w / 2).max(1), (h / 2).max(1));
            self.back = Some(Chain::new(gl, hw, hh, BACK_LEVELS));
            self.veiled = Some(Target::new(gl, hw, hh));
            self.frost = Some(Chain::new(gl, hw, hh, FROST_LEVELS));
        }
        self.size = (w, h);
        self.uploads += 1;
    }

    unsafe fn pass(&self, gl: &glow::Context, target: &Target) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
            gl.viewport(0, 0, target.w, target.h);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    unsafe fn blur(&self, gl: &glow::Context, chain: &Chain, offset: f32) {
        let levels = &chain.levels;
        unsafe {
            for i in 0..levels.len() - 1 {
                self.down.use_with(gl, levels[i].tex);
                self.down.f2(gl, "u_half", [offset * 0.5 / levels[i].w as f32, offset * 0.5 / levels[i].h as f32]);
                self.pass(gl, &levels[i + 1]);
            }
            for i in (0..levels.len() - 1).rev() {
                self.up.use_with(gl, levels[i + 1].tex);
                self.up.f2(gl, "u_half", [offset * 0.5 / levels[i + 1].w as f32, offset * 0.5 / levels[i + 1].h as f32]);
                self.pass(gl, &levels[i]);
            }
        }
    }

    /// Draw the frame's backdrop and cards onto `screen` (egui's framebuffer).
    pub fn paint(&mut self, gl: &glow::Context, info: &eframe::egui::PaintCallbackInfo, screen: Option<glow::Framebuffer>, frame: &Frame) {
        let [w, h] = info.screen_size_px.map(|v| v as i32);
        self.resize(gl, w, h);
        let ppp = info.pixels_per_point;
        let view = [w as f32, h as f32];
        let query = unsafe { self.begin_timing(gl) };
        let (back, veiled, frost) = (self.back.as_ref().unwrap(), self.veiled.as_ref().unwrap(), self.frost.as_ref().unwrap());
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(Some(self.vao));

            // The turned cover (lv-drift: one turn a minute, scale 1.1 → 1.3 → 1.1)
            let turn = (frame.time_s / 60.0).fract();
            let angle = turn * std::f32::consts::TAU;
            let scale = 1.1 + 0.2 * (1.0 - (2.0 * turn - 1.0).abs());
            let tex = self.small_cover.unwrap_or(back.levels[1].tex);
            self.cover_prog.use_with(gl, tex);
            self.cover_prog.f2(gl, "u_view", view);
            self.cover_prog.f1(gl, "u_angle", angle);
            self.cover_prog.f1(gl, "u_scale", scale);
            self.cover_prog.f1(gl, "u_img_aspect", self.cover_aspect);
            self.cover_prog.f3(gl, "u_bg", frame.bg);
            self.cover_prog.f3(gl, "u_accent", frame.accent);
            self.cover_prog.f1(gl, "u_has_cover", if self.small_cover.is_some() { 1.0 } else { 0.0 });
            self.pass(gl, &back.levels[0]);
            self.blur(gl, back, 2.0);

            // The veil, into its own target: the screen shows it, the pane blurs it again.
            self.veil.use_with(gl, back.levels[0].tex);
            self.veil.f3(gl, "u_bg", frame.bg);
            self.pass(gl, veiled);
            if frame.cards.iter().any(|c| matches!(c.source, Source::Glass)) {
                self.blit.use_with(gl, veiled.tex);
                self.pass(gl, &frost.levels[0]);
                self.blur(gl, frost, 1.5);
            }

            gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
            gl.viewport(0, 0, w, h);
            self.blit.use_with(gl, veiled.tex);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            for card in &frame.cards {
                let (tex, mode, flip, aspect, fit) = match card.source {
                    Source::Glass => (frost.levels[0].tex, 0.0, 0.0, 1.0, 0.0),
                    Source::Cover => match self.full_cover {
                        Some(tex) => (tex, 1.0, 0.0, self.cover_aspect, 1.0),
                        None => (frost.levels[0].tex, 0.0, 0.0, 1.0, 0.0),
                    },
                    Source::Texture(tex) => (tex, 1.0, 0.0, 1.0, 0.0),
                };
                let [x, y, cw, ch] = card.rect;
                let p = &self.card;
                p.use_with(gl, tex);
                p.f2(gl, "u_view", view);
                p.f4(gl, "u_rect", [x * ppp, h as f32 - (y + ch) * ppp, cw * ppp, ch * ppp]);
                p.f1(gl, "u_radius", card.radius * ppp);
                p.f1(gl, "u_ppp", ppp);
                p.f1(gl, "u_mode", mode);
                p.f1(gl, "u_flip", flip);
                p.f1(gl, "u_img_aspect", aspect);
                p.f1(gl, "u_fit_cover", fit);
                p.f3(gl, "u_bg", frame.bg);
                p.f4(gl, "u_shadow", card.shadow);
                p.f1(gl, "u_rim", card.rim);
                p.f2(gl, "u_inset", card.inset);
                p.f1(gl, "u_sheen", card.sheen);
                p.f1(gl, "u_glow", card.glow);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            gl.bind_vertex_array(None);
            if let Some(query) = query {
                gl.end_query(glow::TIME_ELAPSED);
                self.pending.push_back((query, frame.number));
            }
        }
    }

    /// Collect finished timings, then start timing this frame's layer.
    unsafe fn begin_timing(&mut self, gl: &glow::Context) -> Option<glow::Query> {
        unsafe {
            while let Some(&(query, n)) = self.pending.front() {
                if gl.get_query_parameter_u32(query, glow::QUERY_RESULT_AVAILABLE) == 0 {
                    break;
                }
                let ns = gl.get_query_parameter_u32(query, glow::QUERY_RESULT);
                self.gpu_ms.push_back((n, ns as f32 / 1e6));
                self.pending.pop_front();
                self.spare.push(query);
            }
            while self.gpu_ms.len() > 64 {
                self.gpu_ms.pop_front();
            }
            let query = self.spare.pop().or_else(|| gl.create_query().ok())?;
            gl.begin_query(glow::TIME_ELAPSED, query);
            Some(query)
        }
    }
}

unsafe fn upload(gl: &glow::Context, image: &Image) -> glow::Texture {
    unsafe {
        let tex = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            image.w as i32,
            image.h as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&image.rgba)),
        );
        set_linear(gl);
        tex
    }
}

fn shrink(image: &Image, longest: u32) -> Image {
    let source = image::RgbaImage::from_raw(image.w, image.h, image.rgba.clone()).unwrap();
    let scale = longest as f32 / image.w.max(image.h) as f32;
    let (w, h) = (((image.w as f32 * scale) as u32).max(1), ((image.h as f32 * scale) as u32).max(1));
    let small = image::imageops::resize(&source, w, h, image::imageops::FilterType::Triangle);
    Image { rgba: small.into_raw(), w, h }
}
