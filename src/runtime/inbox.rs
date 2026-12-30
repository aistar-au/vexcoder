// Screen updates reserve their slot before waiting for the payload budget.
use super::{
    UiUpdate,
    delivery::{BYTES, SLOTS},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

enum Payload {
    Update(UiUpdate),
    Fragment(Vec<u8>, bool, bool),
    Approval(crate::state::ToolApprovalRequest),
}
struct Item(Payload, OwnedSemaphorePermit);
#[derive(Clone)]
pub struct Sender {
    queue: mpsc::Sender<Item>,
    order: Arc<tokio::sync::Mutex<()>>,
    budget: Arc<Semaphore>,
    warned: Arc<AtomicBool>,
}
pub struct Receiver(mpsc::Receiver<Item>, Vec<u8>);

pub fn channel() -> (Sender, Receiver) {
    let (queue, rx) = mpsc::channel(SLOTS);
    (
        Sender {
            queue,
            order: Arc::default(),
            budget: Arc::new(Semaphore::new(BYTES)),
            warned: Arc::default(),
        },
        Receiver(rx, Vec::new()),
    )
}
impl Receiver {
    fn consume(&mut self, Item(payload, _permit): Item) -> Option<UiUpdate> {
        match payload {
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
        let bytes = match serde_json::to_vec(&update) {
            Ok(data) => data,
            Err(_) => {
                self.startup_error(delivery_error());
                return;
            }
        };
        let max = crate::wire::MAX_FRAME_BYTES;
        if bytes.len() <= max {
            if !self.send(Payload::Update(update), bytes.len()).await {
                self.warn();
            }
        } else if let UiUpdate::ToolApprovalRequest(mut request) = update {
            // Keep the decision sender with the last piece of the preview.
            let preview = std::mem::take(&mut request.input_preview);
            let size = serde_json::to_vec(&request).map_or(usize::MAX, |v| v.len());
            if size > max {
                if request.response_tx.send(false).is_err() {
                    self.warn();
                }
                self.startup_error(delivery_error());
                return;
            }
            for (i, part) in preview.as_bytes().chunks(max).enumerate() {
                if !self
                    .send(Payload::Fragment(part.to_vec(), i == 0, false), part.len())
                    .await
                {
                    if request.response_tx.send(false).is_err() {
                        self.warn();
                    }
                    self.warn();
                    return;
                }
            }
            if !self.send(Payload::Approval(request), size).await {
                self.warn();
            }
        } else {
            // Transfer large typed arguments in order, before assigning a frame ID.
            // Fragments are private to this queue. The receiver yields one whole update.
            for (i, chunk) in bytes.chunks(max).enumerate() {
                if !self
                    .send(
                        Payload::Fragment(chunk.to_vec(), i == 0, (i + 1) * max >= bytes.len()),
                        chunk.len(),
                    )
                    .await
                {
                    self.warn();
                    break;
                }
            }
        }
    }
    async fn send(&self, payload: Payload, size: usize) -> bool {
        let Ok(slot) = self.queue.reserve().await else {
            if let Payload::Update(UiUpdate::ToolApprovalRequest(req)) | Payload::Approval(req) =
                payload
                && req.response_tx.send(false).is_err()
            {
                self.warn();
            }
            return false;
        };
        let Ok(permit) = self.budget.clone().acquire_many_owned(size as u32).await else {
            return false;
        };
        slot.send(Item(payload, permit));
        true
    }
    pub(crate) fn startup_error(&self, error: UiUpdate) {
        let size = serde_json::to_vec(&error).map_or(usize::MAX, |data| data.len());
        if size <= crate::wire::MAX_FRAME_BYTES
            && let Ok(slot) = self.queue.try_reserve()
            && let Ok(permit) = self.budget.clone().try_acquire_many_owned(size as u32)
        {
            slot.send(Item(Payload::Update(error), permit));
        } else {
            self.warn();
        }
    }
}
