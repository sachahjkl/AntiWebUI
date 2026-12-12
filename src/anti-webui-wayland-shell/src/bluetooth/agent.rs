//! One opt-in agent per system bus connection. Only BlueZ can issue or cancel requests.

use super::{BLUEZ, Bluetooth, DEVICE, ServiceError, SharedSignal, dbus, shared_signal};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use zbus::{message::Header, zvariant::OwnedObjectPath};

const PATH: &str = "/org/antiwebui/BluetoothAgent";
const MANAGER: &str = "org.bluez.AgentManager1";
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BluetoothAgent {
    Offline,
    Default,
    Local(ServiceError),
    Failed(ServiceError),
}

#[derive(Clone, PartialEq, Eq)]
pub enum BluetoothPrompt {
    Pin,
    Passkey,
    Confirm(u32),
    Authorize,
    Service(String),
    DisplayPin(String),
    DisplayPasskey(u32, u16),
}

impl BluetoothPrompt {
    pub fn display_only(&self) -> bool {
        matches!(self, Self::DisplayPin(_) | Self::DisplayPasskey(..))
    }

    pub fn valid_answer(&self, input: &str) -> bool {
        match self {
            Self::Pin => {
                (1..=16).contains(&input.len()) && input.bytes().all(|b| b.is_ascii_graphic())
            }
            Self::Passkey => {
                (1..=6).contains(&input.len()) && input.bytes().all(|b| b.is_ascii_digit())
            }
            Self::Confirm(_) | Self::Authorize | Self::Service(_) => input.is_empty(),
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct BluetoothRequest {
    pub id: u64,
    pub device: String,
    pub prompt: BluetoothPrompt,
}

impl BluetoothRequest {
    /// An old window must never answer a new request.
    pub fn answer(&self, input: String) {
        if self.prompt.valid_answer(&input) {
            let id = self.id;
            dbus::spawn(async move { finish(Some(id), Ok(input), false) });
        }
    }

    pub fn reject(&self) {
        let id = self.id;
        dbus::spawn(async move { finish(Some(id), Err(Error::Rejected("Declined".into())), true) });
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum Error {
    Rejected(String),
    Canceled(String),
}

type Answer = Result<String, Error>;

struct Pending {
    id: u64,
    device: String,
    reply: Option<async_channel::Sender<Answer>>,
}

#[derive(Default)]
struct State {
    owner: Option<String>,
    sequence: u64,
    pending: Option<Pending>,
}

struct Agent {
    state: Mutex<State>,
    status: SharedSignal<BluetoothAgent>,
    request: SharedSignal<Option<BluetoothRequest>>,
}

static AGENT: OnceLock<Agent> = OnceLock::new();

fn agent() -> &'static Agent {
    AGENT.get_or_init(|| Agent {
        state: Mutex::default(),
        status: shared_signal(BluetoothAgent::Offline),
        request: shared_signal(None),
    })
}

impl Bluetooth {
    /// Only call this in a desktop that can present and answer requests.
    pub fn install_agent(&self) {
        static INSTALLED: std::sync::Once = std::sync::Once::new();
        INSTALLED.call_once(|| dbus::spawn(follow()));
    }

    pub fn agent(&self) -> BluetoothAgent {
        agent().status.get()
    }

    pub fn request(&self) -> Option<BluetoothRequest> {
        agent().request.get()
    }

    pub fn cancel_request(&self) {
        if let Some(request) = agent().request.get_untracked() {
            dbus::spawn(async move { finish(Some(request.id), canceled(), true) });
        }
    }
}

fn canceled() -> Answer {
    Err(Error::Canceled("Request canceled".into()))
}

fn finish(id: Option<u64>, answer: Answer, stop_display: bool) {
    let mut state = agent().state.lock().unwrap();
    if id.is_some() && state.pending.as_ref().map(|p| p.id) != id {
        return;
    }
    let Some(pending) = state.pending.take() else {
        return;
    };
    agent().request.set(None);
    if let Some(reply) = pending.reply {
        let _ = reply.try_send(answer);
    } else if stop_display && let Some(owner) = state.owner.clone() {
        // Display notifications have already returned. Cancel the pairing instead.
        dbus::spawn(async move {
            if let Ok(conn) = dbus::system().await {
                let _ = dbus::call::<_, ()>(
                    &conn,
                    &owner,
                    &pending.device,
                    DEVICE,
                    "CancelPairing",
                    &(),
                )
                .await;
            }
        });
    }
}

fn check(header: &Header<'_>) -> Result<(), Error> {
    let state = agent().state.lock().unwrap();
    if state.owner.is_some() && header.sender().map(|s| s.as_str()) == state.owner.as_deref() {
        Ok(())
    } else {
        Err(Error::Rejected("Not the current BlueZ service".into()))
    }
}

async fn ask(header: Header<'_>, device: OwnedObjectPath, prompt: BluetoothPrompt) -> Answer {
    check(&header)?;
    let display = prompt.display_only();
    let (tx, rx) = async_channel::bounded(1);
    let id = {
        let mut state = agent().state.lock().unwrap();
        if let Some(p) = &state.pending
            && (p.reply.is_some() || p.device != device.as_str())
        {
            return Err(Error::Rejected("Another request is pending".into()));
        }
        state.sequence += 1;
        let id = state.sequence;
        state.pending = Some(Pending {
            id,
            device: device.to_string(),
            reply: (!display).then_some(tx),
        });
        agent().request.set(Some(BluetoothRequest {
            id,
            device: device.to_string(),
            prompt,
        }));
        id
    };
    dbus::spawn(async move {
        async_io::Timer::after(TIMEOUT).await;
        finish(Some(id), canceled(), true);
    });
    if display {
        // BlueZ sends further progress notifications as digits are typed on the peer.
        Ok(String::new())
    } else {
        rx.recv().await.unwrap_or_else(|_| canceled())
    }
}

struct Endpoint;

#[zbus::interface(name = "org.bluez.Agent1")]
impl Endpoint {
    async fn request_pin_code(
        &self,
        #[zbus(header)] h: Header<'_>,
        device: OwnedObjectPath,
    ) -> Result<String, Error> {
        ask(h, device, BluetoothPrompt::Pin).await
    }

    async fn request_passkey(
        &self,
        #[zbus(header)] h: Header<'_>,
        device: OwnedObjectPath,
    ) -> Result<u32, Error> {
        ask(h, device, BluetoothPrompt::Passkey)
            .await?
            .parse()
            .map_err(|_| Error::Rejected("Invalid passkey".into()))
    }

    async fn display_pin_code(
        &self,
        #[zbus(header)] h: Header<'_>,
        device: OwnedObjectPath,
        pin: String,
    ) -> Result<(), Error> {
        ask(h, device, BluetoothPrompt::DisplayPin(pin))
            .await
            .map(drop)
    }

    async fn display_passkey(
        &self,
        #[zbus(header)] h: Header<'_>,
        device: OwnedObjectPath,
        passkey: u32,
        entered: u16,
    ) -> Result<(), Error> {
        ask(h, device, BluetoothPrompt::DisplayPasskey(passkey, entered))
            .await
            .map(drop)
    }

    async fn request_confirmation(
        &self,
        #[zbus(header)] h: Header<'_>,
        device: OwnedObjectPath,
        passkey: u32,
    ) -> Result<(), Error> {
        ask(h, device, BluetoothPrompt::Confirm(passkey))
            .await
            .map(drop)
    }

    async fn request_authorization(
        &self,
        #[zbus(header)] h: Header<'_>,
        device: OwnedObjectPath,
    ) -> Result<(), Error> {
        ask(h, device, BluetoothPrompt::Authorize).await.map(drop)
    }

    async fn authorize_service(
        &self,
        #[zbus(header)] h: Header<'_>,
        device: OwnedObjectPath,
        uuid: String,
    ) -> Result<(), Error> {
        ask(h, device, BluetoothPrompt::Service(uuid))
            .await
            .map(drop)
    }

    fn cancel(&self, #[zbus(header)] h: Header<'_>) -> Result<(), Error> {
        check(&h)?;
        finish(None, canceled(), false);
        Ok(())
    }

    fn release(&self, #[zbus(header)] h: Header<'_>) -> Result<(), Error> {
        check(&h)?;
        reset();
        Ok(())
    }
}

pub(super) fn removed(path: &str) {
    if let Some(request) = AGENT.get().and_then(|a| a.request.get_untracked())
        && request.device == path
    {
        finish(Some(request.id), canceled(), false);
    }
}

fn reset() {
    agent().state.lock().unwrap().owner = None;
    finish(None, canceled(), false);
    agent().status.set(BluetoothAgent::Offline);
}

async fn follow() {
    let Ok(conn) = dbus::system().await else {
        return;
    };
    if let Err(e) = conn.object_server().at(PATH, Endpoint).await {
        agent().status.set(BluetoothAgent::Failed(dbus::failed(e)));
        return;
    }
    dbus::while_owned(
        &conn,
        BLUEZ,
        || async {
            if let Err(e) = register(&conn).await {
                agent().state.lock().unwrap().owner = None;
                agent().status.set(BluetoothAgent::Failed(e));
            }
            std::future::pending::<()>().await;
        },
        reset,
    )
    .await;
}

async fn register(conn: &zbus::Connection) -> Result<(), ServiceError> {
    let bus = zbus::fdo::DBusProxy::new(conn)
        .await
        .map_err(dbus::failed)?;
    let owner = bus
        .get_name_owner(BLUEZ.try_into().unwrap())
        .await
        .map_err(dbus::failed)?
        .to_string();
    let path = OwnedObjectPath::try_from(PATH).unwrap();
    agent().state.lock().unwrap().owner = Some(owner.clone());
    dbus::call::<_, ()>(
        conn,
        &owner,
        "/org/bluez",
        MANAGER,
        "RegisterAgent",
        &(&path, "KeyboardDisplay"),
    )
    .await?;
    let status = match dbus::call::<_, ()>(
        conn,
        &owner,
        "/org/bluez",
        MANAGER,
        "RequestDefaultAgent",
        &(path,),
    )
    .await
    {
        Ok(()) => BluetoothAgent::Default,
        Err(e) => BluetoothAgent::Local(e),
    };
    agent().status.set(status);
    Ok(())
}
