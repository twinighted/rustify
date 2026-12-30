//! The GPU splash pass. One fragment shader draws the whole intro over the
//! finished UI frame: orbiting notes and leaves, the logo with its wave mask,
//! ripples and particles, on pure black.

use std::sync::Mutex;

use bytemuck::{Pod, Zeroable};

use super::Renderer;

/// The wave mask rasterised from the official logo, 512 x 512 coverage values.
static MASK: Mutex<Option<(&'static [u8], u32, u32)>> = Mutex::new(None);

/// Sets the splash wave mask before the first window is created.
pub fn set_splash_mask(bytes: &'static [u8], width: u32, height: u32) {
    if width == 0 || height == 0 || bytes.len() < (width as usize) * (height as usize) {
        log::warn!("splash mask ignored: {} bytes for {width}x{height}", bytes.len());
        return;
    }
    if let Ok(mut slot) = MASK.lock() {
        *slot = Some((bytes, width, height));
    }
}

/// State of the splash for one frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct SplashScene {
    /// Seconds since the intro started.
    pub time: f32,
    /// Opacity of the whole splash over the UI, 0..1.
    pub fade: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    res: [f32; 2],
    time: f32,
    fade: f32,
}

pub(crate) struct SplashPass {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    _mask: wgpu::Texture,
}

impl SplashPass {
    /// Builds the splash pass inside a validation error scope. Any shader or
    /// pipeline error is caught and logged; the caller then runs without a
    /// splash instead of panicking on the error handler.
    pub(crate) fn try_new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Option<Self> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pass = Self::new(device, queue, format);
        let error = pollster::block_on(scope.pop());
        if let Some(e) = error {
            log::warn!("GPU splash disabled: {e}");
            return None;
        }
        Some(pass)
    }

    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("splash"),
            source: wgpu::ShaderSource::Wgsl(include_str!("splash.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("splash"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("splash"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("splash"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("splash"),
            size: std::mem::size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // The mask comes from the binary; a blank 1x1 mask is the safe fallback.
        static BLANK: [u8; 1] = [0];
        let (bytes, mw, mh) = MASK
            .lock()
            .ok()
            .and_then(|slot| *slot)
            .unwrap_or((&BLANK, 1, 1));
        let mask = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("splash mask"),
            size: wgpu::Extent3d { width: mw, height: mh, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &mask,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(mw), rows_per_image: Some(mh) },
            wgpu::Extent3d { width: mw, height: mh, depth_or_array_layers: 1 },
        );
        let view = mask.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("splash mask"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("splash"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        Self { pipeline, bind, uniform, _mask: mask }
    }
}

impl Renderer {
    /// Draws the splash over the frame just rendered into `target`. The target
    /// is loaded, not cleared, so the UI stays underneath while the splash fades.
    pub fn render_splash(&mut self, target: &wgpu::TextureView, scene: &SplashScene, w: u32, h: u32) {
        let Some(splash) = &self.splash else { return };
        let u = Uniform { res: [w as f32, h as f32], time: scene.time, fade: scene.fade.clamp(0.0, 1.0) };
        self.queue.write_buffer(&splash.uniform, 0, bytemuck::bytes_of(&u));
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("splash") });
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("splash"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            rp.set_pipeline(&splash.pipeline);
            rp.set_bind_group(0, &splash.bind, &[]);
            rp.draw(0..3, 0..1);
        }
        self.queue.submit(Some(enc.finish()));
    }
}
