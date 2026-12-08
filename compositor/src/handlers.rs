//! Wayland protocol plumbing: what apps ask for, and how the cockpit answers.

use smithay::{
    backend::{
        allocator::dmabuf::Dmabuf,
        renderer::{utils::on_commit_buffer_handler, ImportDma},
    },
    delegate_compositor, delegate_data_device, delegate_dmabuf, delegate_output, delegate_seat, delegate_shm,
    delegate_xdg_decoration, delegate_xdg_shell,
    delegate_primary_selection, delegate_xdg_activation,
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords, PopupKeyboardGrab, PopupKind, PopupPointerGrab,
        PopupUngrabStrategy, Window,
    },
    input::{pointer::Focus, Seat, SeatHandler, SeatState},
    reexports::{
        wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode,
        wayland_server::{
            protocol::{wl_buffer, wl_output, wl_seat, wl_surface::WlSurface},
            Client, Resource,
        },
    },
    utils::{Rectangle, Serial},
    wayland::{
        buffer::BufferHandler,
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        compositor::{get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler, CompositorState},
        output::OutputHandler,
        selection::{
            data_device::{set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler},
            primary_selection::{set_primary_focus, PrimarySelectionHandler, PrimarySelectionState},
            SelectionHandler,
        },
        xdg_activation::{XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData},
        shell::xdg::{
            decoration::XdgDecorationHandler, PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler,
            XdgShellState, XdgToplevelSurfaceData,
        },
        shm::{ShmHandler, ShmState},
    },
};

use crate::{state::ClientState, Desk};

// ---- wl_compositor

impl CompositorHandler for Desk {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            // a new app's first commit: now its parent is known, so it becomes a gear or a dialog
            let mine = |w: &Window| w.toplevel().is_some_and(|t| t.wl_surface() == &root);
            if let Some(i) = self.newcomers.iter().position(mine) {
                let w = self.newcomers.remove(i);
                self.admit(w);
            }
            let window = self.gears.iter().chain(&self.dialogs).find(|w| mine(w)).cloned();
            if let Some(window) = window {
                window.on_commit();
                // its first picture: the glide in starts now
                if let Some(a) = self.arrivals.iter_mut().find(|(w, _, drawn)| drawn.is_none() && mine(w)) {
                    let has = smithay::backend::renderer::utils::with_renderer_surface_state(&root, |s| s.buffer().is_some()).unwrap_or(false);
                    if has {
                        a.2 = Some(std::time::Instant::now());
                        self.needs_redraw = true;
                    }
                }
                self.settle_in(&window);
            }
        }

        // first commit of a new app: answer with its first configure (the windshield size)
        if let Some(window) = self.gears.iter().chain(&self.dialogs).find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface)) {
            let sent = with_states(surface, |states| {
                states.data_map.get::<XdgToplevelSurfaceData>().unwrap().lock().unwrap().initial_configure_sent
            });
            if !sent {
                window.toplevel().unwrap().send_configure();
            }
        }

        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(ref xdg)) = self.popups.find_popup(surface) {
            if !xdg.is_initial_configure_sent() {
                let _ = xdg.send_configure();
            }
        }

        self.needs_redraw = true;
    }
}

impl BufferHandler for Desk {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for Desk {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

delegate_compositor!(Desk);
delegate_shm!(Desk);

impl DmabufHandler for Desk {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(&mut self, _global: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        let ok = self
            .backend
            .as_mut()
            .map(|b| b.renderer().import_dmabuf(&dmabuf, None).is_ok())
            .unwrap_or(false);
        if ok {
            let _ = notifier.successful::<Self>();
        } else {
            notifier.failed();
        }
    }
}

delegate_dmabuf!(Desk);

// ---- xdg_shell: apps become gears

impl XdgShellHandler for Desk {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.tell_scale(surface.wl_surface());
        self.newcomers.push(Window::new_wayland_window(surface));
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.remove_window(surface.wl_surface());
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.tell_scale(surface.wl_surface());
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    // apps can't be dragged or resized in the cockpit: move/resize requests are ignored (defaults)

    /// A menu takes the keyboard and closes on a click elsewhere.
    fn grab(&mut self, surface: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        if self.lock.on {
            return;
        }
        let Some(seat) = Seat::<Self>::from_resource(&seat) else { return };
        let kind = PopupKind::Xdg(surface);
        let Ok(root) = find_popup_root_surface(&kind) else { return };
        let Ok(mut grab) = self.popups.grab_popup(root, kind, &seat, serial) else { return };
        let taken = |own: bool, prev: Option<bool>| !own && !prev.unwrap_or(false);
        if let Some(keyboard) = seat.get_keyboard() {
            let prev = grab.previous_serial().map(|s| keyboard.has_grab(s));
            if keyboard.is_grabbed() && taken(keyboard.has_grab(serial), prev) {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            keyboard.set_focus(self, grab.current_grab(), serial);
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }
        if let Some(pointer) = seat.get_pointer() {
            let prev = grab.previous_serial().map(|s| pointer.has_grab(s));
            if pointer.is_grabbed() && taken(pointer.has_grab(serial), prev) {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        }
    }

    fn parent_changed(&mut self, _surface: ToplevelSurface) {
        self.adopt();
    }

    /// A video or a game wants the whole screen.
    fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<wl_output::WlOutput>) {
        self.set_full(&surface, true);
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.set_full(&surface, false);
    }
}

delegate_xdg_shell!(Desk);

impl Desk {
    /// Keep popups (menus, tooltips) inside the windshield.
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else { return };
        let Some(w) = self.gears.iter().chain(&self.dialogs).find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &root)) else {
            return;
        };
        // relative to the app, wherever it sits
        let mut target = if self.full_shown() { Rectangle::from_size(self.layout.size) } else { self.layout.windshield };
        let at = self.space.element_location(w).unwrap_or(self.layout.windshield.loc);
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= at;
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}

// ---- xdg-decoration: the cockpit draws no title bars, and asks apps not to either

impl XdgDecorationHandler for Desk {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ServerSide));
    }
    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: DecorationMode) {
        toplevel.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ServerSide));
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }
    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.request_mode(toplevel, DecorationMode::ServerSide);
    }
}

delegate_xdg_decoration!(Desk);

// ---- seat, clipboard, outputs

impl SeatHandler for Desk {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, _image: smithay::input::pointer::CursorImageStatus) {}

    /// Caps Lock (or Num Lock) pressed: the keyboards' lights show it
    fn led_state_changed(&mut self, _seat: &Seat<Self>, led_state: smithay::input::keyboard::LedState) {
        for k in self.keyboards.iter_mut() {
            k.led_update(led_state.into());
        }
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let dh = &self.display_handle;
        let client = focused.and_then(|s| dh.get_client(s.id()).ok());
        set_data_device_focus(dh, seat, client.clone());
        set_primary_focus(dh, seat, client);
    }
}

delegate_seat!(Desk);

impl SelectionHandler for Desk {
    type SelectionUserData = ();
}

impl DataDeviceHandler for Desk {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for Desk {}
impl ServerDndGrabHandler for Desk {}

delegate_data_device!(Desk);

/// Text marked with the mouse, pasted with the middle button.
impl PrimarySelectionHandler for Desk {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary_selection_state
    }
}
delegate_primary_selection!(Desk);

/// wl-copy, wl-paste and clipboard managers. Without this, wl-copy opens a little window of its own
/// for a moment to get the keyboard, and that window took the seat (the gear changed under the mouse).
impl smithay::wayland::selection::wlr_data_control::DataControlHandler for Desk {
    fn data_control_state(&self) -> &smithay::wayland::selection::wlr_data_control::DataControlState {
        &self.data_control_state
    }
}
smithay::delegate_data_control!(Desk);

impl smithay::wayland::selection::ext_data_control::DataControlHandler for Desk {
    fn data_control_state(&self) -> &smithay::wayland::selection::ext_data_control::DataControlState {
        &self.ext_data_control_state
    }
}
smithay::delegate_ext_data_control!(Desk);

/// An app asks for the driver's seat: a link opened in the running browser, say. Granted when
/// it comes from something the user just did (a key or click, or a program we started).
impl XdgActivationHandler for Desk {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.activation_state
    }

    fn request_activation(&mut self, token: XdgActivationToken, data: XdgActivationTokenData, surface: WlSurface) {
        let fresh = data.timestamp.elapsed().as_secs() < 10;
        if fresh && (data.serial.is_some() || data.client_id.is_none()) && !self.lock.on {
            let mut root = surface;
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(i) = self.gear_of(&root) {
                self.select(i);
            }
        }
        self.activation_state.remove_token(&token);
    }
}
delegate_xdg_activation!(Desk);

/// File choosers come from another program: this lets them belong to the app that asked.
impl smithay::wayland::xdg_foreign::XdgForeignHandler for Desk {
    fn xdg_foreign_state(&mut self) -> &mut smithay::wayland::xdg_foreign::XdgForeignState {
        &mut self.xdg_foreign_state
    }
}
smithay::delegate_xdg_foreign!(Desk);

impl OutputHandler for Desk {}
delegate_output!(Desk);

// ---- small protocols lock screens and modern apps expect

// wp_viewporter: apps scale or crop their buffers (video players, the lock screen)
smithay::delegate_viewporter!(Desk);

/// wp_fractional_scale: apps learn the scale Glyde draws at (scale.rs), so they draw sharp
impl smithay::wayland::fractional_scale::FractionalScaleHandler for Desk {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let s = self.scale;
        with_states(&surface, |states| {
            smithay::wayland::fractional_scale::with_fractional_scale(states, |fs| fs.set_preferred_scale(s));
        });
    }
}
smithay::delegate_fractional_scale!(Desk);

/// wp_security_context: Flatpak opens a socket of its own for each sandboxed app; what connects
/// through it is marked, and kept from screencopy, data control and the lock (state::trusted).
impl smithay::wayland::security_context::SecurityContextHandler for Desk {
    fn context_created(
        &mut self,
        source: smithay::wayland::security_context::SecurityContextListenerSource,
        context: smithay::wayland::security_context::SecurityContext,
    ) {
        tracing::info!("sandbox: {:?} {:?}", context.sandbox_engine, context.app_id);
        let added = self.loop_handle.insert_source(source, move |stream, _, state| {
            let data = crate::state::ClientState { security_context: Some(context.clone()), ..Default::default() };
            if let Err(e) = state.display_handle.insert_client(stream, std::sync::Arc::new(data)) {
                tracing::warn!("sandboxed client refused: {e}");
            }
        });
        if let Err(e) = added {
            tracing::warn!("sandbox socket: {e}");
        }
    }
}
smithay::delegate_security_context!(Desk);

// wp_cursor_shape: apps name a pointer shape; Glyde draws its own pointer anyway
impl smithay::wayland::tablet_manager::TabletSeatHandler for Desk {}
smithay::delegate_cursor_shape!(Desk);
