//! The back end's events as messages. komble-core tells its app what happened
//! through `Ctx`'s callback (`install-progress`, `install-log`, `eep-changed`,
//! `ewe-update`); [`emitter`] is that callback for this app: it puts each
//! event on a channel, and [`subscription`] brings them to `update` in order.

use std::sync::{Arc, Mutex, OnceLock};

use ewe::iced::Subscription;
use ewe::iced::futures::{SinkExt, Stream};
use komble_core::Emit;
use serde_json::Value;
use tokio::sync::mpsc;

/// One event: its name and its JSON payload.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub payload: Value,
}

struct Chan {
    tx: mpsc::UnboundedSender<Event>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<Event>>>,
}

fn chan() -> &'static Chan {
    static CHAN: OnceLock<Chan> = OnceLock::new();
    CHAN.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        Chan {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

/// The callback the back end's `Ctx` gets.
pub fn emitter() -> Emit {
    Arc::new(|name: &str, payload: Value| {
        let _ = chan().tx.send(Event {
            name: name.to_string(),
            payload,
        });
    })
}

/// The events, as they come.
pub fn subscription() -> Subscription<Event> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = Event> {
    ewe::iced::stream::channel(
        16,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Event>| {
            let rx = chan().rx.lock().ok().and_then(|mut g| g.take());
            let Some(mut rx) = rx else {
                return std::future::pending().await;
            };
            while let Some(e) = rx.recv().await {
                if out.send(e).await.is_err() {
                    break;
                }
            }
        },
    )
}
