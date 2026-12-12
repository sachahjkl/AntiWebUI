//! Bluetooth against a small BlueZ on a bus of the test's own. Run with `--features bluetooth`.

#![cfg(target_os = "linux")]
#![cfg(feature = "bluetooth")]

mod common;

use anti_webui_wayland_shell::{BluetoothAgent, BluetoothPrompt, bluetooth};
use common::{private_bus, until};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedObjectPath;

const HCI0: &str = "/org/bluez/hci0";
const PHONES: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF";

type Log = Arc<Mutex<Vec<String>>>;

const AGENT: &str = "/org/antiwebui/BluetoothAgent";
const INTERFACE: &str = "org.bluez.Agent1";

struct Manager(Log);

#[zbus::interface(name = "org.bluez.AgentManager1")]
impl Manager {
    fn register_agent(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        path: OwnedObjectPath,
        capability: String,
    ) {
        assert_eq!(path.as_str(), AGENT);
        assert_eq!(capability, "KeyboardDisplay");
        self.0
            .lock()
            .unwrap()
            .push(header.sender().unwrap().to_string());
    }

    fn request_default_agent(&self, _path: OwnedObjectPath) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::AccessDenied("Local agent only".into()))
    }
}

struct Adapter {
    timeout: u32,
    visible: bool,
    powered: bool,
    discovering: bool,
}

#[zbus::interface(name = "org.bluez.Adapter1")]
impl Adapter {
    #[zbus(property)]
    fn discoverable_timeout(&self) -> u32 {
        self.timeout
    }

    #[zbus(property)]
    fn set_discoverable_timeout(&mut self, timeout: u32) {
        self.timeout = timeout;
    }

    #[zbus(property)]
    fn discoverable(&self) -> bool {
        self.visible
    }

    #[zbus(property)]
    fn set_discoverable(&mut self, visible: bool) {
        assert_eq!(self.timeout, 120);
        self.visible = visible;
    }

    #[zbus(property)]
    fn address(&self) -> String {
        "00:11:22:33:44:55".into()
    }

    #[zbus(property)]
    fn alias(&self) -> String {
        "laptop".into()
    }

    #[zbus(property)]
    fn powered(&self) -> bool {
        self.powered
    }

    #[zbus(property)]
    fn set_powered(&mut self, on: bool) {
        self.powered = on;
    }

    #[zbus(property)]
    fn discovering(&self) -> bool {
        self.discovering
    }

    async fn start_discovery(&mut self, #[zbus(signal_emitter)] e: SignalEmitter<'_>) {
        self.discovering = true;
        let _ = self.discovering_changed(&e).await;
    }

    async fn stop_discovery(&mut self, #[zbus(signal_emitter)] e: SignalEmitter<'_>) {
        self.discovering = false;
        let _ = self.discovering_changed(&e).await;
    }

    async fn remove_device(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        device: OwnedObjectPath,
    ) {
        let _ = server.remove::<Device, _>(&device).await;
    }
}

struct Device {
    connected: bool,
    trusted: bool,
    log: Log,
}

#[zbus::interface(name = "org.bluez.Device1")]
impl Device {
    async fn pair(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> zbus::fdo::Result<()> {
        let destination = header.sender().unwrap();
        assert_eq!(
            self.log.lock().unwrap().last().unwrap(),
            destination.as_str()
        );
        let reply = conn
            .call_method(
                Some(destination.as_str()),
                AGENT,
                Some(INTERFACE),
                "RequestPasskey",
                &(OwnedObjectPath::try_from(PHONES).unwrap(),),
            )
            .await?;
        assert_eq!(reply.body().deserialize::<u32>().unwrap(), 1234);
        Ok(())
    }

    #[zbus(property)]
    fn address(&self) -> String {
        "AA:BB:CC:DD:EE:FF".into()
    }

    #[zbus(property)]
    fn name(&self) -> String {
        "Phone".into()
    }

    #[zbus(property)]
    fn icon(&self) -> String {
        "phone".into()
    }

    #[zbus(property)]
    fn paired(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn connected(&self) -> bool {
        self.connected
    }

    #[zbus(property)]
    fn trusted(&self) -> bool {
        self.trusted
    }

    #[zbus(property)]
    fn set_trusted(&mut self, on: bool) {
        self.trusted = on;
    }

    #[zbus(property)]
    fn adapter(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(HCI0).unwrap()
    }

    async fn connect(&mut self, #[zbus(signal_emitter)] e: SignalEmitter<'_>) {
        self.log.lock().unwrap().push("connect".into());
        self.connected = true;
        let _ = self.connected_changed(&e).await;
    }

    async fn disconnect(&mut self, #[zbus(signal_emitter)] e: SignalEmitter<'_>) {
        self.connected = false;
        let _ = self.connected_changed(&e).await;
    }
}

struct Battery;

#[zbus::interface(name = "org.bluez.Battery1")]
impl Battery {
    #[zbus(property)]
    fn percentage(&self) -> u8 {
        80
    }
}

fn bluez(log: &Log) -> zbus::Connection {
    let log = log.clone();
    zbus::block_on(async move {
        zbus::connection::Builder::session()
            .unwrap()
            .serve_at("/", zbus::fdo::ObjectManager)
            .unwrap()
            .serve_at("/org/bluez", Manager(log.clone()))
            .unwrap()
            .serve_at(
                HCI0,
                Adapter {
                    timeout: 0,
                    visible: false,
                    powered: true,
                    discovering: false,
                },
            )
            .unwrap()
            .serve_at(
                PHONES,
                Device {
                    connected: false,
                    trusted: false,
                    log,
                },
            )
            .unwrap()
            .name("org.bluez")
            .unwrap()
            .build()
            .await
            .unwrap()
    })
}

fn wait<T: Clone + 'static>(task: anti_webui_core::task::Task<T>) -> T {
    let got = Rc::new(RefCell::new(None));
    let g = got.clone();
    task.then(move |r| *g.borrow_mut() = Some(r));
    until("the reply", || got.borrow().is_some());
    got.borrow().clone().unwrap()
}

#[test]
fn bluez_is_read_followed_and_told() {
    let _bus = private_bus();
    let log = Log::default();
    let fake = bluez(&log);
    let bt = bluetooth();
    until("the adapter", || bt.available() && !bt.devices().is_empty());
    let adapter = bt.adapter().unwrap();
    assert_eq!(
        (
            adapter.name.as_str(),
            adapter.address.as_str(),
            adapter.powered
        ),
        ("laptop", "00:11:22:33:44:55", true)
    );
    let phone = bt.devices()[0].clone();
    assert_eq!(
        (
            phone.name.as_str(),
            phone.icon.as_str(),
            phone.paired,
            phone.connected
        ),
        ("Phone", "phone", true, false)
    );
    assert_eq!(phone.battery, None);

    // What is asked reaches BlueZ, and what changes comes back.
    assert_eq!(wait(bt.set_powered(false)), Ok(()));
    until("powered off", || !bt.adapter().unwrap().powered);
    assert_eq!(wait(bt.set_discovering(true)), Ok(()));
    until("discovering", || bt.adapter().unwrap().discovering);
    assert_eq!(wait(phone.connect()), Ok(()));
    until("connected", || bt.devices()[0].connected);
    assert_eq!(log.lock().unwrap().as_slice(), ["connect"]);
    assert_eq!(wait(bt.set_discovering(false)), Ok(()));
    assert_eq!(wait(adapter.set_powered(true)), Ok(()));
    assert_eq!(wait(adapter.set_visible(true)), Ok(()));
    until("visible", || bt.adapter().unwrap().discoverable);
    let (search, result) = adapter.search();
    until("search", || bt.adapter().unwrap().discovering);
    drop(search);
    assert_eq!(wait(result), Ok(()));
    until("search stopped", || !bt.adapter().unwrap().discovering);

    bt.install_agent();
    until("local registration", || {
        matches!(bt.agent(), BluetoothAgent::Local(_))
    });
    let pairing = phone.pair();
    until("the passkey prompt", || bt.request().is_some());
    let request = bt.request().unwrap();
    assert!(matches!(request.prompt, BluetoothPrompt::Passkey));
    assert!(!request.prompt.valid_answer("+1234"));
    assert!(!request.prompt.valid_answer("1234567"));
    request.answer("001234".into());
    assert_eq!(wait(pairing), Ok(()));
    assert!(bt.request().is_none());
    assert!(!bt.devices()[0].trusted);

    let destination = log.lock().unwrap().last().unwrap().clone();
    let display = |connection: &zbus::Connection| {
        zbus::block_on(connection.call_method(
            Some(destination.as_str()),
            AGENT,
            Some(INTERFACE),
            "DisplayPasskey",
            &(OwnedObjectPath::try_from(PHONES).unwrap(), 42u32, 2u16),
        ))
    };
    assert!(display(&common::connect(None)).is_err());
    display(&fake).unwrap();
    request.reject();
    assert!(matches!(
        bt.request().unwrap().prompt,
        BluetoothPrompt::DisplayPasskey(42, 2)
    ));
    zbus::block_on(fake.call_method(
        Some(destination.as_str()),
        AGENT,
        Some(INTERFACE),
        "Cancel",
        &(),
    ))
    .unwrap();
    assert!(bt.request().is_none());
    assert_eq!(wait(phone.set_trusted(true)), Ok(()));
    until("trusted", || bt.devices()[0].trusted);

    // An interface that comes later is taken in.
    zbus::block_on(fake.object_server().at(PHONES, Battery)).unwrap();
    until("the battery", || bt.devices()[0].battery == Some(80));

    // Forgetting it removes it.
    assert_eq!(wait(phone.forget()), Ok(()));
    until("the device to go", || bt.devices().is_empty());

    // BlueZ going and coming back is followed.
    drop(fake);
    until("BlueZ to go", || {
        !bt.available() && bt.agent() == BluetoothAgent::Offline
    });
    let _again = bluez(&log);
    until("BlueZ to come back", || {
        bt.available() && bt.devices().len() == 1 && matches!(bt.agent(), BluetoothAgent::Local(_))
    });
}

/// Reads this machine's BlueZ, changing nothing:
/// `cargo test -p anti-webui-wayland-shell --features bluetooth --test bluetooth_bus -- --ignored --nocapture`.
#[test]
#[ignore = "reads this machine's BlueZ"]
fn this_machine() {
    let bt = bluetooth();
    std::thread::sleep(std::time::Duration::from_millis(800));
    eprintln!(
        "{} {:#?}\n{:#?}",
        bt.available(),
        bt.adapters(),
        bt.devices()
    );
}
