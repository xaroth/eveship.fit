use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail, ensure};
use image::RgbaImage;
use wgpu::util::DeviceExt;

use crate::{Eye, Mesh, mesh::Vertex};

/// How much of their light the parts of the hull behind others keep.
const BEHIND: f64 = 0.15;
/// In metres, the same for every hull.
const GRID_CELL: f32 = 182.0;
/// How far the grid is under the middle of the hull, in its size, unless the hull reaches lower.
const GRID_DEPTH: f32 = 0.91;
/// The mean light is taken from a copy of this size, halved until one pixel is left.
const MEAN_SIZE: u32 = 128;

const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
const OUTPUT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// All it takes to draw a hull.
pub struct Model {
    pub mesh: Mesh,
    /// One for each part of the mesh.
    pub normal_maps: Vec<RgbaImage>,
    /// The faces of a cube map: +x, -x, +y, -y, +z, -z.
    pub nebula: Vec<RgbaImage>,
    pub grid: RgbaImage,
}

/// A square picture, as opaque BGRA.
pub struct Frame {
    pub size: u32,
    pub bgra: Vec<u8>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Scene {
    eye: [f32; 3],
    grid_height: f32,
    right: [f32; 3],
    grid_cell: f32,
    up: [f32; 3],
    hull_size: f32,
    forward: [f32; 3],
    padding: f32,
    hull_centre: [f32; 3],
    padding_end: f32,
}

struct Pipelines {
    nebula: wgpu::RenderPipeline,
    hull_behind: wgpu::RenderPipeline,
    /// Finds the nearest parts of the hull, without light.
    hull_depth: wgpu::RenderPipeline,
    hull_front: wgpu::RenderPipeline,
    grid: wgpu::RenderPipeline,
    shrink: wgpu::RenderPipeline,
    finish: wgpu::RenderPipeline,
}

/// The model on the GPU.
struct Loaded {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// The normal map of each part, and its indices.
    parts: Vec<(wgpu::BindGroup, std::ops::Range<u32>)>,
    nebula: wgpu::BindGroup,
    grid: wgpu::BindGroup,
    centre: [f32; 3],
    size: f32,
    reach: f32,
    grid_height: f32,
}

/// What is drawn to, for one size.
struct Targets {
    size: u32,
    light: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// Each half the size of the one before, with the bind group to draw it from that one.
    means: Vec<(wgpu::BindGroup, wgpu::TextureView)>,
    finish: wgpu::BindGroup,
    output: wgpu::Texture,
    readback: wgpu::Buffer,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Pipelines,
    scene: wgpu::Buffer,
    scene_group: wgpu::BindGroup,
    loaded: Option<Loaded>,
    targets: Option<Targets>,
    /// The first error `wgpu` found, of which it tells in the background.
    error: Arc<Mutex<Option<String>>>,
}

impl Renderer {
    /// Fails without a GPU, or a driver that stands in for one.
    pub fn new() -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("hologram"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))?;

        let error = Arc::new(Mutex::new(None));
        let found = error.clone();
        // It panics by default.
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            found.lock().expect("nothing panics while holding it").get_or_insert(error.to_string());
        }));

        let module = device.create_shader_module(wgpu::include_wgsl!("shaders.wgsl"));
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipelines = Pipelines::new(&device, &module, &scene_layout);
        let scene = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of::<Scene>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let scene_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &scene_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: scene.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        Ok(Self { device, queue, pipelines, scene, scene_group, loaded: None, targets: None, error })
    }

    /// Shows another hull from now on.
    pub fn load(&mut self, model: &Model) -> Result<()> {
        let Model { mesh, normal_maps, nebula, grid } = model;
        ensure!(normal_maps.len() == mesh.parts.len(), "a part of the hull has no normal map");
        ensure!(nebula.len() == 6, "a cube has six faces");

        let buffer = |contents: &[u8], usage| {
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage })
        };
        let group = |pipeline: &wgpu::RenderPipeline, images: &[RgbaImage]| {
            let view = self.upload(images);
            bind(&self.device, pipeline, &[&view])
        };
        let mut first = 0;
        let parts = mesh
            .parts
            .iter()
            .zip(normal_maps)
            .map(|(triangles, image)| {
                let range = first..first + triangles * 3;
                first = range.end;
                (group(&self.pipelines.hull_front, std::slice::from_ref(image)), range)
            })
            .collect();
        let cell = GRID_CELL / mesh.size;
        self.loaded = Some(Loaded {
            vertices: buffer(bytemuck::cast_slice(&mesh.vertices), wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(&mesh.indices), wgpu::BufferUsages::INDEX),
            parts,
            nebula: group(&self.pipelines.nebula, nebula),
            grid: group(&self.pipelines.grid, std::slice::from_ref(grid)),
            centre: mesh.centre,
            size: mesh.size,
            reach: mesh.radius / mesh.size,
            grid_height: (-GRID_DEPTH.max(cell / 2.0)).min((mesh.lowest - mesh.centre[1]) / mesh.size),
        });
        Ok(())
    }

    /// Draws the hull last loaded, and waits for it.
    pub fn draw(&mut self, eye: &Eye, size: u32) -> Result<Frame> {
        let size = size.clamp(1, self.device.limits().max_texture_dimension_2d);
        if self.targets.as_ref().is_none_or(|targets| targets.size != size) {
            self.targets = Some(Targets::new(&self.device, &self.pipelines, size));
        }
        let loaded = self.loaded.as_ref().context("no hull is loaded")?;
        let targets = self.targets.as_ref().expect("made above");
        self.queue.write_buffer(
            &self.scene,
            0,
            bytemuck::bytes_of(&Scene {
                eye: eye.position.map(|value| value * loaded.reach),
                grid_height: loaded.grid_height,
                right: eye.right,
                grid_cell: GRID_CELL / loaded.size,
                up: eye.up,
                hull_size: loaded.size,
                forward: eye.forward,
                padding: 0.0,
                hull_centre: loaded.centre,
                padding_end: 0.0,
            }),
        );

        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.draw_light(&mut encoder, loaded, targets);
        for (group, view) in &targets.means {
            self.draw_screen(&mut encoder, &self.pipelines.shrink, group, view);
        }
        let output = targets.output.create_view(&Default::default());
        self.draw_screen(&mut encoder, &self.pipelines.finish, &targets.finish, &output);
        encoder.copy_texture_to_buffer(
            targets.output.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &targets.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride(size)),
                    rows_per_image: None,
                },
            },
            extent(size, 1),
        );
        self.submit_and_read(encoder, targets)
    }

    fn draw_light(&self, encoder: &mut wgpu::CommandEncoder, loaded: &Loaded, targets: &Targets) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(attachment(&targets.light))],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.scene_group, &[]);
        pass.set_pipeline(&self.pipelines.nebula);
        pass.set_bind_group(1, &loaded.nebula, &[]);
        pass.draw(0..3, 0..1);

        pass.set_vertex_buffer(0, loaded.vertices.slice(..));
        pass.set_index_buffer(loaded.indices.slice(..), wgpu::IndexFormat::Uint32);
        for pipeline in [&self.pipelines.hull_behind, &self.pipelines.hull_depth, &self.pipelines.hull_front] {
            pass.set_pipeline(pipeline);
            for (normal_map, indices) in &loaded.parts {
                pass.set_bind_group(1, normal_map, &[]);
                pass.draw_indexed(indices.clone(), 0, 0..1);
            }
        }

        pass.set_pipeline(&self.pipelines.grid);
        pass.set_bind_group(1, &loaded.grid, &[]);
        pass.draw(0..4, 0..1);
    }

    fn draw_screen(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
        view: &wgpu::TextureView,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(attachment(view))],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.scene_group, &[]);
        pass.set_bind_group(1, group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn submit_and_read(&self, encoder: wgpu::CommandEncoder, targets: &Targets) -> Result<Frame> {
        self.queue.submit([encoder.finish()]);
        if let Some(error) = self.error.lock().expect("nothing panics while holding it").take() {
            bail!(error);
        }
        let slice = targets.readback.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        receiver.recv()??;

        let size = targets.size;
        let mut bgra = Vec::with_capacity((size * size * 4) as usize);
        {
            let mapped = slice.get_mapped_range()?;
            for row in mapped.chunks(stride(size) as usize) {
                bgra.extend_from_slice(&row[..(size * 4) as usize]);
            }
        }
        targets.readback.unmap();
        Ok(Frame { size, bgra })
    }

    /// One image, or the six of a cube, with its mipmaps.
    fn upload(&self, images: &[RgbaImage]) -> wgpu::TextureView {
        let (width, height) = images[0].dimensions();
        let levels = width.max(height).ilog2() + 1;
        let dimension =
            if images.len() == 6 { wgpu::TextureViewDimension::Cube } else { wgpu::TextureViewDimension::D2 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: images.len() as u32 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            // OpenGL wants to know from the start that it is a cube.
            texture_binding_view_dimension: Some(dimension),
        });
        for (layer, image) in images.iter().enumerate() {
            let mut image = std::borrow::Cow::Borrowed(image);
            for level in 0..levels {
                if level > 0 {
                    image = std::borrow::Cow::Owned(halve(&image));
                }
                let (width, height) = image.dimensions();
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: level,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    image.as_raw(),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                    wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                );
            }
        }
        texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(dimension), ..Default::default() })
    }
}

impl Pipelines {
    fn new(device: &wgpu::Device, module: &wgpu::ShaderModule, scene: &wgpu::BindGroupLayout) -> Self {
        let layout = |views: &[wgpu::TextureViewDimension]| {
            let entries: Vec<_> = views
                .iter()
                .zip(0..)
                .map(|(&view_dimension, binding)| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension,
                        multisampled: false,
                    },
                    count: None,
                })
                .collect();
            let textures =
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries });
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(scene), Some(&textures)],
                immediate_size: 0,
            })
        };
        let flat = layout(&[wgpu::TextureViewDimension::D2]);
        let cube = layout(&[wgpu::TextureViewDimension::Cube]);
        let two = layout(&[wgpu::TextureViewDimension::D2; 2]);

        // Everything adds light to what is behind it.
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let add = Some(wgpu::BlendState { color: add, alpha: add });
        let depth = |write| {
            Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(write),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            })
        };
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        let vertices = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        let make = |layout: &wgpu::PipelineLayout,
                    [vertex, fragment]: [&str; 2],
                    strength: Option<f64>,
                    primitive: wgpu::PrimitiveState,
                    depth_stencil: Option<wgpu::DepthStencilState>,
                    blend: Option<wgpu::BlendState>,
                    format: wgpu::TextureFormat| {
            let constants: Vec<_> = strength.map(|value| ("strength", value)).into_iter().collect();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: if vertex == "hull" { &vertices } else { &[] },
                },
                primitive,
                depth_stencil,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let plain = wgpu::PrimitiveState::default();
        let culled = wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..plain };
        let strip = wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..plain };
        let hull =
            |strength, write| make(&flat, ["hull", "draw_hull"], Some(strength), culled, depth(write), add, LIGHT);
        Self {
            nebula: make(&cube, ["screen", "draw_nebula"], None, plain, depth(false), add, LIGHT),
            hull_behind: hull(BEHIND, false),
            hull_depth: hull(0.0, true),
            hull_front: hull(1.0 - BEHIND, true),
            grid: make(&flat, ["grid", "draw_grid"], None, strip, depth(false), add, LIGHT),
            shrink: make(&flat, ["screen", "shrink"], None, plain, None, None, LIGHT),
            finish: make(&two, ["screen", "finish"], None, plain, None, None, OUTPUT),
        }
    }
}

impl Targets {
    fn new(device: &wgpu::Device, pipelines: &Pipelines, size: u32) -> Self {
        let texture = |size, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: extent(size, 1),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let view = |size, format, usage| texture(size, format, usage).create_view(&Default::default());
        let light = view(size, LIGHT, wgpu::TextureUsages::TEXTURE_BINDING);

        let mut means: Vec<(wgpu::BindGroup, wgpu::TextureView)> = Vec::new();
        let mut mean_size = MEAN_SIZE;
        while mean_size > 0 {
            let source = means.last().map_or(&light, |(_, view)| view);
            let group = bind(device, &pipelines.shrink, &[source]);
            means.push((group, view(mean_size, LIGHT, wgpu::TextureUsages::TEXTURE_BINDING)));
            mean_size /= 2;
        }
        let mean = &means.last().expect("there is at least one").1;
        Self {
            size,
            finish: bind(device, &pipelines.finish, &[&light, mean]),
            depth: view(size, DEPTH, wgpu::TextureUsages::empty()),
            output: texture(size, OUTPUT, wgpu::TextureUsages::COPY_SRC),
            readback: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(stride(size)) * u64::from(size),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
            light,
            means,
        }
    }
}

fn bind(device: &wgpu::Device, pipeline: &wgpu::RenderPipeline, views: &[&wgpu::TextureView]) -> wgpu::BindGroup {
    let entries: Vec<_> = views
        .iter()
        .zip(0..)
        .map(|(view, binding)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(1),
        entries: &entries,
    })
}

fn attachment(view: &wgpu::TextureView) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
    }
}

fn extent(size: u32, layers: u32) -> wgpu::Extent3d {
    wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers }
}

/// The bytes of a row in a buffer, which have to be a multiple of 256.
fn stride(size: u32) -> u32 {
    (size * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

fn halve(image: &RgbaImage) -> RgbaImage {
    let (width, height) = image.dimensions();
    RgbaImage::from_fn((width / 2).max(1), (height / 2).max(1), |x, y| {
        let mut sum = [0u32; 4];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let pixel = image.get_pixel((x * 2 + dx).min(width - 1), (y * 2 + dy).min(height - 1));
            for (sum, value) in sum.iter_mut().zip(pixel.0) {
                *sum += u32::from(value);
            }
        }
        image::Rgba(sum.map(|value| ((value + 2) / 4) as u8))
    })
}
