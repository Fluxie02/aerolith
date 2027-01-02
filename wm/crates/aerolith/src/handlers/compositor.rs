//! Surface commits: the hottest path of the compositor after rendering.

use std::cell::Cell;

use smithay::backend::renderer::sync::Fence;
use smithay::backend::renderer::utils::{
    import_surface, on_commit_buffer_handler, with_renderer_surface_state,
};
use smithay::desktop::{
    PopupKind, WindowSurfaceType, find_popup_root_surface, layer_map_for_output,
};
use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
use smithay::reexports::calloop::Interest;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    BufferAssignment, CompositorClientState, CompositorHandler, CompositorState, SurfaceAttributes,
    add_blocker, add_pre_commit_hook, get_parent, is_sync_subsurface, with_states,
};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::drm_syncobj::DrmSyncobjCachedState;
use smithay::wayland::shell::wlr_layer::LayerSurfaceData;

use crate::state::{Aerolith, ClientState};

impl BufferHandler for Aerolith {
    fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}

impl CompositorHandler for Aerolith {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.proto.compositor
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("every client is inserted with it")
            .compositor_state
    }

    /// A commit waits until the GPU has finished its buffer, so the compositor
    /// never does. Explicit fences first, the implicit one otherwise.
    fn new_surface(&mut self, surface: &WlSurface) {
        add_pre_commit_hook::<Self, _>(surface, |state, _, surface| {
            let (dmabuf, acquire) = with_states(surface, |states| {
                let acquire = states
                    .cached_state
                    .get::<DrmSyncobjCachedState>()
                    .pending()
                    .acquire_point
                    .clone();
                let dmabuf = match &states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .pending()
                    .buffer
                {
                    Some(BufferAssignment::NewBuffer(buffer)) => get_dmabuf(buffer).cloned().ok(),
                    _ => None,
                };
                (dmabuf, acquire)
            });
            let (Some(dmabuf), Some(client)) = (dmabuf, surface.client()) else {
                return;
            };
            macro_rules! wait_for {
                ($made:expr) => {
                    if let Ok((blocker, source)) = $made {
                        let client = client.clone();
                        let inserted = state.handle.insert_source(source, move |_, _, state| {
                            let dh = state.dh.clone();
                            state
                                .client_compositor_state(&client)
                                .blocker_cleared(state, &dh);
                            Ok(())
                        });
                        if inserted.is_ok() {
                            add_blocker(surface, blocker);
                            return;
                        }
                    }
                };
            }
            if let Some(acquire) = acquire {
                if acquire.is_signaled() {
                    return; // The GPU is done already.
                }
                wait_for!(acquire.generate_blocker());
            }
            wait_for!(dmabuf.generate_blocker(Interest::READ));
        });
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if is_sync_subsurface(surface) {
            return; // Shown when the parent commits.
        }
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }

        if let Some(id) = self.window_for(&root) {
            self.window_commit(id, surface);
            return;
        }
        if let Some(i) = self
            .pending
            .iter()
            .position(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &root))
        {
            if &root == surface {
                let window = self.pending.remove(i);
                window.on_commit();
                self.admit_window(window);
            }
            return;
        }

        self.popups.commit(surface);
        if let Some(popup) = self.popups.find_popup(&root) {
            if let PopupKind::Xdg(xdg) = &popup
                && !xdg.is_initial_configure_sent()
            {
                self.unconstrain_popup(xdg);
                let _ = xdg.send_configure();
            }
            if let Ok(owner) = find_popup_root_surface(&popup) {
                self.queue_redraw_for(&owner);
            }
            return;
        }

        if self.layer_commit(&root) {
            return;
        }

        if let Some(i) = self.outputs.iter().position(|o| {
            o.lock_surface
                .as_ref()
                .is_some_and(|l| l.wl_surface() == &root)
        }) {
            self.queue_redraw(i);
            return;
        }

        if matches!(&self.cursor_status, CursorImageStatus::Surface(s) if s == &root) {
            with_states(&root, |states| {
                let delta = states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .buffer_delta
                    .take();
                if let (Some(delta), Some(attrs)) =
                    (delta, states.data_map.get::<CursorImageSurfaceData>())
                {
                    attrs.lock().unwrap().hotspot -= delta;
                }
            });
            self.queue_redraw_at_pointer();
        } else if let Some((icon, offset)) = &mut self.dnd_icon
            && icon == &root
        {
            let delta = with_states(icon, |states| {
                states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .buffer_delta
                    .take()
            });
            *offset += delta.unwrap_or_default();
            self.queue_redraw_at_pointer();
        }
    }
}

impl Aerolith {
    /// Gives a new picture to the GPU now and not when the next frame has to
    /// be drawn in a hurry. Once per frame: a client may commit more often.
    fn import_early(&mut self, surface: &WlSurface) {
        struct Imported(Cell<u64>);
        let frame = self.stats.frames_rendered + self.stats.frames_empty;
        let Some(renderer) = self.backend.renderer() else {
            return;
        };
        with_states(surface, |states| {
            states
                .data_map
                .insert_if_missing(|| Imported(Cell::new(u64::MAX)));
            let last = states.data_map.get::<Imported>();
            if last.is_none_or(|last| last.0.replace(frame) != frame) {
                // If it fails, drawing tries again and reports it.
                let _ = import_surface(renderer, states);
            }
        });
    }

    fn window_commit(&mut self, id: aerolith_types::WindowId, surface: &WlSurface) {
        let dragged = self.drag.as_ref().is_some_and(|d| d.id() == id);
        let w = self.windows.get_mut(&id).expect("looked up by the caller");
        w.window.on_commit();
        let is_root = w.surface() == surface;
        let has_buffer =
            with_renderer_surface_state(w.surface(), |s| s.buffer().is_some()).unwrap_or(false);
        if is_root && !w.mapped && has_buffer {
            self.window_mapped(id);
            return;
        }
        if w.mapped && !has_buffer {
            // Unmapped by its client; the next commit may map it again as if new.
            let window = w.window.clone();
            self.remove_window(id);
            self.pending.push(window);
            return;
        }
        // A floating window may change its own size once it has answered ours.
        if let Some(p) = w.placed
            && p.floating
            && p.fullscreen.is_none()
            && !dragged
        {
            let size = w.window.geometry().size;
            let settled = !w.toplevel().has_pending_changes() && w.answered_last_configure();
            if settled && size.w > 0 && size.h > 0 && (size.w, size.h) != (w.rect.w, w.rect.h) {
                let rect = aerolith_types::Rect::new(w.rect.x, w.rect.y, size.w, size.h);
                self.layout.set_floating_rect(id, rect);
                self.layout_dirty = true;
            }
        }
        match self.windows[&id]
            .output
            .clone()
            .and_then(|n| self.output_index(&n))
        {
            Some(i) if !self.windows_covered() => {
                self.import_early(surface);
                self.queue_redraw(i);
            }
            _ => self.arm_hidden_frames(),
        }
    }

    /// True if the surface belongs to a layer surface.
    fn layer_commit(&mut self, root: &WlSurface) -> bool {
        let found = self.outputs.iter().position(|o| {
            layer_map_for_output(&o.output)
                .layer_for_surface(root, WindowSurfaceType::TOPLEVEL)
                .is_some()
        });
        let Some(i) = found else { return false };
        let output = self.outputs[i].output.clone();
        let mut map = layer_map_for_output(&output);
        let before = map.non_exclusive_zone();
        // Before the first configure, so that it already has the right size.
        map.arrange();
        let zone_changed = before != map.non_exclusive_zone();
        let layer = map
            .layer_for_surface(root, WindowSurfaceType::TOPLEVEL)
            .expect("found above")
            .clone();
        drop(map);
        let sent = with_states(root, |states| {
            states
                .data_map
                .get::<LayerSurfaceData>()
                .is_some_and(|d| d.lock().unwrap().initial_configure_sent)
        });
        if !sent {
            layer.layer_surface().send_configure();
        }
        let mapped = with_renderer_surface_state(root, |s| s.buffer().is_some()).unwrap_or(false);
        let newly = self.mapped_layers.contains(root) != mapped;
        if newly {
            if mapped {
                self.mapped_layers.push(root.clone());
            } else {
                self.mapped_layers.retain(|s| s != root);
            }
        }
        if zone_changed || newly {
            self.layer_changed(i, zone_changed);
        } else {
            self.update_focus(); // It may want the keyboard now.
            if self.outputs[i].shows_layer(layer.layer()) {
                self.queue_redraw(i);
            }
        }
        true
    }
}
