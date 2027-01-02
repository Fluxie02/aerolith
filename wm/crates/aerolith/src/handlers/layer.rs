//! Layer shell: third-party bars, launchers, wallpapers and overlays.

use smithay::desktop::{LayerSurface, PopupKind, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::utils::Logical;
use smithay::wayland::compositor::with_states;
use smithay::wayland::fractional_scale::with_fractional_scale;
use smithay::wayland::shell::wlr_layer::{
    Layer, LayerSurface as WlrLayerSurface, WlrLayerShellHandler, WlrLayerShellState,
};
use smithay::wayland::shell::xdg::PopupSurface;
use tracing::warn;

use crate::state::Aerolith;

impl WlrLayerShellHandler for Aerolith {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.proto.layer_shell
    }

    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        output: Option<WlOutput>,
        _: Layer,
        namespace: String,
    ) {
        let wanted = output.as_ref().and_then(Output::from_resource);
        let i = wanted
            .and_then(|o| self.output_index(&o.name()))
            .or(self.focused_output())
            .or((!self.outputs.is_empty()).then_some(0));
        let Some(i) = i else {
            surface.send_close();
            return;
        };
        let output = self.outputs[i].output.clone();
        let scale = output.current_scale().fractional_scale();
        with_states(surface.wl_surface(), |states| {
            with_fractional_scale(states, |f| f.set_preferred_scale(scale));
            smithay::wayland::compositor::send_surface_state(
                surface.wl_surface(),
                states,
                scale.ceil() as i32,
                output.current_transform(),
            );
        });
        if let Err(err) =
            layer_map_for_output(&output).map_layer(&LayerSurface::new(surface, namespace))
        {
            warn!("layer surface: {err}");
        }
    }

    fn new_popup(&mut self, _: WlrLayerSurface, popup: PopupSurface) {
        // Its parent was unknown when it was created.
        self.unconstrain_popup(&popup);
        let _ = self.popups.track_popup(PopupKind::from(popup));
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        self.mapped_layers.retain(|s| s != surface.wl_surface());
        for i in 0..self.outputs.len() {
            let mut map = layer_map_for_output(&self.outputs[i].output);
            let layer = map
                .layers()
                .find(|l| l.layer_surface() == &surface)
                .cloned();
            if let Some(layer) = layer {
                let before = map.non_exclusive_zone();
                map.unmap_layer(&layer);
                let zone_changed = before != map.non_exclusive_zone();
                drop(map);
                self.layer_changed(i, zone_changed);
                return;
            }
        }
    }
}

impl Aerolith {
    /// A layer surface came, went, or wants the keyboard differently.
    pub fn layer_changed(&mut self, i: usize, zone_changed: bool) {
        if zone_changed {
            self.outputs_changed();
        } else {
            self.update_focus();
            self.update_idle_inhibit();
            self.queue_redraw(i);
        }
        self.refresh_pointer();
    }
}

/// Global position of a layer surface on an output.
pub fn layer_origin(
    o: &crate::state::OutputState,
    layer: &LayerSurface,
) -> Option<smithay::utils::Point<i32, Logical>> {
    let loc = layer_map_for_output(&o.output).layer_geometry(layer)?.loc;
    Some(loc + o.output.current_location())
}
