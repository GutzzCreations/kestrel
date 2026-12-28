//! A window full of motion, for testing window capture and comparing recorders.

use kestrel::gpu::Gpu;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct3D11::*, Dxgi::{Common::*, *}},
        UI::WindowsAndMessaging::*,
    },
    core::{Interface, w},
};

unsafe extern "system" fn handle(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_DESTROY {
            PostQuitMessage(0);
        }
        DefWindowProcW(h, m, w, l)
    }
}

fn main() {
    let gpu = Gpu::new().unwrap();
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(handle), lpszClassName: w!("KestrelMotion"), ..Default::default() };
        RegisterClassW(&class);
        let (style, name) = (WS_OVERLAPPEDWINDOW, w!("Kestrel motion test"));
        let hwnd =
            CreateWindowExW(WS_EX_NOACTIVATE, class.lpszClassName, name, style, 60, 60, 1296, 759, None, None, None, None)
                .unwrap();
        // Behind the other windows, so it is out of the way. Capture works all the same.
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let factory: IDXGIFactory2 =
            gpu.device.cast::<IDXGIDevice>().unwrap().GetAdapter().unwrap().GetParent().unwrap();
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: 1280,
            Height: 720,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        let swap = factory.CreateSwapChainForHwnd(&gpu.device, hwnd, &desc, None, None).unwrap();
        let ctx: ID3D11DeviceContext1 = gpu.ctx.cast().unwrap();
        let start = std::time::Instant::now();
        let mut msg = MSG::default();
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                DispatchMessageW(&msg);
            }
            let t = start.elapsed().as_secs_f32();
            let back: ID3D11Texture2D = swap.GetBuffer(0).unwrap();
            let view = gpu.rtv(&back, None).unwrap();
            ctx.ClearRenderTargetView(&view, &[0.05, 0.07, 0.15, 1.0]);
            for i in 0..60 {
                let a = t * (0.6 + i as f32 * 0.05) + i as f32;
                let (x, y) = (640.0 + 560.0 * a.cos(), 360.0 + 300.0 * (a * 1.3).sin());
                let c = |k: f32| 0.5 + 0.5 * (i as f32 * 0.7 + k).sin();
                let r = RECT { left: x as i32 - 40, top: y as i32 - 30, right: x as i32 + 40, bottom: y as i32 + 30 };
                ctx.ClearView(&view, &[c(0.0), c(2.0), c(4.0), 1.0], Some(&[r]));
            }
            if swap.Present(1, DXGI_PRESENT(0)) == DXGI_STATUS_OCCLUDED {
                std::thread::sleep(std::time::Duration::from_millis(6));
            }
        }
    }
}
