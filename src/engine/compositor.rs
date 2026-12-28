//! Draws sources onto the canvas and converts the canvas to NV12 for the encoder.

use crate::{
    gpu::Gpu,
    model::{ColorSpace, Filter, Transform, VideoSettings},
    shader,
};
use super::transition::Layer;
use bytemuck::{Pod, Zeroable};
use windows::{
    Win32::Graphics::{Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, Direct3D11::*, Dxgi::Common::*},
    core::Result,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Opaque = 0,
    Premultiplied = 1,
    Solid = 2,
    Nv12 = 3,
    /// Linear light where 1 is 80 nits. `Frame::color` starts with the brightness of the
    /// screen's white in nits.
    Linear = 4,
    /// A canvas, for showing on an ordinary screen.
    Canvas = 5,
}

/// What a source currently looks like.
#[derive(Clone)]
pub struct Frame {
    pub planes: [Option<ID3D11ShaderResourceView>; 2],
    pub mode: Mode,
    /// Visible size in pixels.
    pub size: (f32, f32),
    /// Texture size, which can be larger than the visible part.
    pub texture_size: (f32, f32),
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Quad {
    rect: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
    opacity: f32,
    mode: u32,
    pad: [u32; 2],
}

impl Quad {
    /// A whole texture drawn into `rect`, given in clip space.
    pub fn whole(rect: [f32; 4], mode: Mode) -> Self {
        Self { rect, uv: [0.0, 0.0, 1.0, 1.0], color: [0.0; 4], opacity: 1.0, mode: mode as u32, pad: [0; 2] }
    }

    pub fn faded(self, opacity: f32) -> Self {
        Self { opacity, ..self }
    }
}

pub struct Nv12Target {
    pub texture: ID3D11Texture2D,
    y: ID3D11RenderTargetView,
    uv: ID3D11RenderTargetView,
}

/// Pictures between the canvas and the encoder, needed when the recording has another size.
struct Scaling {
    /// Scaled sideways, then also down.
    steps: [(ID3D11ShaderResourceView, ID3D11RenderTargetView, (u32, u32)); 2],
}

pub struct Compositor {
    gpu: Gpu,
    pub size: (u32, u32),
    /// Brightness of white in nits, if the canvas can go above it. Values follow the usual curve
    /// for screens either way, so ordinary sources look and blend the same.
    pub hdr: Option<f32>,
    pub canvas: ID3D11Texture2D,
    pub canvas_srv: ID3D11ShaderResourceView,
    canvas_rtv: ID3D11RenderTargetView,
    quad_vs: ID3D11VertexShader,
    quad_ps: ID3D11PixelShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
}

/// Turns the canvas into frames for one encoder.
pub struct Converter {
    gpu: Gpu,
    output: Output,
    /// Size of the canvas.
    source: (u32, u32),
    /// Whether the canvas goes above white.
    hdr: bool,
    scaling: Option<Scaling>,
    vs: ID3D11VertexShader,
    scale_ps: ID3D11PixelShader,
    y_ps: ID3D11PixelShader,
    uv_ps: ID3D11PixelShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    raster: ID3D11RasterizerState,
}

/// How the finished picture is made from the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub size: (u32, u32),
    pub filter: Filter,
    pub color_space: ColorSpace,
    pub full_range: bool,
    /// Brightness of white and of the peak in nits.
    pub light: [f32; 2],
}

impl From<&VideoSettings> for Output {
    fn from(v: &VideoSettings) -> Self {
        let light = [v.hdr_white as f32, v.hdr_peak as f32];
        Self { size: (v.width, v.height), filter: v.filter, color_space: v.color_space, full_range: v.full_range, light }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Convert {
    /// Weights of red, green and blue in the brightness.
    luma: [f32; 4],
    /// Black level, brightness range, color range, and which way to scale.
    range: [f32; 4],
    source: [f32; 2],
    target: [f32; 2],
    filter: u32,
    center: f32,
    unit: f32,
    pad: u32,
    light: [f32; 4],
}

impl Compositor {
    pub fn new(gpu: &Gpu, size: (u32, u32), hdr: Option<f32>) -> Result<Self> {
        let (canvas, canvas_srv, canvas_rtv) = targets(gpu, size, hdr.is_some())?;
        Ok(Self {
            size,
            hdr,
            canvas,
            canvas_srv,
            canvas_rtv,
            quad_vs: gpu.vertex_shader(shader!("quad_vs"))?,
            quad_ps: gpu.pixel_shader(shader!("quad_ps"))?,
            constants: gpu.dynamic_buffer(size_of::<Quad>(), D3D11_BIND_CONSTANT_BUFFER)?,
            sampler: gpu.sampler(true)?,
            blend: gpu.premultiplied_blend()?,
            raster: gpu.rasterizer(false)?,
            gpu: gpu.clone(),
        })
    }

    /// Returns whether the canvas was replaced.
    pub fn resize(&mut self, size: (u32, u32), hdr: Option<f32>) -> Result<bool> {
        let changed = (size, hdr) != (self.size, self.hdr);
        if changed {
            (self.canvas, self.canvas_srv, self.canvas_rtv) = targets(&self.gpu, size, hdr.is_some())?;
            (self.size, self.hdr) = (size, hdr);
        }
        Ok(changed)
    }

    /// Draws finished pictures of two scenes over black.
    pub fn mix(&self, layers: &[Layer], old: &Self, new: &Self) -> Result<()> {
        let quads = layers.iter().map(|l| {
            let [x0, y0, x1, y1] = l.rect;
            let rect = [x0 * 2.0 - 1.0, 1.0 - y0 * 2.0, x1 * 2.0 - 1.0, 1.0 - y1 * 2.0];
            let q = Quad { uv: l.part, opacity: l.opacity, ..Quad::whole(rect, Mode::Opaque) };
            (q, [Some(if l.old { old } else { new }.canvas_srv.clone()), None])
        });
        self.paint([0.0, 0.0, 0.0, 1.0], quads)
    }

    /// The picture as ordinary screens show it, from top left as BGRA.
    pub fn picture(&self) -> Result<Vec<u8>> {
        if self.hdr.is_none() {
            return self.gpu.read_back(&self.canvas);
        }
        let plain = Self::new(&self.gpu, self.size, None)?;
        let q = Quad::whole([-1.0, 1.0, 1.0, -1.0], Mode::Canvas);
        plain.paint([0.0, 0.0, 0.0, 1.0], std::iter::once((q, [Some(self.canvas_srv.clone()), None])))?;
        self.gpu.read_back(&plain.canvas)
    }

    /// Takes over what another canvas shows right now.
    pub fn copy(&self, from: &Self) {
        let _pass = self.gpu.lock();
        unsafe { self.gpu.ctx.CopyResource(&self.canvas, &from.canvas) };
    }

    /// Redraws the canvas, bottom item first.
    pub fn draw<'a>(&self, items: impl Iterator<Item = (&'a Transform, &'a Frame)>) -> Result<()> {
        self.draw_on([0.0, 0.0, 0.0, 1.0], items)
    }

    pub fn draw_on<'a>(
        &self,
        back: [f32; 4],
        items: impl Iterator<Item = (&'a Transform, &'a Frame)>,
    ) -> Result<()> {
        let size = (self.size.0 as f32, self.size.1 as f32);
        let place = |(t, f): (&Transform, &Frame)| {
            let mut q = quad(t, f, size);
            if f.mode == Mode::Linear {
                // On an HDR canvas brightness stays what it is. Otherwise the screen's white is white.
                q.color = [80.0 / self.hdr.unwrap_or(f.color[0]), self.hdr.is_none() as u32 as f32, 0.0, 0.0];
            }
            (q, f.planes.clone())
        };
        self.paint(back, items.map(place))
    }

    fn paint(
        &self,
        back: [f32; 4],
        quads: impl Iterator<Item = (Quad, [Option<ID3D11ShaderResourceView>; 2])>,
    ) -> Result<()> {
        let _pass = self.gpu.lock();
        let c = &self.gpu.ctx;
        let (cw, ch) = (self.size.0 as f32, self.size.1 as f32);
        unsafe {
            c.OMSetRenderTargets(Some(&[Some(self.canvas_rtv.clone())]), None);
            c.ClearRenderTargetView(&self.canvas_rtv, &back);
            begin(&self.gpu, &self.quad_vs, &self.constants, &self.sampler, &self.raster);
            self.gpu.viewport(cw, ch);
            c.PSSetShader(&self.quad_ps, None);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            for (q, planes) in quads {
                self.gpu.upload(&self.constants, &[q])?;
                c.PSSetShaderResources(0, Some(&planes));
                c.Draw(4, 0);
            }
            c.PSSetShaderResources(0, Some(&[None, None]));
            c.OMSetRenderTargets(None, None);
        }
        Ok(())
    }
}

#[allow(clippy::type_complexity)]
fn targets(
    gpu: &Gpu,
    size: (u32, u32),
    hdr: bool,
) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView, ID3D11RenderTargetView)> {
    let bind = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
    let format = if hdr { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_B8G8R8A8_UNORM };
    let tex = gpu.texture(size, format, bind, None)?;
    let (srv, rtv) = (gpu.srv(&tex, None)?, gpu.rtv(&tex, None)?);
    Ok((tex, srv, rtv))
}

/// Sets what every pass has in common.
fn begin(
    gpu: &Gpu,
    vs: &ID3D11VertexShader,
    constants: &ID3D11Buffer,
    sampler: &ID3D11SamplerState,
    raster: &ID3D11RasterizerState,
) {
    let c = &gpu.ctx;
    unsafe {
        c.IASetInputLayout(None);
        c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        c.VSSetShader(vs, None);
        c.VSSetConstantBuffers(0, Some(&[Some(constants.clone())]));
        c.PSSetConstantBuffers(0, Some(&[Some(constants.clone())]));
        c.PSSetSamplers(0, Some(&[Some(sampler.clone())]));
        c.RSSetState(raster);
        c.OMSetDepthStencilState(None, 0);
    }
}

impl Converter {
    pub fn new(gpu: &Gpu, source: (u32, u32), hdr: bool, output: Output) -> Result<Self> {
        let to = output.size;
        // The plain filter needs no extra pass: the converter samples the canvas directly.
        let scaling = if to != source && output.filter != Filter::Bilinear {
            let step = |size| targets(gpu, size, hdr).map(|(_, srv, rtv)| (srv, rtv, size));
            Some(Scaling { steps: [step((to.0, source.1))?, step(to)?] })
        } else {
            None
        };
        let (y, uv) = if hdr || output.color_space.hdr() {
            (shader!("nv12_ps_y_hdr").as_slice(), shader!("nv12_ps_uv_hdr").as_slice())
        } else {
            (shader!("nv12_ps_y").as_slice(), shader!("nv12_ps_uv").as_slice())
        };
        Ok(Self {
            output,
            source,
            hdr,
            scaling,
            vs: gpu.vertex_shader(shader!("nv12_vs"))?,
            scale_ps: gpu.pixel_shader(shader!("nv12_ps_scale"))?,
            y_ps: gpu.pixel_shader(y)?,
            uv_ps: gpu.pixel_shader(uv)?,
            constants: gpu.dynamic_buffer(size_of::<Convert>(), D3D11_BIND_CONSTANT_BUFFER)?,
            sampler: gpu.sampler(true)?,
            raster: gpu.rasterizer(false)?,
            gpu: gpu.clone(),
        })
    }

    pub fn target(&self) -> Result<Nv12Target> {
        let bind = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
        let (whole, y, uv) = if self.output.color_space.hdr() {
            (DXGI_FORMAT_P010, DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM)
        } else {
            (DXGI_FORMAT_NV12, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM)
        };
        let texture = self.gpu.texture(self.output.size, whole, bind, None)?;
        Ok(Nv12Target {
            y: self.gpu.rtv(&texture, Some(y))?,
            uv: self.gpu.rtv(&texture, Some(uv))?,
            texture,
        })
    }

    fn upload(&self, sideways: bool) -> Result<()> {
        let o = &self.output;
        let (r, b) = match o.color_space {
            ColorSpace::Rec709 => (0.2126, 0.0722),
            ColorSpace::Rec601 => (0.299, 0.114),
            ColorSpace::Pq | ColorSpace::Hlg => (0.2627, 0.0593),
        };
        // Ten bits sit at the top of sixteen.
        let (more, unit) = if o.color_space.hdr() { (4.0, 65535.0 / 64.0) } else { (1.0, 255.0) };
        let largest = 256.0 * more - 1.0;
        let (black, brightness, color) =
            if o.full_range { (0.0, largest, largest) } else { (16.0 * more, 219.0 * more, 224.0 * more) };
        let curve = match o.color_space {
            ColorSpace::Pq => 1.0,
            ColorSpace::Hlg => 2.0,
            _ => 0.0,
        };
        let pair = |s: (u32, u32)| [s.0 as f32, s.1 as f32];
        let c = Convert {
            luma: [r, 1.0 - r - b, b, if self.hdr { 100.0 } else { 1.0 }],
            range: [black, brightness, color, sideways as u32 as f32],
            source: pair(self.source),
            target: pair(o.size),
            filter: o.filter as u32,
            center: 128.0 * more,
            unit,
            pad: 0,
            light: [o.light[0], o.light[1], curve, 0.0],
        };
        self.gpu.upload(&self.constants, &[c])
    }

    pub fn convert(&self, canvas: &ID3D11ShaderResourceView, target: &Nv12Target) -> Result<()> {
        let _pass = self.gpu.lock();
        let c = &self.gpu.ctx;
        let (w, h) = (self.output.size.0 as f32, self.output.size.1 as f32);
        unsafe {
            begin(&self.gpu, &self.vs, &self.constants, &self.sampler, &self.raster);
            c.OMSetBlendState(None, None, u32::MAX);
            let mut from = canvas;
            for (i, (srv, rtv, size)) in self.scaling.iter().flat_map(|s| &s.steps).enumerate() {
                self.upload(i == 0)?;
                c.PSSetShaderResources(0, Some(&[None]));
                c.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
                c.PSSetShaderResources(0, Some(&[Some(from.clone())]));
                self.gpu.viewport(size.0 as f32, size.1 as f32);
                c.PSSetShader(&self.scale_ps, None);
                c.Draw(4, 0);
                from = srv;
            }
            self.upload(false)?;
            c.PSSetShaderResources(0, Some(&[None]));
            for (ps, rtv, scale) in [(&self.y_ps, &target.y, 1.0), (&self.uv_ps, &target.uv, 0.5)] {
                c.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
                c.PSSetShaderResources(0, Some(&[Some(from.clone())]));
                self.gpu.viewport(w * scale, h * scale);
                c.PSSetShader(ps, None);
                c.Draw(4, 0);
            }
            c.PSSetShaderResources(0, Some(&[None]));
            c.OMSetRenderTargets(None, None);
        }
        Ok(())
    }
}

fn quad(t: &Transform, f: &Frame, canvas: (f32, f32)) -> Quad {
    let x = |v: f32| v / canvas.0 * 2.0 - 1.0;
    let y = |v: f32| 1.0 - v / canvas.1 * 2.0;
    let mut uv = [
        t.crop_l / f.texture_size.0,
        t.crop_t / f.texture_size.1,
        (f.size.0 - t.crop_r) / f.texture_size.0,
        (f.size.1 - t.crop_b) / f.texture_size.1,
    ];
    if t.flip_h {
        uv.swap(0, 2);
    }
    if t.flip_v {
        uv.swap(1, 3);
    }
    Quad {
        rect: [x(t.x), y(t.y), x(t.x + t.w), y(t.y + t.h)],
        uv,
        color: f.color,
        opacity: t.opacity.clamp(0.0, 1.0),
        mode: f.mode as u32,
        pad: [0; 2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(color: [f32; 4]) -> Frame {
        Frame { planes: [None, None], mode: Mode::Solid, size: (10.0, 10.0), texture_size: (10.0, 10.0), color }
    }

    fn output(size: (u32, u32)) -> Output {
        Output { size, filter: Filter::Bicubic, color_space: ColorSpace::Rec709, full_range: false, light: [300.0, 1000.0] }
    }

    fn at(d: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        d[(y * w + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn places_blends_crops_and_flips() {
        let gpu = Gpu::new().unwrap();
        let comp = Compositor::new(&gpu, (64, 64), None).unwrap();
        // Four texels: blue, green / red, white (BGRA).
        let px = [255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        let tex = gpu.texture((2, 2), DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_SHADER_RESOURCE, Some((&px, 8))).unwrap();
        let image = Frame {
            planes: [Some(gpu.srv(&tex, None).unwrap()), None],
            mode: Mode::Opaque,
            size: (2.0, 2.0),
            texture_size: (2.0, 2.0),
            color: [0.0; 4],
        };
        let base = Transform { w: 32.0, h: 32.0, ..Default::default() };
        let red = solid([1.0, 0.0, 0.0, 1.0]);
        let half = Transform { x: 32.0, opacity: 0.5, ..base };
        let flipped = Transform { y: 32.0, flip_h: true, ..base };
        let cropped = Transform { x: 32.0, y: 32.0, crop_l: 1.0, crop_t: 1.0, ..base };
        comp.draw([(&base, &red), (&half, &red), (&flipped, &image), (&cropped, &image)].into_iter()).unwrap();
        let d = gpu.read_back(&comp.canvas).unwrap();
        assert_eq!(at(&d, 64, 5, 5), [0, 0, 255, 255]);
        assert!((126..=129).contains(&at(&d, 64, 40, 5)[2]));
        assert_eq!(at(&d, 64, 40, 5)[3], 255);
        // Flipped: green is now top left. Cropped: only white is left.
        assert_eq!(at(&d, 64, 2, 34), [0, 255, 0, 255]);
        assert_eq!(at(&d, 64, 60, 60), [255, 255, 255, 255]);
    }

    #[test]
    fn nv12_matches_the_standards() {
        let gpu = Gpu::new().unwrap();
        let full = Transform { w: 64.0, h: 64.0, ..Default::default() };
        let (hd, sd) = (ColorSpace::Rec709, ColorSpace::Rec601);
        for (space, wide, rgb, want) in [
            (hd, false, [1.0, 1.0, 1.0], [235, 128, 128]),
            (hd, false, [0.0, 0.0, 0.0], [16, 128, 128]),
            (hd, false, [1.0, 0.0, 0.0], [63, 102, 240]),
            (hd, false, [0.0, 1.0, 0.0], [173, 42, 26]),
            (hd, false, [0.0, 0.0, 1.0], [32, 240, 118]),
            (hd, true, [1.0, 1.0, 1.0], [255, 128, 128]),
            (hd, true, [1.0, 0.0, 0.0], [54, 99, 255]),
            (sd, false, [1.0, 0.0, 0.0], [81, 90, 240]),
            (sd, true, [0.0, 0.0, 1.0], [29, 255, 107]),
        ] {
            let out = Output { color_space: space, full_range: wide, ..output((64, 64)) };
            let comp = Compositor::new(&gpu, (64, 64), None).unwrap();
            let conv = Converter::new(&gpu, (64, 64), false, out).unwrap();
            let target = conv.target().unwrap();
            let f = solid([rgb[0], rgb[1], rgb[2], 1.0]);
            comp.draw([(&full, &f)].into_iter()).unwrap();
            conv.convert(&comp.canvas_srv, &target).unwrap();
            let d = gpu.read_back(&target.texture).unwrap();
            let got = [d[64 * 32 + 32], d[64 * 64 + 64 * 16 + 32], d[64 * 64 + 64 * 16 + 33]];
            for (g, w) in got.iter().zip(want) {
                assert!((*g as i32 - w).abs() <= 2, "{rgb:?}: {got:?} vs {want:?}");
            }
        }
    }

    /// The PQ curve as the standard defines it, from nits to 0 to 1.
    fn pq(nits: f64) -> f64 {
        let y = (nits / 10_000.0).powf(2610.0 / 16384.0);
        ((3424.0 / 4096.0 + 2413.0 / 128.0 * y) / (1.0 + 2392.0 / 128.0 * y)).powf(2523.0 / 32.0)
    }

    #[test]
    fn hdr_has_the_brightness_it_should() {
        let gpu = Gpu::new().unwrap();
        let full = Transform { w: 64.0, h: 64.0, ..Default::default() };
        // A captured HDR screen: gray at so many nits.
        let screen = |nits: f32| {
            let px: Vec<u8> = (0..16).flat_map(|i| if i % 4 == 3 { [0, 0x3c] } else { half(nits / 80.0).to_le_bytes() }).collect();
            let tex = gpu.texture((2, 2), DXGI_FORMAT_R16G16B16A16_FLOAT, D3D11_BIND_SHADER_RESOURCE, Some((&px, 16))).unwrap();
            let planes = [Some(gpu.srv(&tex, None).unwrap()), None];
            Frame { planes, mode: Mode::Linear, ..solid([200.0, 0.0, 0.0, 0.0]) }
        };
        let white = solid([1.0; 4]);
        let scene = |f: &Frame, hdr, out| {
            let comp = Compositor::new(&gpu, (64, 64), hdr).unwrap();
            comp.draw([(&full, f)].into_iter()).unwrap();
            let conv = Converter::new(&gpu, (64, 64), hdr.is_some(), out).unwrap();
            let target = conv.target().unwrap();
            conv.convert(&comp.canvas_srv, &target).unwrap();
            (gpu.read_back(&target.texture).unwrap(), comp.picture().unwrap())
        };
        let ten = |d: &[u8], i: usize| u16::from_le_bytes([d[i * 2], d[i * 2 + 1]]) >> 6;
        let hdr = |space, wide| Output { color_space: space, full_range: wide, ..output((64, 64)) };
        // Ordinary white sits at 300 nits, captured light keeps its own, and nothing passes the peak.
        for (f, nits) in [(&white, 300.0), (&screen(300.0), 300.0), (&screen(80.0), 80.0), (&screen(900.0), 900.0), (&screen(4000.0), 1000.0)] {
            for (wide, want) in [(false, 64.0 + 876.0 * pq(nits)), (true, 1023.0 * pq(nits))] {
                let (d, _) = scene(f, Some(300.0), hdr(ColorSpace::Pq, wide));
                let got = [ten(&d, 64 * 32 + 32), ten(&d, 64 * 64 + 64 * 16 + 32), ten(&d, 64 * 64 + 64 * 16 + 33)];
                assert!((got[0] as f64 - want).abs() < 2.0, "{nits} nits: {got:?} instead of {want}");
                assert!(got[1].abs_diff(512) < 2 && got[2].abs_diff(512) < 2, "{got:?} has a tint");
            }
        }
        // Pure red of ordinary screens is a less extreme color among the wide ones.
        let (d, _) = scene(&solid([1.0, 0.0, 0.0, 1.0]), Some(300.0), hdr(ColorSpace::Pq, false));
        let [r, g, b] = [0.627404, 0.069097, 0.016391].map(|v| pq(v * 300.0));
        let y = 0.2627 * r + 0.678 * g + 0.0593 * b;
        let want = [64.0 + 876.0 * y, 512.0 + 896.0 * (b - y) / 1.8814, 512.0 + 896.0 * (r - y) / 1.4746];
        let got = [ten(&d, 64 * 32 + 32), ten(&d, 64 * 64 + 64 * 16 + 32), ten(&d, 64 * 64 + 64 * 16 + 33)];
        assert!(got.iter().zip(want).all(|(g, w)| (*g as f64 - w).abs() < 3.0), "{got:?} instead of {want:?}");
        // On a 1000 nit screen, HLG shows the peak at 1 and 203 nits at the level the standard names, 75%.
        for (nits, want) in [(1000.0, 1.0), (203.0, 0.75)] {
            let (d, _) = scene(&screen(nits), Some(300.0), hdr(ColorSpace::Hlg, false));
            let got = (ten(&d, 64 * 32 + 32) as f64 - 64.0) / 876.0;
            assert!((got - want).abs() < 0.005, "{nits} nits: {got}");
        }
        // Without HDR, the screen's own white becomes white, and an HDR canvas looks as it did before.
        let plain = output((64, 64));
        assert_eq!(scene(&screen(200.0), None, plain).0[64 * 32 + 32], 235);
        for color in [[1.0, 1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 1.0], [0.2, 0.5, 0.4, 1.0]] {
            let (a, b) = (scene(&solid(color), None, plain), scene(&solid(color), Some(300.0), plain));
            assert!(a.0.iter().zip(&b.0).all(|(a, b)| a.abs_diff(*b) <= 1));
            assert!(a.1.iter().zip(&b.1).all(|(a, b)| a.abs_diff(*b) <= 1));
        }
    }

    /// A positive number as a 16-bit float.
    fn half(v: f32) -> u16 {
        let bits = v.to_bits();
        ((((bits >> 23) as i32 - 112) as u32) << 10 | bits >> 13 & 0x3ff) as u16
    }

    #[test]
    fn every_filter_scales_without_shifting_or_aliasing() {
        let gpu = Gpu::new().unwrap();
        // Left half white, and thin lines on the right that must blend to gray.
        let px: Vec<u8> = (0..128 * 128).flat_map(|i| {
            let x = i % 128;
            [if x < 64 || x % 2 == 0 { 255u8 } else { 0 }; 4]
        }).collect();
        let tex = gpu.texture((128, 128), DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_SHADER_RESOURCE, Some((&px, 512))).unwrap();
        let image = Frame {
            planes: [Some(gpu.srv(&tex, None).unwrap()), None],
            mode: Mode::Opaque,
            size: (128.0, 128.0),
            texture_size: (128.0, 128.0),
            color: [0.0; 4],
        };
        let full = Transform { w: 128.0, h: 128.0, ..Default::default() };
        for filter in [Filter::Bilinear, Filter::Area, Filter::Bicubic, Filter::Lanczos] {
            let comp = Compositor::new(&gpu, (128, 128), None).unwrap();
            let conv = Converter::new(&gpu, (128, 128), false, Output { filter, ..output((64, 64)) }).unwrap();
            let target = conv.target().unwrap();
            comp.draw([(&full, &image)].into_iter()).unwrap();
            conv.convert(&comp.canvas_srv, &target).unwrap();
            let d = gpu.read_back(&target.texture).unwrap();
            let row = &d[64 * 32..][..64];
            assert!(row[2] >= 234 && row[28] >= 230, "{filter:?}: {row:?}");
            assert!(row[40..60].iter().all(|y| (120..=132).contains(y)), "{filter:?}: {row:?}");
        }
    }
}
