//! The one Direct3D 11 device shared by capture, compositing, encoding and the UI.

use parking_lot::Mutex;
use std::sync::Arc;
use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, IDXGIDevice1},
        },
    },
    core::{Interface, Result},
};

#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    /// Go through `lock` for anything longer than a single call.
    pub ctx: ID3D11DeviceContext,
    pass: Arc<Mutex<()>>,
}

impl Gpu {
    pub fn new() -> Result<Self> {
        let (mut device, mut ctx) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )?;
        }
        let (device, ctx): (ID3D11Device, ID3D11DeviceContext) = (device.unwrap(), ctx.unwrap());
        unsafe {
            // Media Foundation and Windows Graphics Capture use the device from their own threads.
            let _ = ctx.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let _ = device.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1);
        }
        Ok(Self { device, ctx, pass: Arc::new(Mutex::new(())) })
    }

    /// Serializes our own multi-call passes, since they share pipeline state.
    pub fn lock(&self) -> parking_lot::MutexGuard<'_, ()> {
        self.pass.lock()
    }

    pub fn texture(
        &self,
        size: (u32, u32),
        format: DXGI_FORMAT,
        bind: D3D11_BIND_FLAG,
        data: Option<(&[u8], u32)>,
    ) -> Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind.0 as u32,
            ..Default::default()
        };
        if let Some((bytes, pitch)) = data {
            assert!(bytes.len() >= pitch as usize * size.1 as usize);
        }
        let init = data.map(|(bytes, pitch)| D3D11_SUBRESOURCE_DATA {
            pSysMem: bytes.as_ptr() as _,
            SysMemPitch: pitch,
            SysMemSlicePitch: 0,
        });
        let mut out = None;
        unsafe {
            self.device.CreateTexture2D(&desc, init.as_ref().map(|i| i as *const _), Some(&mut out))?;
        }
        Ok(out.unwrap())
    }

    /// A view of a texture. `format` picks the plane for NV12 and is otherwise `None`.
    pub fn srv(&self, tex: &ID3D11Texture2D, format: Option<DXGI_FORMAT>) -> Result<ID3D11ShaderResourceView> {
        let desc = format.map(|f| D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: f,
            ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 },
            },
        });
        let mut out = None;
        unsafe {
            self.device.CreateShaderResourceView(tex, desc.as_ref().map(|d| d as *const _), Some(&mut out))?;
        }
        Ok(out.unwrap())
    }

    pub fn rtv(&self, tex: &ID3D11Texture2D, format: Option<DXGI_FORMAT>) -> Result<ID3D11RenderTargetView> {
        let desc = format.map(|f| D3D11_RENDER_TARGET_VIEW_DESC {
            Format: f,
            ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_RENDER_TARGET_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_RTV { MipSlice: 0 } },
        });
        let mut out = None;
        unsafe {
            self.device.CreateRenderTargetView(tex, desc.as_ref().map(|d| d as *const _), Some(&mut out))?;
        }
        Ok(out.unwrap())
    }

    pub fn vertex_shader(&self, code: &[u8]) -> Result<ID3D11VertexShader> {
        let mut out = None;
        unsafe { self.device.CreateVertexShader(code, None, Some(&mut out))? };
        Ok(out.unwrap())
    }

    pub fn pixel_shader(&self, code: &[u8]) -> Result<ID3D11PixelShader> {
        let mut out = None;
        unsafe { self.device.CreatePixelShader(code, None, Some(&mut out))? };
        Ok(out.unwrap())
    }

    /// A buffer the CPU rewrites often.
    pub fn dynamic_buffer(&self, bytes: usize, bind: D3D11_BIND_FLAG) -> Result<ID3D11Buffer> {
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: bytes.next_multiple_of(16) as u32,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: bind.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            ..Default::default()
        };
        let mut out = None;
        unsafe { self.device.CreateBuffer(&desc, None, Some(&mut out))? };
        Ok(out.unwrap())
    }

    /// Replaces the contents of a dynamic buffer. `data` must fit.
    pub fn upload<T: bytemuck::NoUninit>(&self, buffer: &ID3D11Buffer, data: &[T]) -> Result<()> {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.ctx.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut map))?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), map.pData as *mut u8, bytes.len());
            self.ctx.Unmap(buffer, 0);
        }
        Ok(())
    }

    /// Clamp-to-edge sampler, linear or nearest.
    pub fn sampler(&self, linear: bool) -> Result<ID3D11SamplerState> {
        let desc = D3D11_SAMPLER_DESC {
            Filter: if linear { D3D11_FILTER_MIN_MAG_MIP_LINEAR } else { D3D11_FILTER_MIN_MAG_MIP_POINT },
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let mut out = None;
        unsafe { self.device.CreateSamplerState(&desc, Some(&mut out))? };
        Ok(out.unwrap())
    }

    /// Blend state for premultiplied alpha.
    pub fn premultiplied_blend(&self) -> Result<ID3D11BlendState> {
        let mut desc = D3D11_BLEND_DESC::default();
        desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_INV_DEST_ALPHA,
            DestBlendAlpha: D3D11_BLEND_ONE,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let mut out = None;
        unsafe { self.device.CreateBlendState(&desc, Some(&mut out))? };
        Ok(out.unwrap())
    }

    pub fn rasterizer(&self, scissor: bool) -> Result<ID3D11RasterizerState> {
        let desc = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            ScissorEnable: scissor.into(),
            DepthClipEnable: true.into(),
            ..Default::default()
        };
        let mut out = None;
        unsafe { self.device.CreateRasterizerState(&desc, Some(&mut out))? };
        Ok(out.unwrap())
    }

    pub fn viewport(&self, w: f32, h: f32) {
        let vp = D3D11_VIEWPORT { Width: w, Height: h, MaxDepth: 1.0, ..Default::default() };
        unsafe { self.ctx.RSSetViewports(Some(&[vp])) };
    }

    /// Copies a texture back to system memory as tightly packed rows. For tests and screenshots.
    pub fn read_back(&self, tex: &ID3D11Texture2D) -> Result<Vec<u8>> {
        unsafe {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut desc);
            let (rows, stride) = match desc.Format {
                DXGI_FORMAT_NV12 => (desc.Height * 3 / 2, desc.Width),
                DXGI_FORMAT_P010 => (desc.Height * 3 / 2, desc.Width * 2),
                DXGI_FORMAT_R16G16B16A16_FLOAT => (desc.Height, desc.Width * 8),
                _ => (desc.Height, desc.Width * 4),
            };
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut staging))?;
            let staging = staging.unwrap();
            self.ctx.CopyResource(&staging, tex);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let mut out = Vec::with_capacity((rows * stride) as usize);
            for y in 0..rows as usize {
                let row = (map.pData as *const u8).add(y * map.RowPitch as usize);
                out.extend_from_slice(std::slice::from_raw_parts(row, stride as usize));
            }
            self.ctx.Unmap(&staging, 0);
            Ok(out)
        }
    }
}

#[macro_export]
macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".cso"))
    };
}
