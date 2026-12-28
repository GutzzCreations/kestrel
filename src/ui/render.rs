//! Draws egui output with Direct3D 11.
//!
//! Layout runs only when something in the interface changes. The preview and the audio meters are
//! callbacks that read live state, so new frames replay the last geometry without any layout,
//! tessellation or upload.

use crate::{
    model::CHANNELS,
    engine::{
        Shared,
        compositor::{Mode, Quad},
    },
    gpu::Gpu,
    shader,
};
use bytemuck::{Pod, Zeroable};
use egui::{
    ClippedPrimitive, Color32, Rect, TextureId,
    epaint::{ImageData, ImageDelta, Primitive, Vertex},
};
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP},
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, Result, s},
};

/// Parts of the interface that read engine state while drawing.
#[derive(Clone, Copy, Debug)]
pub enum Live {
    /// The scene being worked on.
    Preview,
    /// The scene on the air, in studio mode.
    Program,
    Meter { channel: usize, colors: [Color32; 4] },
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Level {
    pub level: f32,
    pub peak: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeterConstants {
    rect: [f32; 4],
    colors: [[f32; 4]; 4],
    size: [f32; 2],
    level: f32,
    peak: f32,
}

enum Draw {
    Mesh { clip: Rect, texture: TextureId, first_index: u32, indices: u32, base_vertex: i32 },
    Live { clip: Rect, rect: Rect, what: Live },
}

struct Pipeline {
    layout: ID3D11InputLayout,
    ui_vs: ID3D11VertexShader,
    ui_ps: ID3D11PixelShader,
    quad_vs: ID3D11VertexShader,
    quad_ps: ID3D11PixelShader,
    meter_vs: ID3D11VertexShader,
    meter_ps: ID3D11PixelShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
}

pub struct Renderer {
    gpu: Gpu,
    p: Pipeline,
    swap: IDXGISwapChain1,
    target: Option<ID3D11RenderTargetView>,
    size: (u32, u32),
    textures: HashMap<TextureId, (ID3D11Texture2D, ID3D11ShaderResourceView)>,
    vertices: Option<(ID3D11Buffer, usize)>,
    indices: Option<(ID3D11Buffer, usize)>,
    draws: Vec<Draw>,
    scale: f32,
    /// A picture of how things looked before, and how much of it still shows.
    ghost: Option<(ID3D11ShaderResourceView, f32)>,
}

impl Renderer {
    pub fn new(gpu: &Gpu, hwnd: isize, size: (u32, u32)) -> Result<Self> {
        let element = |name, format, offset| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: name,
            Format: format,
            AlignedByteOffset: offset,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            ..Default::default()
        };
        let mut layout = None;
        let swap = unsafe {
            gpu.device.CreateInputLayout(
                &[
                    element(s!("POSITION"), DXGI_FORMAT_R32G32_FLOAT, 0),
                    element(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, 8),
                    element(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, 16),
                ],
                shader!("ui_vs"),
                Some(&mut layout),
            )?;
            let factory: IDXGIFactory2 = gpu.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0.max(1),
                Height: size.1.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_NONE,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            let hwnd = HWND(hwnd as _);
            let swap = factory.CreateSwapChainForHwnd(&gpu.device, hwnd, &desc, None, None)?;
            let _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            swap
        };
        let p = Pipeline {
            layout: layout.unwrap(),
            ui_vs: gpu.vertex_shader(shader!("ui_vs"))?,
            ui_ps: gpu.pixel_shader(shader!("ui_ps"))?,
            quad_vs: gpu.vertex_shader(shader!("quad_vs"))?,
            quad_ps: gpu.pixel_shader(shader!("quad_ps"))?,
            meter_vs: gpu.vertex_shader(shader!("meter_vs"))?,
            meter_ps: gpu.pixel_shader(shader!("meter_ps"))?,
            constants: gpu.dynamic_buffer(256, D3D11_BIND_CONSTANT_BUFFER)?,
            sampler: gpu.sampler(true)?,
            blend: gpu.premultiplied_blend()?,
            raster: gpu.rasterizer(true)?,
        };
        Ok(Self {
            gpu: gpu.clone(),
            p,
            swap,
            target: None,
            size,
            textures: HashMap::new(),
            vertices: None,
            indices: None,
            draws: Vec::new(),
            scale: 1.0,
            ghost: None,
        })
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        if size != self.size && size.0 > 0 && size.1 > 0 {
            (self.target, self.ghost) = (None, None);
            unsafe { self.swap.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))? };
            self.size = size;
        }
        Ok(())
    }

    pub fn set_texture(&mut self, id: TextureId, delta: &ImageDelta) -> Result<()> {
        let ImageData::Color(image) = &delta.image;
        let [w, h] = image.resolution().map(|v| v as u32);
        let bytes: &[u8] = bytemuck::cast_slice(image.pixels());
        match (delta.pos, self.textures.get(&id)) {
            (Some([x, y]), Some((tex, _))) => unsafe {
                let (x, y) = (x as u32, y as u32);
                let area = D3D11_BOX { left: x, top: y, front: 0, right: x + w, bottom: y + h, back: 1 };
                self.gpu.ctx.UpdateSubresource(tex, 0, Some(&area), bytes.as_ptr() as _, w * 4, 0);
            },
            _ => {
                let format = DXGI_FORMAT_R8G8B8A8_UNORM;
                let tex = self.gpu.texture((w, h), format, D3D11_BIND_SHADER_RESOURCE, Some((bytes, w * 4)))?;
                let view = self.gpu.srv(&tex, None)?;
                self.textures.insert(id, (tex, view));
            }
        }
        Ok(())
    }

    pub fn free_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }

    /// Replaces the interface geometry.
    pub fn set_geometry(&mut self, primitives: Vec<ClippedPrimitive>, scale: f32) -> Result<()> {
        self.scale = scale;
        self.draws.clear();
        let (mut v, mut i): (Vec<Vertex>, Vec<u32>) = (Vec::new(), Vec::new());
        for ClippedPrimitive { clip_rect: clip, primitive } in primitives {
            match primitive {
                Primitive::Mesh(m) => {
                    self.draws.push(Draw::Mesh {
                        clip,
                        texture: m.texture_id,
                        first_index: i.len() as u32,
                        indices: m.indices.len() as u32,
                        base_vertex: v.len() as i32,
                    });
                    v.extend_from_slice(&m.vertices);
                    i.extend_from_slice(&m.indices);
                }
                Primitive::Callback(c) => {
                    if let Some(what) = c.callback.downcast_ref::<Live>() {
                        self.draws.push(Draw::Live { clip, rect: c.rect, what: *what });
                    }
                }
                Primitive::Clear(_) => {}
            }
        }
        upload(&self.gpu, &mut self.vertices, bytemuck::cast_slice(&v), D3D11_BIND_VERTEX_BUFFER)?;
        upload(&self.gpu, &mut self.indices, bytemuck::cast_slice(&i), D3D11_BIND_INDEX_BUFFER)
    }

    /// Keeps a picture of the current geometry, to fade from it into what comes next.
    pub fn keep(&mut self, shared: &Shared, levels: &[Level; CHANNELS], clear: Color32) -> Result<()> {
        let bind = D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET;
        let picture = self.gpu.texture(self.size, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_FLAG(bind.0), None)?;
        let window = self.target.replace(self.gpu.rtv(&picture, None)?);
        let result = self.paint(shared, levels, clear);
        self.target = window;
        self.ghost = Some((self.gpu.srv(&picture, None)?, 1.0));
        result
    }

    /// How much of the kept picture shows. At nothing it is let go.
    pub fn fade(&mut self, share: f32) {
        self.ghost = self.ghost.take().filter(|_| share > 0.0).map(|(view, _)| (view, share));
    }

    /// Draws the current geometry with live content and shows it.
    pub fn draw(&mut self, shared: &Shared, levels: &[Level; CHANNELS], clear: Color32) -> Result<()> {
        self.paint(shared, levels, clear)?;
        // Waits for the display outside the lock, so it never holds up the engine.
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    /// Draws without showing, and returns the pixels.
    #[cfg(test)]
    pub fn snapshot(&mut self, shared: &Shared, levels: &[Level; CHANNELS], clear: Color32) -> Result<Vec<u8>> {
        self.paint(shared, levels, clear)?;
        let _pass = self.gpu.lock();
        let back: ID3D11Texture2D = unsafe { self.swap.GetBuffer(0)? };
        self.gpu.read_back(&back)
    }

    /// One pixel of a canvas, as blue, green, red and alpha.
    #[cfg(test)]
    pub fn pixel(&self, view: &ID3D11ShaderResourceView, at: (usize, usize)) -> [u8; 4] {
        let texture: ID3D11Texture2D = unsafe { view.GetResource().unwrap().cast().unwrap() };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        let i = (at.1 * desc.Width as usize + at.0) * 4;
        self.gpu.read_back(&texture).unwrap()[i..i + 4].try_into().unwrap()
    }

    fn paint(&mut self, shared: &Shared, levels: &[Level; CHANNELS], clear: Color32) -> Result<()> {
        let c = self.gpu.ctx.clone();
        if self.target.is_none() {
            let back: ID3D11Texture2D = unsafe { self.swap.GetBuffer(0)? };
            self.target = Some(self.gpu.rtv(&back, None)?);
        }
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let points = [w / self.scale, h / self.scale];
        let program = shared.canvas.lock().as_ref().map(|c| c.view.clone());
        let stage = shared.stage.lock().as_ref().map(|c| c.view.clone());
        let canvas = [stage.or(program.clone()), program];
        {
            let _pass = self.gpu.lock();
            unsafe {
                c.OMSetRenderTargets(Some(&[self.target.clone()]), None);
                let f = clear.to_array().map(|v| v as f32 / 255.0);
                c.ClearRenderTargetView(self.target.as_ref().unwrap(), &f);
                self.gpu.viewport(w, h);
                c.RSSetState(&self.p.raster);
                c.OMSetBlendState(&self.p.blend, None, u32::MAX);
                c.OMSetDepthStencilState(None, 0);
                c.PSSetSamplers(0, Some(&[Some(self.p.sampler.clone())]));
                let constants = [Some(self.p.constants.clone())];
                c.VSSetConstantBuffers(0, Some(&constants));
                c.PSSetConstantBuffers(0, Some(&constants));
                let mut in_mesh = false;
                for d in &self.draws {
                    let clip = match d {
                        Draw::Mesh { clip, .. } => *clip,
                        Draw::Live { clip, rect, .. } => clip.intersect(*rect),
                    };
                    let scissor = windows::Win32::Foundation::RECT {
                        left: (clip.min.x * self.scale).round().clamp(0.0, w) as i32,
                        top: (clip.min.y * self.scale).round().clamp(0.0, h) as i32,
                        right: (clip.max.x * self.scale).round().clamp(0.0, w) as i32,
                        bottom: (clip.max.y * self.scale).round().clamp(0.0, h) as i32,
                    };
                    if scissor.left >= scissor.right || scissor.top >= scissor.bottom {
                        continue;
                    }
                    c.RSSetScissorRects(Some(&[scissor]));
                    match d {
                        Draw::Mesh { texture, first_index, indices, base_vertex, .. } => {
                            if !in_mesh {
                                self.begin_mesh(points)?;
                                in_mesh = true;
                            }
                            let view = self.textures.get(texture).map(|t| t.1.clone());
                            c.PSSetShaderResources(0, Some(&[view]));
                            c.DrawIndexed(*indices, *first_index, *base_vertex);
                        }
                        Draw::Live { rect, what, .. } => {
                            in_mesh = false;
                            self.draw_live(*rect, *what, points, &canvas, levels)?;
                        }
                    }
                }
                if let Some((view, share)) = &self.ghost {
                    let all = windows::Win32::Foundation::RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
                    c.RSSetScissorRects(Some(&[all]));
                    c.IASetInputLayout(None);
                    c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
                    self.gpu.upload(&self.p.constants, &[Quad::whole([-1.0, 1.0, 1.0, -1.0], Mode::Opaque).faded(*share)])?;
                    c.PSSetShaderResources(0, Some(&[Some(view.clone())]));
                    c.VSSetShader(&self.p.quad_vs, None);
                    c.PSSetShader(&self.p.quad_ps, None);
                    c.Draw(4, 0);
                }
                c.PSSetShaderResources(0, Some(&[None, None]));
                c.OMSetRenderTargets(None, None);
            }
        }
        Ok(())
    }

    fn begin_mesh(&self, points: [f32; 2]) -> Result<()> {
        let c = &self.gpu.ctx;
        self.gpu.upload(&self.p.constants, &[points[0], points[1], 0.0, 0.0])?;
        unsafe {
            c.IASetInputLayout(&self.p.layout);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            let vertices = self.vertices.as_ref().map(|b| b.0.clone());
            let (stride, offset) = (size_of::<Vertex>() as u32, 0);
            c.IASetVertexBuffers(0, 1, Some(&vertices), Some(&stride), Some(&offset));
            c.IASetIndexBuffer(self.indices.as_ref().map(|b| &b.0), DXGI_FORMAT_R32_UINT, 0);
            c.VSSetShader(&self.p.ui_vs, None);
            c.PSSetShader(&self.p.ui_ps, None);
        }
        Ok(())
    }

    fn draw_live(
        &self,
        r: Rect,
        what: Live,
        points: [f32; 2],
        canvas: &[Option<ID3D11ShaderResourceView>; 2],
        levels: &[Level; CHANNELS],
    ) -> Result<()> {
        let c = &self.gpu.ctx;
        let x = |v: f32| v / points[0] * 2.0 - 1.0;
        let y = |v: f32| 1.0 - v / points[1] * 2.0;
        let rect = [x(r.min.x), y(r.min.y), x(r.max.x), y(r.max.y)];
        unsafe {
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            match what {
                Live::Preview | Live::Program => {
                    let Some(view) = &canvas[matches!(what, Live::Program) as usize] else { return Ok(()) };
                    self.gpu.upload(&self.p.constants, &[Quad::whole(rect, Mode::Canvas)])?;
                    c.PSSetShaderResources(0, Some(&[Some(view.clone())]));
                    c.VSSetShader(&self.p.quad_vs, None);
                    c.PSSetShader(&self.p.quad_ps, None);
                }
                Live::Meter { channel, colors } => {
                    let l = levels[channel];
                    let m = MeterConstants {
                        rect,
                        colors: colors.map(|c| c.to_array().map(|v| v as f32 / 255.0)),
                        size: [r.width() * self.scale, r.height() * self.scale],
                        level: l.level,
                        peak: l.peak,
                    };
                    self.gpu.upload(&self.p.constants, &[m])?;
                    c.VSSetShader(&self.p.meter_vs, None);
                    c.PSSetShader(&self.p.meter_ps, None);
                }
            }
            c.Draw(4, 0);
        }
        Ok(())
    }
}

fn upload(gpu: &Gpu, slot: &mut Option<(ID3D11Buffer, usize)>, data: &[u8], bind: D3D11_BIND_FLAG) -> Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    if slot.as_ref().is_none_or(|(_, size)| *size < data.len()) {
        let size = data.len().next_power_of_two().max(1 << 16);
        *slot = Some((gpu.dynamic_buffer(size, bind)?, size));
    }
    gpu.upload(&slot.as_ref().unwrap().0, data)
}
