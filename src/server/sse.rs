use axum::response::sse::{Event, KeepAlive, Sse};
use futures::{Stream, StreamExt};
use std::convert::Infallible;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use super::SSE_KEEPALIVE_TEXT;

pub(crate) fn runtime_sse_response(
    envelope_rx: mpsc::Receiver<crate::local_api::delivery::Pending>,
    keepalive_interval: Duration,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = ReceiverStream::new(envelope_rx).map(|payload| {
        let e = payload.frame.envelope();
        Ok::<Event, Infallible>(
            Event::default()
                .id(format!("{}:{}", e.pulse, e.seq))
                .data(payload.frame.json()),
        )
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(keepalive_interval)
            .text(SSE_KEEPALIVE_TEXT),
    )
}
