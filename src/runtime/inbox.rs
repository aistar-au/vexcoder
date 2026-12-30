// Screen updates reserve their slot before waiting for the payload budget.
use super::{
    UiUpdate,
    delivery::{self, BYTES, Item, SLOTS},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::{Semaphore, mpsc};

enum Payload {
    Update(UiUpdate),
    Fragment(Vec<u8>, bool, bool),
    Approval(crate::state::ToolApprovalRequest),
}

type Accepted = Result<Vec<Arc<super::AcceptedFrame>>, super::json_handoff::OrderError>;
type Publisher = Arc<std::sync::Mutex<dyn FnMut(UiUpdate) -> Accepted + Send>>;

#[derive(Clone)]
pub struct Sender {
    publisher: Option<Publisher>,
    queue: mpsc::Sender<Item<Payload>>,
    order: Arc<tokio::sync::Mutex<()>>,
    budget: Arc<Semaphore>,
    warned: Arc<AtomicBool>,
}
pub struct Receiver(mpsc::Receiver<Item<Payload>>, Vec<u8>);

pub fn channel() -> (Sender, Receiver) {
    let (queue, rx, budget) = delivery::bounded(SLOTS, BYTES);
    (
        Sender {
            publisher: None,
            queue,
            order: Arc::default(),
            budget,
            warned: Arc::default(),
        },
        Receiver(rx, Vec::new()),
    )
}
impl Receiver {
    pub(super) fn close(&mut self) {
        self.0.close();
        while self.try_recv().is_ok() {}
    }

    fn consume(&mut self, item: Item<Payload>) -> Option<UiUpdate> {
        match item.value {
            Payload::Update(u) => Some(u),
            Payload::Approval(mut request) => {
                request.input_preview =
                    String::from_utf8(std::mem::take(&mut self.1)).expect("preview is a string");
                Some(UiUpdate::ToolApprovalRequest(request))
            }
            Payload::Fragment(bytes, first, last) => {
                if first {
                    self.1.clear();
                }
                self.1.extend(bytes);
                last.then(|| {
                    serde_json::from_slice::<UiUpdate>(&std::mem::take(&mut self.1))
                        .unwrap_or_else(|_| delivery_error())
                })
            }
        }
    }
    pub async fn recv(&mut self) -> Option<UiUpdate> {
        while let Some(item) = self.0.recv().await {
            if let Some(u) = self.consume(item) {
                return Some(u);
            }
        }
        None
    }
    pub fn try_recv(&mut self) -> Result<UiUpdate, mpsc::error::TryRecvError> {
        loop {
            let item = self.0.try_recv()?;
            if let Some(u) = self.consume(item) {
                return Ok(u);
            }
        }
    }
}
fn delivery_error() -> UiUpdate {
    UiUpdate::StreamError {
        code: "delivery_limit".into(),
        message: "Screen update exceeds its delivery limits.".into(),
    }
}
impl Sender {
    fn warn(&self) {
        if !self.warned.swap(true, Ordering::Relaxed) {
            tracing::warn!("The screen closed during delivery");
        }
    }

    pub(crate) async fn publish(&self, update: UiUpdate) {
        let _order = self.order.lock().await;
        if self.transfer(update).await.is_err() {
            self.warn();
        }
    }
    pub(super) fn project(&mut self, accept: impl FnMut(UiUpdate) -> Accepted + Send + 'static) {
        self.publisher = Some(Arc::new(std::sync::Mutex::new(accept)));
    }
    pub(super) fn finish_setup(&mut self) {
        self.publisher = None;
    }

    async fn transfer(&self, update: UiUpdate) -> Result<(), ()> {
        if let Some(publish) = &self.publisher
            && !matches!(
                &update,
                UiUpdate::ToolApprovalRequest(_)
                    | UiUpdate::CommandSessionStarted { .. }
                    | UiUpdate::CommandSessionAttached { .. }
                    | UiUpdate::CommandSessionFinished { .. }
                    | UiUpdate::ContextCompacted { .. }
            )
        {
            if let UiUpdate::EditLoopComplete {
                last_validation_result: Some(result),
                ..
            } = &update
            {
                self.control(UiUpdate::ValidationReady(result.clone()))
                    .await?;
            }
            let frames = publish.lock().unwrap_or_else(|e| e.into_inner())(update);
            match frames {
                Ok(frames) => {
                    for frame in frames {
                        let size = frame.json().len();
                        self.send(Payload::Update(UiUpdate::Accepted(frame)), size)
                            .await?;
                    }
                }
                Err(error) => {
                    self.control(UiUpdate::StreamError {
                        code: "invalid_runtime_envelope".into(),
                        message: error.to_string(),
                    })
                    .await?
                }
            }
            return Ok(());
        }
        self.control(update).await
    }

    async fn control(&self, update: UiUpdate) -> Result<(), ()> {
        let data = match serde_json::to_vec(&update) {
            Ok(bytes) => bytes,
            Err(_) => {
                self.startup_error(delivery_error());
                return Ok(());
            }
        };
        let max = crate::wire::MAX_FRAME_BYTES;
        if data.len() <= max {
            return self.send(Payload::Update(update), data.len()).await;
        }
        // Large previews and typed updates share the same ordered fragments.
        // A decision sender travels once, after the complete preview.
        let (bytes, end) = match update {
            UiUpdate::ToolApprovalRequest(mut request) => {
                let preview = std::mem::take(&mut request.input_preview);
                let size = serde_json::to_vec(&request).map_err(|_| ())?.len();
                if size > max {
                    self.startup_error(delivery_error());
                    return Err(());
                }
                (
                    preview.into_bytes(),
                    Some((Payload::Approval(request), size)),
                )
            }
            _ => (data, None),
        };
        for (i, part) in bytes.chunks(max).enumerate() {
            let last = end.is_none() && (i + 1) * max >= bytes.len();
            self.send(Payload::Fragment(part.to_vec(), i == 0, last), part.len())
                .await?;
        }
        if let Some((value, size)) = end {
            self.send(value, size).await?;
        }
        Ok(())
    }
    async fn send(&self, payload: Payload, size: usize) -> Result<(), ()> {
        let Ok(slot) = self.queue.reserve().await else {
            if let Payload::Update(UiUpdate::ToolApprovalRequest(req)) | Payload::Approval(req) =
                payload
                && req.response_tx.send(false).is_err()
            {
                self.warn();
            }
            return Err(());
        };
        let permit = self
            .budget
            .clone()
            .acquire_many_owned(size as u32)
            .await
            .map_err(|_| ())?;
        slot.send(Item {
            value: payload,
            _bytes: permit,
        });
        Ok(())
    }
    pub(crate) fn startup_error(&self, error: UiUpdate) {
        let size = serde_json::to_vec(&error).map_or(usize::MAX, |v| v.len());
        if delivery::offer(&self.queue, &self.budget, Payload::Update(error), size).is_err() {
            self.warn();
        }
    }
}
