//! Saluran kejadian real-time (SSE) untuk sinkronisasi Studio dan HP.

use std::convert::Infallible;
use std::time::Duration;

use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use serde::Serialize;
use tokio::sync::broadcast;
use tokio_stream::StreamExt as _;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;

const CHANNEL_CAPACITY: usize = 64;
const KEEP_ALIVE_SECS: u64 = 15;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Open { id: String },
    Changed { id: String, rev: u64 },
    Deleted { id: String },
}

#[derive(Debug, Clone)]
pub struct Events(broadcast::Sender<Event>);

impl Events {
    pub fn new() -> Events {
        let (tx, _rx) = broadcast::channel(CHANNEL_CAPACITY);
        Events(tx)
    }

    pub fn send(&self, e: Event) {
        let _ = self.0.send(e);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.0.subscribe()
    }

    pub fn sse(
        &self,
    ) -> Sse<impl tokio_stream::Stream<Item = Result<SseEvent, Infallible>> + use<>> {
        let stream = BroadcastStream::new(self.subscribe()).filter_map(|item| match item {
            Ok(ev) => serde_json::to_string(&ev)
                .ok()
                .map(|json| Ok(SseEvent::default().data(json))),
            Err(BroadcastStreamRecvError::Lagged(_)) => None,
        });
        Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(KEEP_ALIVE_SECS)))
    }
}

impl Default for Events {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use http_body_util::BodyExt;

    #[test]
    fn event_serialization() {
        assert_eq!(
            serde_json::to_value(Event::Open {
                id: "twinkle".into()
            })
            .unwrap(),
            serde_json::json!({"type": "open", "id": "twinkle"})
        );
        assert_eq!(
            serde_json::to_value(Event::Changed {
                id: "twinkle".into(),
                rev: 3,
            })
            .unwrap(),
            serde_json::json!({"type": "changed", "id": "twinkle", "rev": 3})
        );
        assert_eq!(
            serde_json::to_value(Event::Deleted {
                id: "twinkle".into()
            })
            .unwrap(),
            serde_json::json!({"type": "deleted", "id": "twinkle"})
        );
    }

    #[tokio::test]
    async fn sse_skips_lagged_messages() {
        let events = Events::new();
        let mut body = events.sse().into_response().into_body();

        for rev in 0..80u64 {
            events.send(Event::Changed {
                id: "twinkle".into(),
                rev,
            });
        }

        let frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
            .await
            .expect("timeout")
            .expect("stream ended")
            .expect("frame error");
        let text = String::from_utf8(frame.into_data().unwrap().to_vec()).unwrap();
        let data = text
            .lines()
            .find_map(|l| l.strip_prefix("data:"))
            .map(str::trim)
            .expect("missing data line");
        let v: serde_json::Value = serde_json::from_str(data).unwrap();
        assert_eq!(v["type"], "changed");
        assert_eq!(v["id"], "twinkle");
        // Kapasitas 64, 80 dikirim -> 16 pertama terlewat, frame pertama yang terbaca rev 16.
        assert_eq!(v["rev"], 16);
    }
}
