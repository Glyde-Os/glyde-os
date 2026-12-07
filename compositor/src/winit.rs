//! The nested backend: Glyde as a window inside another Wayland desktop.

use smithay::{
    backend::{
        egl::EGLDevice,
        renderer::{damage::OutputDamageTracker, gles::GlesRenderer, ImportDma},
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::Transform,
    wayland::dmabuf::DmabufFeedbackBuilder,
};

use crate::Desk;

pub fn init_winit(
    event_loop: &mut EventLoop<Desk>,
    state: &mut Desk,
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut backend, winit) = winit::init::<GlesRenderer>()?;
    // GLYDE_FULLSCREEN=1: the window asks for the whole screen (recording Glyde at the screen's size)
    if std::env::var_os("GLYDE_FULLSCREEN").is_some() {
        backend.window().set_fullscreen(Some(smithay::reexports::winit::window::Fullscreen::Borderless(None)));
    }

    // GPU buffers: announce the formats the renderer can import, and which GPU it is
    let formats = backend.renderer().dmabuf_formats();
    let main_device = EGLDevice::device_for_display(backend.renderer().egl_context().display())
        .ok()
        .and_then(|d| d.render_device_path().or_else(|_| d.drm_device_path()).ok())
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| std::os::unix::fs::MetadataExt::rdev(&m));
    let feedback = main_device.and_then(|dev| DmabufFeedbackBuilder::new(dev as libc::dev_t, formats.clone()).build().ok());
    let global = match &feedback {
        Some(fb) => state.dmabuf_state.create_global_with_default_feedback::<Desk>(&state.display_handle, fb),
        None => state.dmabuf_state.create_global::<Desk>(&state.display_handle, formats),
    };
    state.dmabuf_global = Some(global);
    tracing::info!("dmabuf: {}", if feedback.is_some() { "v4 with feedback" } else { "v3" });

    let size = backend.window_size();
    let mode = Mode { size, refresh: 60_000 };
    let output = Output::new(
        "nested".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Glyde".into(),
            model: "Nested".into(),
        },
    );
    let _global = output.create_global::<Desk>(&state.display_handle);
    output.change_current_state(Some(mode), Some(Transform::Flipped180), None, Some((0, 0).into()));
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));

    // frames are built in pixels (scale.rs): the tracker draws them as they are
    state.damage_tracker = Some(OutputDamageTracker::new(size, 1.0, Transform::Flipped180));
    state.output = Some(output);
    state.backend = Some(crate::render::Backend::Winit(backend));
    state.set_screen(size);

    event_loop.handle().insert_source(winit, move |event, _, state| match event {
        WinitEvent::Resized { size, .. } => {
            if let Some(output) = &state.output {
                output.change_current_state(Some(Mode { size, refresh: 60_000 }), None, None, None);
            }
            state.damage_tracker = Some(OutputDamageTracker::new(size, 1.0, Transform::Flipped180));
            state.set_screen(size);
        }
        WinitEvent::Input(event) => state.process_input_event(event),
        WinitEvent::Redraw => {
            state.redraw_pending = false;
            state.render();
        }
        WinitEvent::CloseRequested => state.running = false,
        _ => (),
    })?;

    Ok(())
}
