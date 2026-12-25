//! One client per enabled interval. No event source on the shell thread, graphics
//! driver, shared memory pool or control socket. Disconnect releases both objects.
use rustix::process::{Signal, getppid, set_parent_process_death_signal};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_region::WlRegion,
        wl_registry::WlRegistry, wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    idle_inhibit::zv1::client::{
        zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1,
        zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
    },
    single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{Event, ZwlrLayerSurfaceV1},
};

#[derive(Default)]
struct Anchor {
    configured: bool,
    closed: bool,
}

delegate_noop!(Anchor: ignore WlCompositor);
delegate_noop!(Anchor: ignore WlSurface);
delegate_noop!(Anchor: ignore WlRegion);
delegate_noop!(Anchor: ignore WlBuffer);
delegate_noop!(Anchor: ZwpIdleInhibitManagerV1);
delegate_noop!(Anchor: ZwpIdleInhibitorV1);
delegate_noop!(Anchor: WpSinglePixelBufferManagerV1);
delegate_noop!(Anchor: ZwlrLayerShellV1);

impl Dispatch<WlRegistry, GlobalListContents> for Anchor {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for Anchor {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                state.configured = true;
            }
            Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let owner: i32 = std::env::args()
        .nth(1)
        .ok_or("expected shell PID")?
        .parse()?;
    // Check *after* arming: even a shell killed during exec cannot leave an inhibitor.
    set_parent_process_death_signal(Some(Signal::KILL))?;
    if getppid().map(|p| p.as_raw_pid()) != Some(owner) {
        return Err("shell parent lost".into());
    }

    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Anchor>(&conn)?;
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 1..=1, ())?;
    let layers: ZwlrLayerShellV1 = globals.bind(&qh, 1..=1, ())?;
    let pixels: WpSinglePixelBufferManagerV1 = globals.bind(&qh, 1..=1, ())?;
    let manager: ZwpIdleInhibitManagerV1 = globals.bind(&qh, 1..=1, ())?;
    let surface = compositor.create_surface(&qh, ());
    let empty = compositor.create_region(&qh, ());
    surface.set_input_region(Some(&empty));
    empty.destroy();
    let layer = layers.get_layer_surface(
        &surface,
        None,
        Layer::Bottom,
        "birthday-caffeine".into(),
        &qh,
        (),
    );
    layer.set_size(1, 1);
    layer.set_exclusive_zone(-1);
    surface.commit();

    let mut state = Anchor::default();
    while !state.configured && !state.closed {
        queue.blocking_dispatch(&mut state)?;
    }
    if state.closed {
        return Err("output lost during configure".into());
    }
    // A roleless, unmapped surface happens to pass Lilith's !tree check today.
    // Map a real layer before requesting inhibition, as idle-inhibit requires.
    let pixel = pixels.create_u32_rgba_buffer(0, 0, 0, 0, &qh, ());
    surface.attach(Some(&pixel), 0, 0);
    surface.damage(0, 0, 1, 1);
    surface.commit();
    let _inhibitor = manager.create_inhibitor(&surface, &qh, ());
    queue.roundtrip(&mut state)?;
    if !state.closed {
        println!("ready");
    }
    while !state.closed {
        queue.blocking_dispatch(&mut state)?;
    }
    Err("output closed".into())
}
