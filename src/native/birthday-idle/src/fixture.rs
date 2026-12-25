//! Private session integration fixture. Never compiled into the installed program.
use super::*;
use dbus::{Message, arg::Variant, blocking::Connection as Bus, channel::Sender};
use std::{fs, io::Read, os::unix::net::UnixStream, thread};

const ROOT: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

fn signal(bus: &Bus, preparing: bool) {
    let m = Message::new_signal(ROOT, MANAGER, "PrepareForSleep")
        .unwrap()
        .append1(preparing);
    bus.send(m).unwrap();
    bus.channel().flush();
}

fn check_screensaver() {
    const SAVER: &str = "org.freedesktop.ScreenSaver";
    let client = Bus::new_session().unwrap();
    let proxy = client.with_proxy(SAVER, "/ScreenSaver", Duration::from_secs(3));
    let (active,): (bool,) = proxy.method_call(SAVER, "GetActive", ()).unwrap();
    assert!(active);
    let (cookie,): (u32,) = proxy
        .method_call(SAVER, "Inhibit", ("Birthday test", "private desktop"))
        .unwrap();
    let (): () = proxy.method_call(SAVER, "UnInhibit", (cookie,)).unwrap();
    // Leave a second cookie behind. The later idle test would stall if the
    // service failed to notice this client's disconnect.
    let _: (u32,) = proxy
        .method_call(SAVER, "Inhibit", ("Birthday test", "disconnect"))
        .unwrap();
}

#[test]
#[ignore = "only in scripts/lilith/test-metabolism.sh"]
fn disposable_desktop() {
    assert_eq!(std::env::var("XDG_RUNTIME_DIR").unwrap(), "/tmp/sbx/run");
    assert_eq!(std::env::var("HOME").unwrap(), "/tmp/home");
    // The lock screen it starts must ask the fixture, never the host's service.
    let service = "/tmp/sbx/config/birthday/shell/pam/unlock";
    let service = fs::read_to_string(service).unwrap();
    assert!(service.contains("/tmp/bin/check-input"));
    assert_eq!(
        std::env::var("DBUS_SYSTEM_BUS_ADDRESS").unwrap(),
        std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap()
    );
    let bus = Bus::new_session().unwrap();
    bus.request_name("org.freedesktop.login1", false, false, true)
        .unwrap();
    thread::spawn(|| run(1000).unwrap());
    let mut count = 0;
    loop {
        let m = bus
            .channel()
            .blocking_pop_message(Duration::from_secs(20))
            .unwrap()
            .expect("idle client timeout");
        let Some(member) = m.member() else { continue };
        let mut probe = None;
        let reply = match &*member {
            "GetSession" => m
                .return_with_args((
                    dbus::Path::new("/org/freedesktop/login1/session/test").unwrap(),
                )),
            "Inhibit" => {
                let (kind, _, _, mode) = m.read4::<&str, &str, &str, &str>().unwrap();
                assert_eq!((kind, mode), ("sleep", "delay"));
                let (client, server) = UnixStream::pair().unwrap();
                count += 1;
                if count == 1 {
                    probe = Some(server);
                }
                m.return_with_args((OwnedFd::from(client),))
            }
            "Get" => m.return_with_args((Variant(""),)),
            _ => continue,
        };
        bus.send(reply).unwrap();
        bus.channel().flush();
        if count == 2 && &*member == "Inhibit" {
            check_screensaver();
            fs::write("/tmp/rearmed", "ok").unwrap();
        }
        if let Some(mut inhibitor) = probe {
            // Send a real D-Bus signal while the mock manager still owns the
            // peer FD. Dispatch resumes after the initial property query.
            signal(&bus, true);
            let get = bus
                .channel()
                .blocking_pop_message(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            assert_eq!(get.member().as_deref(), Some("Get"));
            bus.send(get.return_with_args((Variant(""),))).unwrap();
            bus.channel().flush();
            inhibitor
                .set_read_timeout(Some(Duration::from_secs(6)))
                .unwrap();
            assert_eq!(inhibitor.read(&mut [0u8]).unwrap(), 0);
            assert!(Path::new("/tmp/sbx/run/birthday/lock.secure").exists());
            signal(&bus, false);
        }
    }
}
