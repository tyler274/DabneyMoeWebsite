use super::{
    AvatarFrame,
    model::{Model, Vertex},
};
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt, TextureDataOrder},
    *,
};

struct Batch {
    vertices: Buffer,
    indices: Buffer,
    group: BindGroup,
    pipeline: usize,
}
pub struct Render {
    pub model: Model,
    pub depth: TextureView,
    palettes: Vec<Buffer>,
    paints: Vec<Buffer>,
    pipelines: [RenderPipeline; 3],
    batches: Vec<Batch>,
    srgb: bool,
}
impl Render {
    pub fn new(device: &Device, queue: &Queue, format: TextureFormat, mut model: Model) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Avatar skinning and MToon"),
            source: ShaderSource::Wgsl(include_str!("avatar.wgsl").into()),
        });
        let pipelines=[(false,true),(true,false),(true,true)].map(|(blend,write)|device.create_render_pipeline(&RenderPipelineDescriptor{
            label:Some("Imported avatar"),layout:None,
            vertex:VertexState{module:&shader,entry_point:Some("vertex"),compilation_options:Default::default(),buffers:&[VertexBufferLayout{array_stride:size_of::<Vertex>() as u64,step_mode:VertexStepMode::Vertex,attributes:&vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2,3=>Uint16x4,4=>Float32x4]}]},
            fragment:Some(FragmentState{module:&shader,entry_point:Some("fragment"),compilation_options:Default::default(),targets:&[Some(ColorTargetState{format,blend:blend.then_some(BlendState::ALPHA_BLENDING),write_mask:ColorWrites::ALL})]}),
            primitive:Default::default(),depth_stencil:Some(DepthStencilState{format:TextureFormat::Depth24Plus,depth_write_enabled:Some(write),depth_compare:Some(CompareFunction::LessEqual),stencil:Default::default(),bias:Default::default()}),multisample:Default::default(),multiview_mask:None,cache:None,
        }));
        let texture = |width, height, format, usage| TextureDescriptor {
            label: None,
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        };
        let depth = device
            .create_texture(&texture(
                1280,
                720,
                TextureFormat::Depth24Plus,
                TextureUsages::RENDER_ATTACHMENT,
            ))
            .create_view(&Default::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let white = model.images.len();
        model
            .images
            .push(image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])));
        let images: Vec<_> = model
            .images
            .drain(..)
            .map(|rgba| {
                device
                    .create_texture_with_data(
                        queue,
                        &texture(
                            rgba.width(),
                            rgba.height(),
                            TextureFormat::Rgba8UnormSrgb,
                            TextureUsages::TEXTURE_BINDING,
                        ),
                        TextureDataOrder::LayerMajor,
                        &rgba,
                    )
                    .create_view(&Default::default())
            })
            .collect();
        let uniform = |size| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let palettes: Vec<_> = model.skins.iter().map(|_| uniform(400 * 64)).collect();
        let paints: Vec<_> = model.materials.iter().map(|_| uniform(144)).collect();
        let mut batches = vec![];
        for batch in &model.primitives {
            let material = &model.materials[batch.material];
            let pipeline = if material.blend {
                1 + usize::from(material.depth_write)
            } else {
                0
            };
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipelines[pipeline].get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: palettes[batch.skin].as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: paints[batch.material].as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: BindingResource::TextureView(
                            &images[material.texture.unwrap_or(white)],
                        ),
                    },
                    BindGroupEntry {
                        binding: 3,
                        resource: BindingResource::TextureView(
                            &images[material.shade_texture.unwrap_or(white)],
                        ),
                    },
                    BindGroupEntry {
                        binding: 4,
                        resource: BindingResource::Sampler(&sampler),
                    },
                ],
            });
            let buffer = |contents, usage| {
                device.create_buffer_init(&BufferInitDescriptor {
                    label: None,
                    contents,
                    usage,
                })
            };
            batches.push(Batch {
                vertices: buffer(
                    bytemuck::cast_slice(&batch.vertices),
                    BufferUsages::VERTEX | BufferUsages::COPY_DST,
                ),
                indices: buffer(bytemuck::cast_slice(&batch.indices), BufferUsages::INDEX),
                group,
                pipeline,
            });
        }
        Self {
            model,
            depth,
            palettes,
            paints,
            pipelines,
            batches,
            srgb: format.is_srgb(),
        }
    }
    pub fn prepare(&mut self, pose: &AvatarFrame, dt: f32, zoom: f32, queue: &Queue) {
        self.model.update(pose, dt);
        let projection = self.model.projection(zoom).to_cols_array_2d();
        let mut matrices = [[0.; 16]; 400];
        for (skin, buffer) in self.model.skins.iter().zip(&self.palettes) {
            for (out, &(node, inv)) in matrices.iter_mut().zip(&skin.joints) {
                *out = (self.model.rig.world[node] * inv).to_cols_array();
            }
            queue.write_buffer(
                buffer,
                0,
                bytemuck::cast_slice(&matrices[..skin.joints.len()]),
            );
        }
        for (material, buffer) in self.model.materials.iter().zip(&self.paints) {
            let p = material.paint;
            let values = [
                projection[0],
                projection[1],
                projection[2],
                projection[3],
                p.color,
                [p.shade[0], p.shade[1], p.shade[2], 0.],
                [
                    p.emission[0],
                    p.emission[1],
                    p.emission[2],
                    u8::from(self.srgb) as f32,
                ],
                p.uv,
                [
                    material.cutoff,
                    material.shift,
                    material.toony,
                    u8::from(material.toon) as f32,
                ],
            ];
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&values));
        }
        for (batch, primitive) in self.batches.iter().zip(&self.model.primitives) {
            if primitive.changed {
                queue.write_buffer(
                    &batch.vertices,
                    0,
                    bytemuck::cast_slice(&primitive.vertices),
                );
            }
        }
    }
    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        for (batch, p) in self.batches.iter().zip(&self.model.primitives) {
            pass.set_pipeline(&self.pipelines[batch.pipeline]);
            pass.set_bind_group(0, &batch.group, &[]);
            pass.set_vertex_buffer(0, batch.vertices.slice(..));
            pass.set_index_buffer(batch.indices.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..p.indices.len() as u32, 0, 0..1);
        }
    }
}
