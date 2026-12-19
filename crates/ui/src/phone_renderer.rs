use crate::phone_math::{
    BEZEL_W, CORNER_R, FACE_H, FACE_W, POWER_H, POWER_Y, PhonePose, PhoneProjection, RIM_W,
    SCREEN_INSET, THICKNESS, VOLUME_H, VOLUME_Y, build_projection,
};
use crate::phone_screen::{SCREEN_H, SCREEN_W};
use crate::theme::hex_color;
use iced::mouse;
use iced::widget::canvas::{self, Path, Stroke};
use iced::widget::shader::{self, Action, Primitive};
use iced::{Color, Event, Point, Rectangle, Size};
use std::sync::Arc;
use wibu_proto::ThemePalette;

const PEEK_FRACTION: f32 = 0.85;
const CHASSIS_PAD: f32 = 16.0;

#[derive(Debug, Clone)]
pub enum PhoneUiEvent {
    HoverFace(Option<(f32, f32)>),
    ClickFace(f32, f32),
    ScrollWheel(f32),
}

pub struct PhoneChassisCanvas<'a> {
    pub pose: PhonePose,
    pub y_lift: f32,
    pub moving: bool,
    pub palette: &'a ThemePalette,
    pub cache: &'a canvas::Cache,
}

impl<'a, M> canvas::Program<M> for PhoneChassisCanvas<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let geom = self.cache.draw(renderer, bounds.size(), |frame| {
            let proj = build_projection(
                self.pose,
                bounds.width,
                bounds.height,
                CHASSIS_PAD,
                PEEK_FRACTION,
                self.y_lift,
            );
            let rim_col = hex_color(&self.palette.sticker_border);
            let accent_col = hex_color(&self.palette.primary);
            let glass_col = Color::from_rgb8(13, 21, 23);
            let rog_crimson = Color::from_rgb8(0xe6, 0x2e, 0x45);
            let wall_light = lerp_color(rim_col, accent_col, 0.36);
            let wall_mid = lerp_color(rim_col, Color::from_rgb8(6, 26, 28), 0.45);
            let wall_dark = Color::from_rgb8(4, 22, 24);

            // 1. Airbrushed back-plane drop shadow
            let corner_segs = if self.moving { 4 } else { 8 };
            let front_segs = if self.moving { 5 } else { 10 };
            if self.moving {
                let pts = proj.project_rounded_rect(
                    -8.0 + 3.0,
                    -8.0 + 12.0,
                    FACE_W + 16.0,
                    FACE_H + 16.0,
                    CORNER_R + 8.0,
                    -THICKNESS - 2.0,
                    corner_segs,
                );
                fill_poly(frame, &pts, Color::from_rgba(0.0, 0.0, 0.0, 0.16));
            } else {
                for &(dx, dy, grow, alpha) in &[
                    (4.0, 14.0, 14.0, 0.08),
                    (3.0, 10.0, 6.0, 0.14),
                ] {
                    let pts = proj.project_rounded_rect(
                        -grow + dx,
                        -grow + dy,
                        FACE_W + grow * 2.0,
                        FACE_H + grow * 2.0,
                        CORNER_R + grow,
                        -THICKNESS - 2.0,
                        corner_segs,
                    );
                    fill_poly(frame, &pts, Color::from_rgba(0.0, 0.0, 0.0, alpha));
                }
            }

            // 2. Stacked 3D side thickness wall (fast 10 slices while moving, crisp 34 when parked)
            let slices = if self.moving { 10usize } else { 34usize };
            for i in 0..slices {
                let depth = (slices - i) as f32 / (slices as f32);
                let z = -depth * THICKNESS;
                let pts = proj.project_rounded_rect(0.0, 0.0, FACE_W, FACE_H, CORNER_R, z, corner_segs);
                let c = if depth < 0.22 {
                    lerp_color(wall_light, wall_mid, depth / 0.22)
                } else {
                    lerp_color(wall_mid, wall_dark, ((depth - 0.22) / 0.78).min(1.0))
                };
                fill_poly(frame, &pts, c);
            }

            // 3. Signature ASUS ROG Phone 9 right-edge buttons + antenna seams
            if self.pose.yaw > -5.0 {
                for &ay in &[92.0, 1116.0] {
                    let band = proj.project_quad_z_band(
                        FACE_W - 1.5,
                        FACE_W + 0.5,
                        ay,
                        ay + 6.0,
                        -3.0,
                        -THICKNESS + 3.0,
                    );
                    fill_poly(frame, &band, Color::from_rgba(0.02, 0.07, 0.08, 0.72));
                }

                let btn_slices = if self.moving { 2 } else { 6 };
                // Dual-stage Volume Rocker above Power button
                draw_3d_side_button(
                    frame,
                    &proj,
                    VOLUME_Y,
                    VOLUME_H,
                    8.5,
                    btn_slices,
                    Color::from_rgb8(28, 56, 58),
                    lerp_color(wall_light, Color::WHITE, 0.15),
                    wall_dark,
                );

                // ROG Signature Crimson Power Button (#e62e45)
                draw_3d_side_button(
                    frame,
                    &proj,
                    POWER_Y,
                    POWER_H,
                    10.5,
                    btn_slices,
                    rog_crimson,
                    Color::from_rgb8(255, 110, 128),
                    Color::from_rgb8(110, 18, 30),
                );
            }

            // 4. Front metallic rim & subtle specular rim highlight
            let front_rim = proj.project_rounded_rect(0.0, 0.0, FACE_W, FACE_H, CORNER_R, 0.0, front_segs);
            fill_poly(frame, &front_rim, rim_col);
            let spec_rim = proj.project_rounded_rect(
                2.0,
                2.0,
                FACE_W - 4.0,
                FACE_H - 4.0,
                CORNER_R - 2.0,
                0.0,
                front_segs,
            );
            stroke_poly(frame, &spec_rim, lerp_color(wall_light, Color::WHITE, 0.35), 1.6);

            // 5. Obsidian dark glass bezel surrounding screen
            let glass = proj.project_rounded_rect(
                RIM_W,
                RIM_W,
                FACE_W - RIM_W * 2.0,
                FACE_H - RIM_W * 2.0,
                CORNER_R - RIM_W,
                0.0,
                front_segs,
            );
            fill_poly(frame, &glass, glass_col);

            // Thin light border around active glass edge for crisp separation
            let inner_glass = proj.project_rounded_rect(
                RIM_W + BEZEL_W - 1.0,
                RIM_W + BEZEL_W - 1.0,
                FACE_W - (RIM_W + BEZEL_W - 1.0) * 2.0,
                FACE_H - (RIM_W + BEZEL_W - 1.0) * 2.0,
                CORNER_R - SCREEN_INSET + 1.0,
                0.0,
                front_segs,
            );
            stroke_poly(frame, &inner_glass, Color::from_rgba(1.0, 1.0, 1.0, 0.14), 1.2);
        });
        vec![geom]
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_3d_side_button(
    frame: &mut canvas::Frame,
    proj: &PhoneProjection,
    y: f32,
    h: f32,
    stick: f32,
    slices: usize,
    base: Color,
    highlight: Color,
    shadow: Color,
) {
    let slices = slices.max(2);
    for i in 0..slices {
        let frac = (i as f32) / (slices as f32);
        let span = 22.0 / (slices as f32);
        let z0 = -12.0 - frac * 22.0;
        let z1 = z0 - span - 0.5;
        let pts = proj.project_side_box(y, h, stick, z0, z1);
        let col = if i == 0 {
            highlight
        } else if i + 1 == slices {
            shadow
        } else {
            lerp_color(base, shadow, frac * 0.45)
        };
        fill_poly(frame, &pts, col);
    }
    let outer = proj.project_side_box(y, h, stick, -12.0, -34.0);
    stroke_poly(frame, &outer, shadow, 1.2);
}

fn fill_poly(frame: &mut canvas::Frame, pts: &[(f32, f32)], color: Color) {
    if pts.len() < 3 {
        return;
    }
    let path = Path::new(|b| {
        b.move_to(Point::new(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            b.line_to(Point::new(x, y));
        }
        b.close();
    });
    frame.fill(&path, color);
}

fn stroke_poly(frame: &mut canvas::Frame, pts: &[(f32, f32)], color: Color, width: f32) {
    if pts.len() < 3 {
        return;
    }
    let path = Path::new(|b| {
        b.move_to(Point::new(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            b.line_to(Point::new(x, y));
        }
        b.close();
    });
    frame.stroke(&path, Stroke::default().with_color(color).with_width(width));
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

pub struct PhoneScreenShader {
    pub pose: PhonePose,
    pub y_lift: f32,
    pub tex_gen: u64,
    pub pixels: Arc<Vec<u8>>,
}

impl shader::Program<PhoneUiEvent> for PhoneScreenShader {
    type State = ();
    type Primitive = PhoneScreenPrimitive;

    fn update(
        &self,
        _state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<PhoneUiEvent>> {
        let proj = build_projection(
            self.pose,
            bounds.width,
            bounds.height,
            CHASSIS_PAD,
            PEEK_FRACTION,
            self.y_lift,
        );
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let face = cursor
                    .position_in(bounds)
                    .and_then(|p| proj.screen_to_face(p.x, p.y));
                Some(Action::publish(PhoneUiEvent::HoverFace(face)))
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_in(bounds)
                    && let Some((fx, fy)) = proj.screen_to_face(p.x, p.y)
                {
                    return Some(Action::publish(PhoneUiEvent::ClickFace(fx, fy)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if cursor.position_in(bounds).is_some() {
                    let dy = match *delta {
                        mouse::ScrollDelta::Lines { y, .. } => -y * 54.0,
                        mouse::ScrollDelta::Pixels { y, .. } => -y,
                    };
                    return Some(Action::publish(PhoneUiEvent::ScrollWheel(dy)).and_capture());
                }
                None
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> Self::Primitive {
        let proj = build_projection(
            self.pose,
            bounds.width,
            bounds.height,
            CHASSIS_PAD,
            PEEK_FRACTION,
            self.y_lift,
        );
        PhoneScreenPrimitive {
            tex_gen: self.tex_gen,
            pixels: Arc::clone(&self.pixels),
            inv_face_h: proj.inv_face_h,
            bounds_size: Size::new(bounds.width, bounds.height),
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if let Some(p) = cursor.position_in(bounds) {
            let proj = build_projection(
                self.pose,
                bounds.width,
                bounds.height,
                CHASSIS_PAD,
                PEEK_FRACTION,
                self.y_lift,
            );
            if proj.screen_to_face(p.x, p.y).is_some() {
                return mouse::Interaction::Pointer;
            }
        }
        mouse::Interaction::default()
    }
}

#[derive(Debug, Clone)]
pub struct PhoneScreenPrimitive {
    pub tex_gen: u64,
    pub pixels: Arc<Vec<u8>>,
    pub inv_face_h: [[f32; 3]; 3],
    pub bounds_size: Size<f32>,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ShaderUniforms {
    inv_r0: [f32; 4],
    inv_r1: [f32; 4],
    inv_r2: [f32; 4],
    bounds_flags: [f32; 4],
}

fn uniforms_as_bytes(u: &ShaderUniforms) -> &[u8] {
    let ptr = (u as *const ShaderUniforms).cast::<u8>();
    // SAFETY: ShaderUniforms is #[repr(C)] plain f32 arrays with no padding.
    unsafe { std::slice::from_raw_parts(ptr, std::mem::size_of::<ShaderUniforms>()) }
}

pub struct PhoneScreenPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform_buffer: wgpu::Buffer,
    texture: wgpu::Texture,
    uploaded_gen: u64,
    is_srgb: bool,
}

impl shader::Pipeline for PhoneScreenPipeline {
    fn new(
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wibu.phone_screen.shader"),
            source: wgpu::ShaderSource::Wgsl(WGSL_SOURCE.into()),
        });

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wibu.phone_screen.tex"),
            size: wgpu::Extent3d {
                width: SCREEN_W,
                height: SCREEN_H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let tex_view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("wibu.phone_screen.sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wibu.phone_screen.uniforms"),
            size: std::mem::size_of::<ShaderUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wibu.phone_screen.bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wibu.phone_screen.bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&tex_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wibu.phone_screen.layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wibu.phone_screen.pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            pipeline,
            bind_group,
            uniform_buffer,
            texture,
            uploaded_gen: u64::MAX,
            is_srgb: format.is_srgb(),
        }
    }
}

impl Primitive for PhoneScreenPrimitive {
    type Pipeline = PhoneScreenPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        _viewport: &shader::Viewport,
    ) {
        let u = ShaderUniforms {
            inv_r0: [self.inv_face_h[0][0], self.inv_face_h[0][1], self.inv_face_h[0][2], 0.0],
            inv_r1: [self.inv_face_h[1][0], self.inv_face_h[1][1], self.inv_face_h[1][2], 0.0],
            inv_r2: [self.inv_face_h[2][0], self.inv_face_h[2][1], self.inv_face_h[2][2], 0.0],
            bounds_flags: [
                self.bounds_size.width,
                self.bounds_size.height,
                if pipeline.is_srgb { 1.0 } else { 0.0 },
                0.0,
            ],
        };
        queue.write_buffer(&pipeline.uniform_buffer, 0, uniforms_as_bytes(&u));

        if pipeline.uploaded_gen != self.tex_gen
            && self.pixels.len() == (SCREEN_W * SCREEN_H * 4) as usize
        {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &pipeline.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SCREEN_W * 4),
                    rows_per_image: Some(SCREEN_H),
                },
                wgpu::Extent3d {
                    width: SCREEN_W,
                    height: SCREEN_H,
                    depth_or_array_layers: 1,
                },
            );
            pipeline.uploaded_gen = self.tex_gen;
        }
    }

    fn draw(
        &self,
        pipeline: &Self::Pipeline,
        render_pass: &mut wgpu::RenderPass<'_>,
    ) -> bool {
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &pipeline.bind_group, &[]);
        render_pass.draw(0..6, 0..1);
        true
    }
}

const WGSL_SOURCE: &str = r#"
struct Uniforms {
    inv_r0: vec4<f32>,
    inv_r1: vec4<f32>,
    inv_r2: vec4<f32>,
    bounds_flags: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var screen_tex: texture_2d<f32>;
@group(0) @binding(2) var screen_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var coords = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let p = coords[vid];
    let ndc = vec2<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0);
    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_pos = p * u.bounds_flags.xy;
    return out;
}

fn sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let sx = in.local_pos.x;
    let sy = in.local_pos.y;
    let px = u.inv_r0.x * sx + u.inv_r0.y * sy + u.inv_r0.z;
    let py = u.inv_r1.x * sx + u.inv_r1.y * sy + u.inv_r1.z;
    let pq = u.inv_r2.x * sx + u.inv_r2.y * sy + u.inv_r2.z;
    if (pq <= 0.0001) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let fx = px / pq;
    let fy = py / pq;

    let uv = vec2<f32>(fx / 654.0, fy / 1214.0);
    var col = textureSample(screen_tex, screen_samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)));

    let center = vec2<f32>(327.0, 607.0);
    let half_inner = vec2<f32>(327.0 - 13.0, 607.0 - 13.0);
    let d_screen = sd_rounded_box(vec2<f32>(fx, fy) - center, half_inner, 61.0);
    let aa = max(fwidth(d_screen), 0.9);
    let screen_alpha = 1.0 - smoothstep(-aa, aa, d_screen);
    if (screen_alpha <= 0.001) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    // ROG Phone 9 centered punch-hole selfie camera (top center of screen)
    let cam_dist = length(vec2<f32>(fx - 327.0, fy - 27.0));
    if (cam_dist < 11.2) {
        let bezel_k = 1.0 - smoothstep(9.5, 10.8, cam_dist);
        let lens_k = 1.0 - smoothstep(4.8, 5.8, cam_dist);
        let glint_dist = length(vec2<f32>(fx - 325.2, fy - 25.2));
        let glint_k = 1.0 - smoothstep(1.2, 2.2, glint_dist);
        var cam_col = vec3<f32>(0.05, 0.09, 0.10);
        cam_col = mix(cam_col, vec3<f32>(0.08, 0.24, 0.30), lens_k);
        cam_col = mix(cam_col, vec3<f32>(0.75, 0.96, 1.00), glint_k * 0.85);
        col = vec4<f32>(mix(col.rgb, cam_col, bezel_k), max(col.a, bezel_k));
    }

    // Subtle top speaker slit near top bezel seam
    let slit_d = sd_rounded_box(vec2<f32>(fx - 327.0, fy - 14.2), vec2<f32>(40.0, 1.2), 1.0);
    let slit_k = (1.0 - smoothstep(-0.7, 0.7, slit_d)) * 0.88;
    col = vec4<f32>(mix(col.rgb, vec3<f32>(0.04, 0.08, 0.09), slit_k), max(col.a, slit_k));

    var out_col = col * screen_alpha;
    if (u.bounds_flags.z > 0.5 && out_col.a > 0.0001) {
        let straight = clamp(out_col.rgb / out_col.a, vec3<f32>(0.0), vec3<f32>(1.0));
        let linear = pow(straight, vec3<f32>(2.2)) * out_col.a;
        out_col = vec4<f32>(linear, out_col.a);
    }
    return out_col;
}
"#;
