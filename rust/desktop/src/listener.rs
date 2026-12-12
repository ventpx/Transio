use easydict_server::ServerConfig;
use iced::{Task, futures::SinkExt};
use tokio::{
    net::TcpListener,
    sync::{oneshot, watch},
};

type Config = Option<(u16, ServerConfig)>;

pub struct Listener(watch::Sender<Config>);

impl Listener {
    pub fn new() -> (Self, Task<super::Message>) {
        let (tx, mut rx) = watch::channel::<Config>(None);
        let status = iced::stream::channel(4, async move |mut out| {
            loop {
                let config = rx.borrow_and_update().clone();
                if let Some((port, config)) = config {
                    let addr = (std::net::Ipv4Addr::LOCALHOST, port);
                    match TcpListener::bind(addr).await {
                        Ok(socket) => {
                            let (stop, stopped) = oneshot::channel();
                            let server = easydict_server::serve(socket, config, async {
                                let _ = stopped.await;
                            });
                            tokio::pin!(server);
                            let _ = out.send(format!("http://127.0.0.1:{port}")).await;
                            tokio::select! {
                                result = &mut server => {
                                    if let Err(e) = result { let _ = out.send(e.to_string()).await; }
                                }
                                changed = rx.changed() => {
                                    let _ = stop.send(());
                                    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), server).await;
                                    if changed.is_err() { break }
                                    continue;
                                }
                            }
                        }
                        Err(e) => {
                            let _ = out.send(e.to_string()).await;
                        }
                    }
                } else {
                    let _ = out.send(String::new()).await;
                }
                if rx.changed().await.is_err() {
                    break;
                }
            }
        });
        (Self(tx), Task::run(status, super::Message::ListenerStatus))
    }

    pub fn configure(&self, config: Config) {
        self.0.send_replace(config);
    }
}
