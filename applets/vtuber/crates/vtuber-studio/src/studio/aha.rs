use super::AvatarFrame;
use crate::rig::{JointMotion, Rig};
use crate::{body, cloth::Cloth, hair::Hair};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec3};
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt, TextureDataOrder},
    *,
};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 3],
    uv: [f32; 2],
    joints: [u16; 4],
    weights: [f32; 4],
    alpha: f32,
}
struct Batch {
    source: usize,
    garment: Buffer,
    deformed: Vec<[f32; 4]>,
    vertices: Buffer,
    indices: Buffer,
    count: u32,
    group: BindGroup,
    blend: bool,
}
struct Joint {
    name: String,
    motion: JointMotion,
    parent: Option<usize>,
    bind: Mat4,
}
pub struct Aha {
    hair: Hair,
    cloth: Cloth,
    joints: Vec<Joint>,
    order: Vec<usize>,
    palette: Buffer,
    pipelines: [RenderPipeline; 2],
    batches: Vec<Batch>,
    pub depth: TextureView,
}

impl Aha {
    pub fn new(
        device: &Device,
        queue: &Queue,
        format: TextureFormat,
        bytes: &[u8],
    ) -> Result<Self> {
        let glb = gltf::Gltf::from_slice(bytes)?;
        let data = glb.blob.as_deref().context("Missing Aha buffer")?;
        let skin = glb.skins().next().context("Missing Aha rig")?;
        ensure!(skin.joints().len() <= 400, "Rig exceeds joint limit");
        let mut parents = vec![None; glb.nodes().len()];
        for (i, node) in skin.joints().enumerate() {
            for child in node.children() {
                parents[child.index()] = Some(i);
            }
        }
        let inverse = skin
            .reader(|_| Some(data))
            .read_inverse_bind_matrices()
            .context("No bind matrices")?;
        let rig = Rig::load();
        let joints: Vec<_> = skin
            .joints()
            .zip(inverse)
            .map(|(node, m)| {
                let inverse = Mat4::from_cols_array_2d(&m);
                Joint {
                    name: node.name().unwrap_or_default().to_owned(),
                    motion: rig.joint(node.name().unwrap_or_default()),
                    parent: parents[node.index()],
                    bind: inverse.inverse(),
                }
            })
            .collect();
        let mut order: Vec<_> = (0..joints.len()).collect();
        order.sort_by_key(|&i| {
            std::iter::successors(joints[i].parent, |&p| joints[p].parent).count()
        });
        let palette = device.create_buffer(&BufferDescriptor {
            label: Some("Aha joint palette"),
            size: 400 * 64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Aha skinning"),
            source: ShaderSource::Wgsl(include_str!("skin.wgsl").into()),
        });
        let pipelines = [false, true].map(|blend| {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("Aha"),
                layout: None,
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[VertexBufferLayout {
                        array_stride: size_of::<Vertex>() as u64,
                        step_mode: VertexStepMode::Vertex,
                        attributes: &vertex_attr_array![
                            0 => Float32x3, 1 => Float32x2, 2 => Uint16x4, 3 => Float32x4, 4 => Float32
                        ],
                    }, VertexBufferLayout {
                        array_stride: 16,
                        step_mode: VertexStepMode::Vertex,
                        attributes: &vertex_attr_array![5 => Float32x4],
                    }],
                },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some(if blend { "translucent" } else { "solid" }),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState {
                        format,
                        blend: blend.then_some(BlendState::ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(DepthStencilState {
                    format: TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(!blend),
                    depth_compare: Some(CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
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
        let mut images = Vec::new();
        for image in glb.images() {
            let gltf::image::Source::View { view, .. } = image.source() else {
                anyhow::bail!("Expected embedded texture")
            };
            let rgba =
                image::load_from_memory(&data[view.offset()..view.offset() + view.length()])?
                    .into_rgba8();
            let tex = device.create_texture_with_data(
                queue,
                &texture(
                    rgba.width(),
                    rgba.height(),
                    if format.is_srgb() {
                        TextureFormat::Rgba8UnormSrgb
                    } else {
                        TextureFormat::Rgba8Unorm
                    },
                    TextureUsages::TEXTURE_BINDING,
                ),
                TextureDataOrder::LayerMajor,
                &rgba,
            );
            images.push(tex.create_view(&Default::default()));
        }
        let mut batches = Vec::new();
        for primitive in glb.meshes().flat_map(|m| m.primitives()) {
            let reader = primitive.reader(|_| Some(data));
            let material = primitive.material().pbr_metallic_roughness();
            let alpha = material.base_color_factor()[3];
            let vertices: Vec<_> = reader
                .read_positions()
                .context("positions")?
                .zip(reader.read_tex_coords(0).context("UVs")?.into_f32())
                .zip(reader.read_joints(0).context("joint indices")?.into_u16())
                .zip(reader.read_weights(0).context("weights")?.into_f32())
                .map(|(((pos, uv), joints), weights)| Vertex {
                    pos,
                    uv,
                    joints,
                    weights,
                    alpha,
                })
                .collect();
            let indices: Vec<_> = reader
                .read_indices()
                .context("indices")?
                .into_u32()
                .collect();
            let blend = primitive.material().alpha_mode() == gltf::material::AlphaMode::Blend;
            let image = material
                .base_color_texture()
                .context("atlas")?
                .texture()
                .source()
                .index();
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipelines[blend as usize].get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: palette.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::TextureView(&images[image]),
                    },
                    BindGroupEntry {
                        binding: 2,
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
            let deformed = vec![[0.; 4]; vertices.len()];
            batches.push(Batch {
                source: batches.len(),
                garment: buffer(
                    bytemuck::cast_slice(&deformed),
                    BufferUsages::VERTEX | BufferUsages::COPY_DST,
                ),
                vertices: buffer(bytemuck::cast_slice(&vertices), BufferUsages::VERTEX),
                indices: buffer(bytemuck::cast_slice(&indices), BufferUsages::INDEX),
                deformed,
                count: indices.len() as u32,
                group,
                blend,
            });
        }
        batches.sort_by_key(|b| b.blend);
        let bones = || {
            order.iter().map(|&i| {
                let j = &joints[i];
                (i, j.name.as_str(), j.parent, j.bind.w_axis.truncate())
            })
        };
        let hair = Hair::new(&glb, bones());
        let cloth = Cloth::new(&glb, bones())?;
        Ok(Self {
            hair,
            cloth,
            joints,
            order,
            palette,
            batches,
            pipelines,
            depth,
        })
    }
    pub(super) fn reset(&mut self) {
        self.hair.reset();
        self.cloth.reset();
    }
    pub fn prepare(&mut self, f: &AvatarFrame, zoom: f32, queue: &Queue) {
        let head = body::head_rotation(f);
        let height = 0.64 / zoom;
        let width = height * 16. / 9.;
        // Keep the bust framing unchanged, but include the trailing ribbon hem
        // when the user pulls back to a full dress view.
        let center = 1.49 - 0.20 * height - 0.24 * ((height - 0.9) / 0.9).clamp(0., 1.);
        let projection = glam::camera::rh::proj::directx::orthographic(
            -width / 2.,
            width / 2.,
            center - height / 2.,
            center + height / 2.,
            -3.,
            3.,
        ) * Mat4::from_rotation_y(f.view_yaw.to_radians());
        let mut matrices = [Mat4::IDENTITY; 400];
        for &i in &self.order {
            let j = &self.joints[i];
            let parent = j.parent.map_or(Mat4::IDENTITY, |p| matrices[p]);
            matrices[i] = if let Some(local) = body::local_rotation(&j.name, f, parent) {
                body::pivot(parent, j.bind, local)
            } else {
                let delta = j.motion.meters(f);
                if delta == Vec3::ZERO {
                    parent
                } else {
                    parent * Mat4::from_translation(delta)
                }
            };
        }
        self.cloth.apply(f.time, &mut matrices, f.cloth_low);
        self.hair
            .apply_with_fabric(f.time, head, &mut matrices, &self.cloth.fabric);
        for batch in &mut self.batches {
            if !self.cloth.bindings[batch.source].is_empty() {
                self.cloth
                    .deform(batch.source, &matrices, projection, &mut batch.deformed);
                queue.write_buffer(&batch.garment, 0, bytemuck::cast_slice(&batch.deformed));
            }
        }
        for matrix in &mut matrices[..self.joints.len()] {
            *matrix = projection * *matrix;
        }
        queue.write_buffer(
            &self.palette,
            0,
            bytemuck::cast_slice(&matrices.map(|m| m.to_cols_array())),
        );
    }
    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        for b in &self.batches {
            pass.set_pipeline(&self.pipelines[b.blend as usize]);
            pass.set_bind_group(0, &b.group, &[]);
            pass.set_vertex_buffer(0, b.vertices.slice(..));
            pass.set_vertex_buffer(1, b.garment.slice(..));
            pass.set_index_buffer(b.indices.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..b.count, 0, 0..1);
        }
    }
}
