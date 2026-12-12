//! Forward launch requests to this user's running window without putting query text on disk.
use super::Message;
use async_channel::{Receiver, Sender};
use directories::ProjectDirs;
use hmac::{Hmac, Mac};
use iced::Subscription;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
mod mac_events;

const MAX_LINK: usize = 1024 * 1024;
static REQUESTS: OnceLock<Receiver<Option<String>>> = OnceLock::new();

#[derive(Serialize, Deserialize)]
struct Endpoint {
    port: u16,
    token: [u8; 32],
}

pub(crate) struct Primary {
    _lock: File,
    #[cfg(target_os = "macos")]
    _urls: mac_events::Registration,
    endpoint_file: PathBuf,
}

impl Drop for Primary {
    fn drop(&mut self) {
        // The lock is still held here; a successor cannot publish its endpoint until we return.
        let _ = fs::remove_file(&self.endpoint_file);
    }
}

pub(crate) fn start(arg: Option<String>) -> io::Result<Option<Primary>> {
    let dirs = ProjectDirs::from("org", "Easydict", "Easydict Rust")
        .ok_or_else(|| io::Error::other("Cannot locate the application data directory."))?;
    let dir = dirs
        .runtime_dir()
        .unwrap_or(dirs.data_local_dir())
        .join("instance");
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    let endpoint_file = dir.join("endpoint.json");
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("owner.lock"))?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match lock.try_lock() {
            Ok(()) => return listen(lock, &dir, endpoint_file).map(Some),
            Err(TryLockError::Error(e)) => return Err(e),
            Err(TryLockError::WouldBlock) => {}
        }
        // Initialization and crash recovery can briefly leave no (or a stale) endpoint.
        if let Some((mut stream, endpoint)) = connect(&endpoint_file) {
            let link = arg
                .as_deref()
                .filter(|s| easydict_platform::query_from_url(s).is_ok())
                .unwrap_or("");
            if link.len() > MAX_LINK {
                return Err(io::Error::other("Query link is too long."));
            }
            stream.set_write_timeout(Some(Duration::from_secs(2)))?;
            stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            let nonce = nonce()?;
            stream.write_all(&nonce)?;
            // Authenticate a peer before forwarding text; an unrelated process can reuse a stale port.
            let mut challenge = [0; 32];
            let mut proof = [0; 32];
            stream.read_exact(&mut challenge)?;
            stream.read_exact(&mut proof)?;
            signature(&endpoint.token, b"server", &nonce, &challenge)
                .verify_slice(&proof)
                .map_err(|_| io::Error::other("Instance authentication failed."))?;
            let response = signature(&endpoint.token, b"client", &nonce, &challenge)
                .finalize()
                .into_bytes();
            stream.write_all(&response)?;
            let mut ack = [0];
            stream.write_all(&(link.len() as u32).to_be_bytes())?;
            stream.write_all(link.as_bytes())?;
            stream.read_exact(&mut ack)?;
            if ack == [2] {
                return Ok(None);
            }
            return Err(io::Error::other(
                "The existing application could not receive this request.",
            ));
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other(
                "The running Easydict instance is not responding.",
            ));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn nonce() -> io::Result<[u8; 32]> {
    let mut value = [0; 32];
    getrandom::fill(&mut value).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(value)
}

fn signature(token: &[u8; 32], role: &[u8], client: &[u8; 32], server: &[u8; 32]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(token).expect("HMAC accepts a 32-byte key");
    mac.update(role);
    mac.update(client);
    mac.update(server);
    mac
}

fn connect(path: &Path) -> Option<(TcpStream, Endpoint)> {
    let ep: Endpoint = serde_json::from_reader(File::open(path).ok()?).ok()?;
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, ep.port);
    TcpStream::connect_timeout(&address.into(), Duration::from_millis(200))
        .ok()
        .map(|s| (s, ep))
}

fn listen(lock: File, dir: &Path, endpoint_file: PathBuf) -> io::Result<Primary> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let endpoint = Endpoint {
        port: listener.local_addr()?.port(),
        token: nonce()?,
    };
    let (sender, receiver) = async_channel::bounded(32);
    #[cfg(target_os = "macos")]
    let urls = mac_events::Registration::install(sender.clone())?;
    REQUESTS
        .set(receiver)
        .map_err(|_| io::Error::other("Instance already initialized."))?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut file, &endpoint)?;
    file.flush()?;
    file.persist(&endpoint_file)?;
    std::thread::Builder::new()
        .name("easydict-launch".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = receive(stream, &endpoint.token, &sender);
            }
        })?;
    Ok(Primary {
        _lock: lock,
        #[cfg(target_os = "macos")]
        _urls: urls,
        endpoint_file,
    })
}

fn receive(
    mut stream: TcpStream,
    token: &[u8; 32],
    sender: &Sender<Option<String>>,
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut client_nonce = [0; 32];
    stream.read_exact(&mut client_nonce)?;
    let challenge = nonce()?;
    stream.write_all(&challenge)?;
    let proof = signature(token, b"server", &client_nonce, &challenge)
        .finalize()
        .into_bytes();
    stream.write_all(&proof)?;
    let mut response = [0; 32];
    stream.read_exact(&mut response)?;
    if signature(token, b"client", &client_nonce, &challenge)
        .verify_slice(&response)
        .is_err()
    {
        return Ok(());
    }
    let mut size = [0; 4];
    stream.read_exact(&mut size)?;
    let size = u32::from_be_bytes(size) as usize;
    if size > MAX_LINK {
        return Ok(());
    }
    let mut bytes = vec![0; size];
    stream.read_exact(&mut bytes)?;
    let arg = String::from_utf8(bytes).map_err(io::Error::other)?;
    if !arg.is_empty() && easydict_platform::query_from_url(&arg).is_err() {
        return Ok(());
    }
    sender
        .try_send((!arg.is_empty()).then_some(arg))
        .map_err(io::Error::other)?;
    stream.write_all(&[2])
}

pub(crate) fn events() -> Subscription<Message> {
    Subscription::run(|| {
        REQUESTS
            .get()
            .expect("primary instance initialized")
            .clone()
    })
    .map(|link| link.map_or(Message::Show, Message::Url))
}
