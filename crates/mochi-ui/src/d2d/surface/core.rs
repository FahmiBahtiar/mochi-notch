use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1RenderTarget,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2,
    IDXGISurface, IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SWP_NOACTIVATE, SWP_NOREDRAW, SWP_NOZORDER, SetWindowPos, ULW_ALPHA, UpdateLayeredWindow,
};
use windows_core::{BOOL, Interface};
use windows_numerics::Matrix3x2;

use super::super::{D2dFactories, LruCache};
use super::{D2dSurface, DirectCompResources, DirectCompSurface, SoftwareSurface, SurfaceBackend};

fn create_solid_brush(
    rt: &ID2D1RenderTarget,
) -> Option<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
    // SAFETY: Creating reusable solid color brush bound to `rt`.
    unsafe {
        rt.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            None,
        )
    }
    .ok()
}

fn bind_swapchain_target(
    d2d_ctx: &ID2D1DeviceContext,
    swap_chain: &IDXGISwapChain1,
    scale: f64,
) -> windows_core::Result<ID2D1Bitmap1> {
    let dpi = (96.0 * scale) as f32;
    // SAFETY: Acquiring backbuffer 0 as an `IDXGISurface` and binding it as the D2D target.
    unsafe {
        let surface: IDXGISurface = swap_chain.GetBuffer(0)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            colorContext: ManuallyDrop::new(None),
        };
        let bmp = d2d_ctx.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
        let _ = ManuallyDrop::into_inner(props.colorContext);
        d2d_ctx.SetTarget(&bmp);
        d2d_ctx.SetDpi(dpi, dpi);
        d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        Ok(bmp)
    }
}

fn build_directcomp_resources(
    d2d1_factory: &ID2D1Factory1,
    hwnd: HWND,
    cap_w: i32,
    cap_h: i32,
    scale: f64,
) -> windows_core::Result<(ID2D1RenderTarget, DirectCompResources)> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut d3d_opt: Option<ID3D11Device> = None;
    let mut is_hardware = true;
    // SAFETY: Creating hardware D3D11 device with BGRA support for Direct2D interop.
    let hw_res = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&raw mut d3d_opt),
            None,
            None,
        )
    };
    if hw_res.is_err() || d3d_opt.is_none() {
        is_hardware = false;
        d3d_opt = None;
        // SAFETY: Falling back to WARP D3D11 device if no hardware adapter is available.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&raw mut d3d_opt),
                None,
                None,
            )?;
        }
    }
    let d3d_device = d3d_opt.ok_or_else(windows_core::Error::from_thread)?;
    let dxgi_device: IDXGIDevice = d3d_device.cast()?;
    // SAFETY: Querying DXGI adapter and factory from the created DXGI device.
    let dxgi_factory: IDXGIFactory2 = unsafe { dxgi_device.GetAdapter()?.GetParent()? };

    // SAFETY: Creating Direct2D device and device context from `d2d1_factory` and `dxgi_device`.
    let d2d_device = unsafe { d2d1_factory.CreateDevice(&dxgi_device)? };
    // SAFETY: Creating single-threaded Direct2D device context.
    let d2d_ctx = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };

    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: cap_w.max(1) as u32,
        Height: cap_h.max(1) as u32,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: BOOL(0),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    // SAFETY: Creating flip-sequential premultiplied-alpha composition swapchain.
    let swap_chain =
        unsafe { dxgi_factory.CreateSwapChainForComposition(&d3d_device, &desc, None)? };
    let target_bitmap = bind_swapchain_target(&d2d_ctx, &swap_chain, scale)?;

    // SAFETY: Creating DirectComposition device, HWND target, and root visual bound to `swap_chain`.
    let (dcomp_device, dcomp_target, dcomp_visual) = unsafe {
        let dev: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
        let target = dev.CreateTargetForHwnd(hwnd, true)?;
        let visual = dev.CreateVisual()?;
        visual.SetContent(&swap_chain)?;
        target.SetRoot(&visual)?;
        dev.Commit()?;
        (dev, target, visual)
    };

    let rt: ID2D1RenderTarget = d2d_ctx.cast()?;
    Ok((
        rt,
        DirectCompResources {
            _d3d_device: d3d_device,
            _d2d_device: d2d_device,
            d2d_ctx,
            swap_chain,
            dcomp_device,
            _dcomp_target: dcomp_target,
            _dcomp_visual: dcomp_visual,
            target_bitmap: Some(target_bitmap),
            last_window_rect: (i32::MIN, i32::MIN, 0, 0),
            is_hardware,
        },
    ))
}

impl D2dSurface {
    /// Creates a software Direct2D DC render target backed by a 32-bit premultiplied DIBSection.
    /// Used for offscreen unit tests, PNG export (`--shots`), `SettingsWindow` (`BitBlt`),
    /// and fallback when DirectComposition is unavailable.
    pub fn new(
        factories: &D2dFactories,
        pixel_w: i32,
        pixel_h: i32,
        scale: f64,
    ) -> windows_core::Result<Self> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: (96.0 * scale) as f32,
            dpiY: (96.0 * scale) as f32,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        // SAFETY: `factories.d2d` is valid.
        let dc_rt = unsafe { factories.d2d.CreateDCRenderTarget(&props)? };
        let rt: ID2D1RenderTarget = dc_rt.cast()?;
        let solid_brush = create_solid_brush(&rt);
        // SAFETY: Creating memory DC for DIB section.
        let hdc = unsafe { CreateCompatibleDC(None) };
        let mut surf = Self {
            rt,
            backend: SurfaceBackend::SoftwareDc(SoftwareSurface {
                dc_rt,
                hdc,
                hbmp: HBITMAP::default(),
                old_obj: HGDIOBJ::default(),
                bits: std::ptr::null_mut(),
            }),
            pixel_w: 0,
            pixel_h: 0,
            cap_w: 0,
            cap_h: 0,
            scale,
            clipped_to_viewport: Cell::new(false),
            solid_brush,
            shadow_cache: LruCache::new(16),
            image_bitmaps: LruCache::new(32),
            linear_mask_cache: RefCell::new(LruCache::new(16)),
            curve_cache: RefCell::new(LruCache::new(8)),
            glass_cache: RefCell::new(LruCache::new(32)),
            layer_pool: Vec::new(),
            active_layers: Vec::new(),
        };
        surf.ensure_size(pixel_w.max(1), pixel_h.max(1), scale);
        Ok(surf)
    }

    /// Creates a hardware-accelerated Direct2D `ID2D1DeviceContext` on D3D11 presenting
    /// via a flip-sequential premultiplied-alpha DXGI swapchain attached to DirectComposition.
    pub fn new_composition(
        factories: &D2dFactories,
        hwnd: HWND,
        pixel_w: i32,
        pixel_h: i32,
        scale: f64,
    ) -> windows_core::Result<Self> {
        let pw = pixel_w.max(1);
        let ph = pixel_h.max(1);
        let (rt, res) = build_directcomp_resources(&factories.d2d1, hwnd, pw, ph, scale)?;
        let solid_brush = create_solid_brush(&rt);
        Ok(Self {
            rt,
            backend: SurfaceBackend::DirectComp(Box::new(DirectCompSurface {
                hwnd,
                d2d1_factory: factories.d2d1.clone(),
                res: Some(res),
            })),
            pixel_w: pw,
            pixel_h: ph,
            cap_w: pw,
            cap_h: ph,
            scale,
            clipped_to_viewport: Cell::new(false),
            solid_brush,
            shadow_cache: LruCache::new(16),
            image_bitmaps: LruCache::new(32),
            linear_mask_cache: RefCell::new(LruCache::new(16)),
            curve_cache: RefCell::new(LruCache::new(8)),
            glass_cache: RefCell::new(LruCache::new(32)),
            layer_pool: Vec::new(),
            active_layers: Vec::new(),
        })
    }

    pub fn is_gpu_composition(&self) -> bool {
        matches!(self.backend, SurfaceBackend::DirectComp(_))
    }

    pub fn backend_label(&self) -> &'static str {
        match &self.backend {
            SurfaceBackend::SoftwareDc(_) => "SoftwareDc+UpdateLayeredWindow",
            SurfaceBackend::DirectComp(dc) if dc.res.as_ref().is_some_and(|r| r.is_hardware) => {
                "Direct3D11(HW)+DirectComposition"
            }
            SurfaceBackend::DirectComp(_) => "Direct3D11(WARP)+DirectComposition",
        }
    }

    pub fn ensure_size(&mut self, pixel_w: i32, pixel_h: i32, scale: f64) {
        let pw = pixel_w.max(1);
        let ph = pixel_h.max(1);
        if (scale - self.scale).abs() > 0.001 {
            self.scale = scale;
            let dpi = (96.0 * scale) as f32;
            // SAFETY: `self.rt` is valid.
            unsafe {
                self.rt.SetDpi(dpi, dpi);
            }
        }
        self.pixel_w = pw;
        self.pixel_h = ph;
        match &self.backend {
            SurfaceBackend::SoftwareDc(sw) => {
                if pw <= self.cap_w && ph <= self.cap_h && !sw.hbmp.is_invalid() {
                    return;
                }
                let new_cw = pw.max(self.cap_w);
                let new_ch = ph.max(self.cap_h);
                self.alloc_dib(new_cw, new_ch);
            }
            SurfaceBackend::DirectComp(dc) => {
                if pw <= self.cap_w
                    && ph <= self.cap_h
                    && dc.res.as_ref().is_some_and(|r| r.target_bitmap.is_some())
                {
                    return;
                }
                let new_cw = pw.max(self.cap_w);
                let new_ch = ph.max(self.cap_h);
                self.resize_swapchain(new_cw, new_ch);
            }
        }
    }

    /// Shrinks the backing DIBSection or DXGI swapchain when the settled window is less than half peak area.
    pub fn shrink_to_fit(&mut self, pixel_w: i32, pixel_h: i32) {
        let pw = pixel_w.max(1);
        let ph = pixel_h.max(1);
        let cur_area = i64::from(self.cap_w) * i64::from(self.cap_h);
        let need_area = i64::from(pw) * i64::from(ph);
        if cur_area <= need_area * 2 {
            return;
        }
        match &self.backend {
            SurfaceBackend::SoftwareDc(sw) => {
                if !sw.hbmp.is_invalid() {
                    self.pixel_w = pw;
                    self.pixel_h = ph;
                    self.alloc_dib(pw, ph);
                }
            }
            SurfaceBackend::DirectComp(_) => {
                self.pixel_w = pw;
                self.pixel_h = ph;
                self.resize_swapchain(pw, ph);
            }
        }
    }

    fn alloc_dib(&mut self, new_cw: i32, new_ch: i32) {
        let SurfaceBackend::SoftwareDc(ref mut sw) = self.backend else {
            return;
        };
        sw.free_dib();
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: new_cw,
                biHeight: -new_ch,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: Creating top-down 32-bit BGRA DIB section.
        if let Ok(hbmp) =
            unsafe { CreateDIBSection(Some(sw.hdc), &bmi, DIB_RGB_COLORS, &raw mut bits, None, 0) }
        {
            // SAFETY: Selecting DIB into memory DC.
            let old = unsafe { SelectObject(sw.hdc, hbmp.into()) };
            sw.hbmp = hbmp;
            sw.old_obj = old;
            sw.bits = bits.cast();
            self.cap_w = new_cw;
            self.cap_h = new_ch;
        }
    }

    fn resize_swapchain(&mut self, new_cw: i32, new_ch: i32) {
        let resized = {
            let SurfaceBackend::DirectComp(ref mut dc) = self.backend else {
                return;
            };
            if let Some(ref mut res) = dc.res {
                // Release all references to swapchain backbuffer before `ResizeBuffers`.
                // SAFETY: Detaching target bitmap from `d2d_ctx` before dropping it.
                unsafe {
                    res.d2d_ctx.SetTarget(None);
                }
                res.target_bitmap = None;

                // SAFETY: Backbuffer references are released; resizing to `(new_cw, new_ch)`.
                let rc = unsafe {
                    res.swap_chain.ResizeBuffers(
                        2,
                        new_cw.max(1) as u32,
                        new_ch.max(1) as u32,
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        DXGI_SWAP_CHAIN_FLAG(0),
                    )
                };
                if rc.is_ok()
                    && let Ok(bmp) =
                        bind_swapchain_target(&res.d2d_ctx, &res.swap_chain, self.scale)
                {
                    res.target_bitmap = Some(bmp);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if resized {
            self.cap_w = new_cw;
            self.cap_h = new_ch;
        } else {
            // If `ResizeBuffers` failed (e.g. device removed), recreate the D3D11/DComp stack.
            let _ = self.recover_composition();
        }
    }

    fn invalidate_device_resources(&mut self) {
        self.solid_brush = None;
        self.shadow_cache.clear();
        self.image_bitmaps.clear();
        self.linear_mask_cache.borrow_mut().clear();
        self.glass_cache.borrow_mut().clear();
        self.layer_pool.clear();
        self.active_layers.clear();
    }

    fn recover_composition(&mut self) -> bool {
        self.invalidate_device_resources();
        let (d2d1_factory, hwnd) = {
            let SurfaceBackend::DirectComp(ref mut dc) = self.backend else {
                return false;
            };
            // Drop the previous `IDCompositionTarget` and D3D11/D2D stack FIRST because
            // DirectComposition allows only one topmost `IDCompositionTarget` per HWND.
            if let Some(old) = dc.res.take() {
                // SAFETY: Detaching target bitmap before releasing old D2D/DComp objects.
                unsafe {
                    old.d2d_ctx.SetTarget(None);
                    let _ = old._dcomp_target.SetRoot(None);
                    let _ = old.dcomp_device.Commit();
                }
                drop(old);
            }
            (dc.d2d1_factory.clone(), dc.hwnd)
        };
        let cw = self.pixel_w.max(1);
        let ch = self.pixel_h.max(1);
        let Ok((new_rt, new_res)) =
            build_directcomp_resources(&d2d1_factory, hwnd, cw, ch, self.scale)
        else {
            return false;
        };
        self.solid_brush = create_solid_brush(&new_rt);
        self.rt = new_rt;
        if let SurfaceBackend::DirectComp(ref mut dc) = self.backend {
            dc.res = Some(new_res);
        }
        self.cap_w = cw;
        self.cap_h = ch;
        true
    }

    #[cfg(test)]
    pub(crate) fn recover_composition_for_test(&mut self) -> bool {
        self.recover_composition()
    }

    pub fn begin_draw(&self) -> bool {
        self.clipped_to_viewport.set(false);
        match &self.backend {
            SurfaceBackend::SoftwareDc(sw) => {
                let rect = RECT {
                    left: 0,
                    top: 0,
                    right: self.pixel_w,
                    bottom: self.pixel_h,
                };
                // SAFETY: `sw.dc_rt` and `sw.hdc` are valid and sized to `rect`.
                unsafe {
                    if sw.dc_rt.BindDC(sw.hdc, &rect).is_err() {
                        return false;
                    }
                    self.rt.BeginDraw();
                    self.rt.Clear(Some(&D2D1_COLOR_F {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    }));
                }
                true
            }
            SurfaceBackend::DirectComp(dc) => {
                if dc.res.as_ref().is_none_or(|r| r.target_bitmap.is_none()) {
                    return false;
                }
                // SAFETY: `self.rt` has `dc.target_bitmap` bound; clear full backbuffer to transparent alpha.
                unsafe {
                    self.rt.BeginDraw();
                    self.rt.SetTransform(&Matrix3x2::identity());
                    self.rt.Clear(Some(&D2D1_COLOR_F {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    }));
                    if self.pixel_w < self.cap_w || self.pixel_h < self.cap_h {
                        let inv_scale = 1.0 / self.scale.max(0.5) as f32;
                        let clip = D2D_RECT_F {
                            left: 0.0,
                            top: 0.0,
                            right: self.pixel_w as f32 * inv_scale,
                            bottom: self.pixel_h as f32 * inv_scale,
                        };
                        self.rt
                            .PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
                        self.clipped_to_viewport.set(true);
                    }
                }
                true
            }
        }
    }

    pub fn end_draw(&self) -> bool {
        if self.clipped_to_viewport.replace(false) {
            // SAFETY: Matches viewport scissor clip pushed in `begin_draw`.
            unsafe {
                self.rt.SetTransform(&Matrix3x2::identity());
                self.rt.PopAxisAlignedClip();
            }
        }
        // SAFETY: Matches `begin_draw`.
        unsafe { self.rt.EndDraw(None, None) }.is_ok()
    }

    /// Completes the Direct2D frame and presents it to `hwnd` at `(x, y)`.
    /// Automatically recovers Direct3D11/DirectComposition resources on device-lost errors
    /// and returns `false` so the caller re-arms a fresh frame.
    pub fn end_draw_and_present(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        if !self.end_draw() {
            if self.is_gpu_composition() {
                let _ = self.recover_composition();
            }
            return false;
        }
        match &mut self.backend {
            SurfaceBackend::SoftwareDc(sw) => {
                let pt_dst = POINT { x, y };
                let sz = SIZE {
                    cx: self.pixel_w,
                    cy: self.pixel_h,
                };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                // SAFETY: `hwnd` and `sw.hdc` are valid and sized to `sz`.
                unsafe {
                    let _ = UpdateLayeredWindow(
                        hwnd,
                        None,
                        Some(&pt_dst),
                        Some(&sz),
                        Some(sw.hdc),
                        Some(&pt_src),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    );
                }
                true
            }
            SurfaceBackend::DirectComp(dc) => {
                let Some(ref mut res) = dc.res else {
                    let _ = self.recover_composition();
                    return false;
                };
                let want_rect = (x, y, self.pixel_w, self.pixel_h);
                if want_rect != res.last_window_rect {
                    res.last_window_rect = want_rect;
                    // SAFETY: Positioning HWND to match logical bounds without redraw or activation;
                    // `notch_wnd_proc` routes `WM_WINDOWPOS*` directly to `DefWindowProcW`.
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            x,
                            y,
                            self.pixel_w,
                            self.pixel_h,
                            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
                        );
                    }
                }
                // SAFETY: Flipping swapchain backbuffer (SyncInterval = 0; frame pacing is driven by `DwmFlush`).
                let hr = unsafe { res.swap_chain.Present(0, DXGI_PRESENT(0)) };
                if hr.is_err() {
                    let _ = self.recover_composition();
                    return false;
                }
                // SAFETY: Committing DirectComposition visual updates to DWM.
                if unsafe { res.dcomp_device.Commit() }.is_err() {
                    let _ = self.recover_composition();
                    return false;
                }
                true
            }
        }
    }

    pub fn mem_dc(&self) -> HDC {
        match &self.backend {
            SurfaceBackend::SoftwareDc(sw) => sw.hdc,
            SurfaceBackend::DirectComp(_) => HDC::default(),
        }
    }

    pub(super) fn software_bits(&self) -> *mut u8 {
        match &self.backend {
            SurfaceBackend::SoftwareDc(sw) => sw.bits,
            SurfaceBackend::DirectComp(_) => std::ptr::null_mut(),
        }
    }
}
