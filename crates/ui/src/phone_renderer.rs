use crate::phone_math::{
    BEZEL_W, FACE_H, FACE_W, POWER_H, POWER_Y, PhoneOrientation, PhonePose,
    PhoneProjection, PhoneViewTransform, RIM_W, SCREEN_INSET, THICKNESS, VOLUME_H, VOLUME_Y,
    build_projection_oriented,
};
use crate::theme::hex_color;
use iced::mouse;
use iced::widget::canvas::{self, Path, Stroke};
use iced::widget::shader::{self, Action, Primitive};
use iced::{Color, Event, Point, Rectangle, Size};
use std::sync::Arc;
use wibu_proto::ThemePalette;

const CHASSIS_PAD: f32 = 16.0;

#[derive(Debug, Clone)]
pub enum PhoneUiEvent {
    HoverFace(Option<(f32, f32)>),
    ClickFace(f32, f32),
    DragFace(f32),
    Release,
    ClickOutside,
    ScrollWheel(f32),
}

pub struct PhoneChassisCanvas<'a> {
    pub orientation: PhoneOrientation,
    pub pose: PhonePose,
    pub x_shift: f32,
    pub y_lift: f32,
    pub peek_fraction: f32,
    pub center_vertical: bool,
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
            let (fw, fh) = self.orientation.dims();
            let proj = build_projection_oriented(
                PhoneViewTransform {
                    orientation: self.orientation,
                    pose: self.pose,
                    peek_fraction: self.peek_fraction,
                    x_shift: self.x_shift,
                    y_lift: self.y_lift,
                    pad: CHASSIS_PAD,
                },
                bounds.width,
                bounds.height,
                self.center_vertical,
            );
            let rim_col = hex_color(&self.palette.sticker_border);
            let accent_col = hex_color(&self.palette.primary);
            let glass_col = Color::from_rgb8(13, 21, 23);
            let rog_crimson = Color::from_rgb8(0xe6, 0x2e, 0x45);
            let wall_light = lerp_color(rim_col, accent_col, 0.36);
            let wall_mid = lerp_color(rim_col, Color::from_rgb8(6, 26, 28), 0.45);
            let wall_dark = Color::from_rgb8(4, 22, 24);

            let corner_segs = if self.moving { 4 } else { 8 };
            let front_segs = if self.moving { 5 } else { 10 };
            let cr = self.orientation.corner_r();

            // 1. Back-plane drop shadow
            if self.moving {
                let pts = proj.project_rounded_rect(
                    -8.0 + 3.0,
                    -8.0 + 12.0,
                    fw + 16.0,
                    fh + 16.0,
                    cr + 8.0,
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
                        fw + grow * 2.0,
                        fh + grow * 2.0,
                        cr + grow,
                        -THICKNESS - 2.0,
                        corner_segs,
                    );
                    fill_poly(frame, &pts, Color::from_rgba(0.0, 0.0, 0.0, alpha));
                }
            }

            // 2. Stacked 3D thickness slices
            let slices = if self.moving { 10usize } else { 32usize };
            for i in 0..slices {
                let depth = (slices - i) as f32 / (slices as f32);
                let z = -depth * THICKNESS;
                let pts = proj.project_rounded_rect(0.0, 0.0, fw, fh, cr, z, corner_segs);
                let c = if depth < 0.22 {
                    lerp_color(wall_light, wall_mid, depth / 0.22)
                } else {
                    lerp_color(wall_mid, wall_dark, ((depth - 0.22) / 0.78).min(1.0))
                };
                fill_poly(frame, &pts, c);
            }

            // 3. Hardware buttons & ports (ROG Phone 9 layout)
            let btn_slices = if self.moving { 2 } else { 6 };
            match self.orientation {
                PhoneOrientation::Portrait => {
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
                        draw_3d_side_button(
                            frame,
                            &proj,
                            VOLUME_Y,
                            VOLUME_H,
                            8.5,
                            btn_slices,
                            SideButtonEdge::Right,
                            Color::from_rgb8(28, 56, 58),
                            lerp_color(wall_light, Color::WHITE, 0.15),
                            wall_dark,
                        );
                        draw_3d_side_button(
                            frame,
                            &proj,
                            POWER_Y,
                            POWER_H,
                            10.5,
                            btn_slices,
                            SideButtonEdge::Right,
                            rog_crimson,
                            Color::from_rgb8(255, 110, 128),
                            Color::from_rgb8(110, 18, 30),
                        );
                    }
                    if self.pose.yaw < 5.0 {
                        for &ay in &[92.0, 1116.0] {
                            let band = proj.project_quad_z_band(
                                -0.5,
                                1.5,
                                ay,
                                ay + 6.0,
                                -3.0,
                                -THICKNESS + 3.0,
                            );
                            fill_poly(frame, &band, Color::from_rgba(0.02, 0.07, 0.08, 0.72));
                        }
                        // Side AirTrigger USB-C port & SIM tray recess on left wall
                        let usbc = proj.project_quad_z_band(
                            -0.8,
                            1.5,
                            690.0,
                            782.0,
                            -19.0,
                            -41.0,
                        );
                        fill_poly(frame, &usbc, Color::from_rgb8(8, 16, 18));
                        draw_3d_side_button(
                            frame,
                            &proj,
                            VOLUME_Y,
                            VOLUME_H,
                            8.5,
                            btn_slices,
                            SideButtonEdge::Left,
                            Color::from_rgb8(28, 56, 58),
                            lerp_color(wall_light, Color::WHITE, 0.15),
                            wall_dark,
                        );
                        draw_3d_side_button(
                            frame,
                            &proj,
                            POWER_Y,
                            POWER_H,
                            10.5,
                            btn_slices,
                            SideButtonEdge::Left,
                            rog_crimson,
                            Color::from_rgb8(255, 110, 128),
                            Color::from_rgb8(110, 18, 30),
                        );
                    }
                }
                PhoneOrientation::Landscape | PhoneOrientation::Tablet => {
                    // Right-wall USB-C, 3.5mm jack & speaker grille holes
                    if self.pose.yaw > -6.0 {
                        let hw = Color::from_rgb8(10, 18, 20);
                        // 3.5mm jack
                        let jack = proj.project_rounded_rect(fw - 1.5, 112.0, 3.0, 26.0, 1.5, -THICKNESS * 0.5, 2);
                        fill_poly(frame, &jack, hw);
                        // Off-center USB-C port
                        let usbc = proj.project_quad_z_band(fw - 1.5, fw + 0.8, fh * 0.5 - 46.0, fh * 0.5 + 46.0, -18.0, -42.0);
                        fill_poly(frame, &usbc, hw);
                        // Speaker grille holes
                        for i in 0..5 {
                            let sy = fh * 0.5 + 68.0 + (i as f32) * 26.0;
                            let sp = proj.project_quad_z_band(fw - 1.5, fw + 0.5, sy, sy + 12.0, -24.0, -36.0);
                            fill_poly(frame, &sp, hw);
                        }
                    }
                    // Top-edge Volume rocker & ROG crimson Power button
                    draw_3d_side_button(
                        frame,
                        &proj,
                        VOLUME_Y,
                        VOLUME_H,
                        8.0,
                        btn_slices,
                        SideButtonEdge::Top,
                        Color::from_rgb8(28, 56, 58),
                        lerp_color(wall_light, Color::WHITE, 0.15),
                        wall_dark,
                    );
                    draw_3d_side_button(
                        frame,
                        &proj,
                        POWER_Y,
                        POWER_H,
                        10.0,
                        btn_slices,
                        SideButtonEdge::Top,
                        rog_crimson,
                        Color::from_rgb8(255, 110, 128),
                        Color::from_rgb8(110, 18, 30),
                    );
                }
            }

            // 4. Front metal rim + specular highlight
            let front_rim = proj.project_rounded_rect(0.0, 0.0, fw, fh, cr, 0.0, front_segs);
            fill_poly(frame, &front_rim, rim_col);
            let spec_rim = proj.project_rounded_rect(
                2.0,
                2.0,
                fw - 4.0,
                fh - 4.0,
                cr - 2.0,
                0.0,
                front_segs,
            );
            stroke_poly(frame, &spec_rim, lerp_color(wall_light, Color::WHITE, 0.35), 1.6);

            // 5. Obsidian dark glass bezel
            let glass = proj.project_rounded_rect(
                RIM_W,
                RIM_W,
                fw - RIM_W * 2.0,
                fh - RIM_W * 2.0,
                cr - RIM_W,
                0.0,
                front_segs,
            );
            fill_poly(frame, &glass, glass_col);

            let inner_glass = proj.project_rounded_rect(
                RIM_W + BEZEL_W - 1.0,
                RIM_W + BEZEL_W - 1.0,
                fw - (RIM_W + BEZEL_W - 1.0) * 2.0,
                fh - (RIM_W + BEZEL_W - 1.0) * 2.0,
                cr - SCREEN_INSET + 1.0,
                0.0,
                front_segs,
            );
            stroke_poly(frame, &inner_glass, Color::from_rgba(1.0, 1.0, 1.0, 0.14), 1.2);
        });
        vec![geom]
    }
}

#[derive(Clone, Copy)]
enum SideButtonEdge {
    Right,
    Left,
    Top,
}

#[allow(clippy::too_many_arguments)]
fn draw_3d_side_button(
    frame: &mut canvas::Frame,
    proj: &PhoneProjection,
    pos: f32,
    len: f32,
    stick: f32,
    slices: usize,
    edge: SideButtonEdge,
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
        let pts = match edge {
            SideButtonEdge::Top => proj.project_top_box(pos, len, stick, z0, z1),
            SideButtonEdge::Right => proj.project_side_box(pos, len, stick, z0, z1),
            SideButtonEdge::Left => proj.project_left_side_box(pos, len, stick, z0, z1),
        };
        let col = if i == 0 {
            highlight
        } else if i + 1 == slices {
            shadow
        } else {
            lerp_color(base, shadow, frac * 0.45)
        };
        fill_poly(frame, &pts, col);
    }
    let outer = match edge {
        SideButtonEdge::Top => proj.project_top_box(pos, len, stick, -12.0, -34.0),
        SideButtonEdge::Right => proj.project_side_box(pos, len, stick, -12.0, -34.0),
        SideButtonEdge::Left => proj.project_left_side_box(pos, len, stick, -12.0, -34.0),
    };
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
    pub orientation: PhoneOrientation,
    pub pose: PhonePose,
    pub x_shift: f32,
    pub y_lift: f32,
    pub peek_fraction: f32,
    pub center_vertical: bool,
    pub tex_gen: u64,
    pub pixels: Arc<Vec<u8>>,
}

#[derive(Default)]
pub struct PhoneShaderState {
    dragging: bool,
}

impl shader::Program<PhoneUiEvent> for PhoneScreenShader {
    type State = PhoneShaderState;
    type Primitive = PhoneScreenPrimitive;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<PhoneUiEvent>> {
        let proj = build_projection_oriented(
            PhoneViewTransform {
                orientation: self.orientation,
                pose: self.pose,
                peek_fraction: self.peek_fraction,
                x_shift: self.x_shift,
                y_lift: self.y_lift,
                pad: CHASSIS_PAD,
            },
            bounds.width,
            bounds.height,
            self.center_vertical,
        );
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.dragging
                    && let Some(p) = cursor.position_in(bounds)
                    && let Some((fx, _fy)) = proj.screen_to_face_unclamped(p.x, p.y)
                {
                    let (fw, _fh) = self.orientation.dims();
                    return Some(
                        Action::publish(PhoneUiEvent::DragFace(fx.clamp(0.0, fw))).and_capture(),
                    );
                }
                let face = cursor
                    .position_in(bounds)
                    .and_then(|p| proj.screen_to_face(p.x, p.y));
                Some(Action::publish(PhoneUiEvent::HoverFace(face)))
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_in(bounds) {
                    if let Some((fx, fy)) = proj.screen_to_face(p.x, p.y) {
                        state.dragging = true;
                        return Some(Action::publish(PhoneUiEvent::ClickFace(fx, fy)).and_capture());
                    }
                    if !proj.is_inside_chassis(p.x, p.y) {
                        state.dragging = false;
                        return Some(Action::publish(PhoneUiEvent::ClickOutside).and_capture());
                    }
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging {
                    state.dragging = false;
                    return Some(Action::publish(PhoneUiEvent::Release));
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
        let proj = build_projection_oriented(
            PhoneViewTransform {
                orientation: self.orientation,
                pose: self.pose,
                peek_fraction: self.peek_fraction,
                x_shift: self.x_shift,
                y_lift: self.y_lift,
                pad: CHASSIS_PAD,
            },
            bounds.width,
            bounds.height,
            self.center_vertical,
        );
        PhoneScreenPrimitive {
            orientation: self.orientation,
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
            let proj = build_projection_oriented(
                PhoneViewTransform {
                    orientation: self.orientation,
                    pose: self.pose,
                    peek_fraction: self.peek_fraction,
                    x_shift: self.x_shift,
                    y_lift: self.y_lift,
                    pad: CHASSIS_PAD,
                },
                bounds.width,
                bounds.height,
                self.center_vertical,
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
    pub orientation: PhoneOrientation,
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
    face_dims: [f32; 4],
}

fn uniforms_as_bytes(u: &ShaderUniforms) -> &[u8] {
    let ptr = (u as *const ShaderUniforms).cast::<u8>();
    // SAFETY: ShaderUniforms is #[repr(C)] plain f32 arrays with no padding.
    unsafe { std::slice::from_raw_parts(ptr, std::mem::size_of::<ShaderUniforms>()) }
}

struct TexSlot {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    uploaded_gen: u64,
}

pub struct PhoneScreenPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    portrait: TexSlot,
    landscape: TexSlot,
    tablet: TexSlot,
    is_srgb: bool,
}

fn create_tex_slot(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    uniform_buffer: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    w: u32,
    h: u32,
    label: &str,
) -> TexSlot {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    TexSlot {
        texture,
        bind_group,
        uploaded_gen: u64::MAX,
    }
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

        let portrait = create_tex_slot(
            device,
            &bgl,
            &uniform_buffer,
            &sampler,
            FACE_W as u32,
            FACE_H as u32,
            "wibu.phone_screen.portrait",
        );
        let landscape = create_tex_slot(
            device,
            &bgl,
            &uniform_buffer,
            &sampler,
            FACE_H as u32,
            FACE_W as u32,
            "wibu.phone_screen.landscape",
        );
        let (tab_w, tab_h) = PhoneOrientation::Tablet.tex_size();
        let tablet = create_tex_slot(
            device,
            &bgl,
            &uniform_buffer,
            &sampler,
            tab_w,
            tab_h,
            "wibu.phone_screen.tablet",
        );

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
            uniform_buffer,
            portrait,
            landscape,
            tablet,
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
        let (fw, fh) = self.orientation.dims();
        let (tw, th) = self.orientation.tex_size();
        let is_land = self.orientation.is_wide();
        let u = ShaderUniforms {
            inv_r0: [self.inv_face_h[0][0], self.inv_face_h[0][1], self.inv_face_h[0][2], 0.0],
            inv_r1: [self.inv_face_h[1][0], self.inv_face_h[1][1], self.inv_face_h[1][2], 0.0],
            inv_r2: [self.inv_face_h[2][0], self.inv_face_h[2][1], self.inv_face_h[2][2], 0.0],
            bounds_flags: [
                self.bounds_size.width,
                self.bounds_size.height,
                if pipeline.is_srgb { 1.0 } else { 0.0 },
                if is_land { 1.0 } else { 0.0 },
            ],
            face_dims: [
                fw,
                fh,
                self.orientation.corner_r() - SCREEN_INSET,
                if self.orientation == PhoneOrientation::Tablet { 1.0 } else { 0.0 },
            ],
        };
        queue.write_buffer(&pipeline.uniform_buffer, 0, uniforms_as_bytes(&u));

        let slot = match self.orientation {
            PhoneOrientation::Portrait => &mut pipeline.portrait,
            PhoneOrientation::Landscape => &mut pipeline.landscape,
            PhoneOrientation::Tablet => &mut pipeline.tablet,
        };
        if slot.uploaded_gen != self.tex_gen && self.pixels.len() == (tw * th * 4) as usize {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &slot.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(tw * 4),
                    rows_per_image: Some(th),
                },
                wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
            );
            slot.uploaded_gen = self.tex_gen;
        }
    }

    fn draw(
        &self,
        pipeline: &Self::Pipeline,
        render_pass: &mut wgpu::RenderPass<'_>,
    ) -> bool {
        let slot = match self.orientation {
            PhoneOrientation::Portrait => &pipeline.portrait,
            PhoneOrientation::Landscape => &pipeline.landscape,
            PhoneOrientation::Tablet => &pipeline.tablet,
        };
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &slot.bind_group, &[]);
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
    face_dims: vec4<f32>,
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

    let fw = u.face_dims.x;
    let fh = u.face_dims.y;
    let uv = vec2<f32>(fx / fw, fy / fh);
    var col = textureSample(screen_tex, screen_samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)));

    let center = vec2<f32>(fw * 0.5, fh * 0.5);
    let half_inner = center - vec2<f32>(13.0, 13.0);
    let inner_r = u.face_dims.z;
    let is_tablet = u.face_dims.w > 0.5;
    let d_screen = sd_rounded_box(vec2<f32>(fx, fy) - center, half_inner, inner_r);
    let aa = max(fwidth(d_screen), 0.9);
    let screen_alpha = 1.0 - smoothstep(-aa, aa, d_screen);
    if (screen_alpha <= 0.001) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let is_land = u.bounds_flags.w > 0.5;
    let cam_pos = select(vec2<f32>(fw * 0.5, 27.0), vec2<f32>(27.0, fh * 0.5), is_land);
    let cam_dist = length(vec2<f32>(fx, fy) - cam_pos);
    if (cam_dist < 11.2) {
        let bezel_k = 1.0 - smoothstep(9.5, 10.8, cam_dist);
        let lens_k = 1.0 - smoothstep(4.8, 5.8, cam_dist);
        let glint_dist = length(vec2<f32>(fx, fy) - (cam_pos - vec2<f32>(1.8, 1.8)));
        let glint_k = 1.0 - smoothstep(1.2, 2.2, glint_dist);
        var cam_col = vec3<f32>(0.05, 0.09, 0.10);
        cam_col = mix(cam_col, vec3<f32>(0.08, 0.24, 0.30), lens_k);
        cam_col = mix(cam_col, vec3<f32>(0.75, 0.96, 1.00), glint_k * 0.85);
        col = vec4<f32>(mix(col.rgb, cam_col, bezel_k), max(col.a, bezel_k));
    }

    if (!is_tablet) {
        let slit_d = select(
            sd_rounded_box(vec2<f32>(fx - fw * 0.5, fy - 14.2), vec2<f32>(40.0, 1.2), 1.0),
            sd_rounded_box(vec2<f32>(fx - 14.2, fy - fh * 0.5), vec2<f32>(1.2, 40.0), 1.0),
            is_land
        );
        let slit_k = (1.0 - smoothstep(-0.7, 0.7, slit_d)) * 0.88;
        col = vec4<f32>(mix(col.rgb, vec3<f32>(0.04, 0.08, 0.09), slit_k), max(col.a, slit_k));
    }

    var out_col = col * screen_alpha;
    if (u.bounds_flags.z > 0.5 && out_col.a > 0.0001) {
        let straight = clamp(out_col.rgb / out_col.a, vec3<f32>(0.0), vec3<f32>(1.0));
        let linear = pow(straight, vec3<f32>(2.2)) * out_col.a;
        out_col = vec4<f32>(linear, out_col.a);
    }
    return out_col;
}
"#;
