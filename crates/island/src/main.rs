#![windows_subsystem = "windows"]

mod island;
mod render;
mod shape;
mod window;

use std::cell::RefCell;
use windows::core::{w, Interface, Result};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

const COMPACT: (f32, f32) = (210.0, 36.67);
const EXPANDED: (f32, f32) = (371.0, 160.0);
const TRIM: usize = 1;
const DEMO: usize = 2;

struct App {
    compositor: Compositor,
    windows: window::Windows,
    shape: shape::Shape,
    label: SpriteVisual,
    blur: CompositionEffectBrush,
    gpu: render::Gpu,
    expanded: bool,
    _target: DesktopWindowTarget,
    _queue: DispatcherQueueController,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

impl App {
    fn new() -> Result<Self> {
        let queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let compositor = Compositor::new()?;
        let windows = window::Windows::create(Some(input_proc))?;
        let scale = windows.scale;
        let target = unsafe {
            compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(windows.visual, true)?
        };
        let canvas = px(window::CANVAS, scale);
        let shape = shape::Shape::new(&compositor, canvas, px(COMPACT, scale), scale)?;
        target.SetRoot(&shape.root)?;

        let gpu = render::Gpu::new(&compositor)?;
        let surface = gpu.surface(EXPANDED, scale, |dc| draw_label(&gpu.dwrite, dc))?;
        let source = compositor.CreateSurfaceBrushWithSurface(&surface)?;
        let blur = render::blur::brush(&render::blur::factory(&compositor)?, &source)?;
        blur.Properties()?.InsertScalar(&render::blur::AMOUNT.into(), shape::HIDDEN_BLUR * scale)?;
        let size = px(EXPANDED, scale);
        let label = compositor.CreateSpriteVisual()?;
        label.SetSize(size)?;
        label.SetBrush(&blur)?;
        label.SetOpacity(0.0)?;
        label.SetOffset(Vector3 { x: (canvas.x - size.x) / 2.0, y: 0.0, z: 0.0 })?;
        label.SetCenterPoint(Vector3 { x: size.x / 2.0, y: 0.0, z: 0.0 })?;
        shape.content.Children()?.InsertAtTop(&label)?;
        windows.fit_input(COMPACT)?;
        unsafe { SetTimer(Some(windows.input), TRIM, 1000, None) };

        Ok(Self {
            compositor, windows, shape, label, blur, gpu,
            expanded: false, _target: target, _queue: queue,
        })
    }

    fn toggle(&mut self) -> Result<()> {
        self.expanded = !self.expanded;
        let size = if self.expanded { EXPANDED } else { COMPACT };
        self.shape.morph(px(size, self.windows.scale))?;
        shape::reveal(
            &self.compositor, &self.label, &self.blur, self.windows.scale, self.expanded,
        )?;
        self.windows.fit_input(size)
    }
}

fn px(size: (f32, f32), scale: f32) -> Vector2 {
    Vector2 { x: size.0 * scale, y: size.1 * scale }
}

fn draw_label(dwrite: &IDWriteFactory, dc: &ID2D1DeviceContext) -> Result<()> {
    unsafe {
        let format = dwrite.CreateTextFormat(
            w!("Segoe UI Variable Display"), None, DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 20.0, w!("en-us"),
        )?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        let white = dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
        let text: Vec<u16> = "Dynamic Islet".encode_utf16().collect();
        let area = D2D_RECT_F { left: 0.0, top: 0.0, right: EXPANDED.0, bottom: EXPANDED.1 };
        dc.DrawText(&text, &format, &area, &white, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
    }
    Ok(())
}

unsafe extern "system" fn input_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONUP => toggle(),
        WM_TIMER if w.0 == TRIM => unsafe {
            let _ = KillTimer(Some(h), TRIM);
            APP.with_borrow(|a| {
                if let Some(a) = a {
                    a.gpu.trim()
                }
            });
        },
        WM_TIMER if w.0 == DEMO => toggle(),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_RBUTTONUP | WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

fn toggle() {
    // SetWindowPos re-enters the window procedure, so a borrow may be live.
    APP.with(|a| {
        if let Ok(mut a) = a.try_borrow_mut() {
            if let Some(a) = a.as_mut() {
                let _ = a.toggle();
            }
        }
    });
}

fn main() -> Result<()> {
    unsafe {
        let _single = CreateMutexW(None, false, w!("DynamicIsletSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let app = App::new()?;
        if std::env::args().any(|a| a == "--demo") {
            SetTimer(Some(app.windows.input), DEMO, 2000, None);
        }
        APP.set(Some(app));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.set(None);
    }
    Ok(())
}
