use super::task_run::AcceptedFrame;
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

pub(crate) const SLOTS: usize = 128;
pub(super) const BYTES: usize = 256 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DeliveryError {
    Closed,
    Full,
    TooLarge,
    Missed,
}

pub(crate) type Pending = Item<Arc<AcceptedFrame>>;
pub(crate) struct Item<T> {
    pub value: T,
    pub(super) _bytes: OwnedSemaphorePermit,
}

pub(super) fn bounded<T>(
    slots: usize,
    bytes: usize,
) -> (
    mpsc::Sender<Item<T>>,
    mpsc::Receiver<Item<T>>,
    Arc<Semaphore>,
) {
    let (tx, rx) = mpsc::channel(slots);
    (tx, rx, Arc::new(Semaphore::new(bytes)))
}
pub(super) fn offer<T>(
    tx: &mpsc::Sender<Item<T>>,
    budget: &Arc<Semaphore>,
    value: T,
    size: usize,
) -> Result<(), DeliveryError> {
    use DeliveryError::*;
    if size > crate::wire::MAX_FRAME_BYTES {
        return Err(TooLarge);
    }
    let slot = tx.try_reserve().map_err(|e| match e {
        mpsc::error::TrySendError::Full(_) => Full,
        mpsc::error::TrySendError::Closed(_) => Closed,
    })?;
    let bytes = budget
        .clone()
        .try_acquire_many_owned(size as u32)
        .map_err(|_| Full)?;
    slot.send(Item {
        value,
        _bytes: bytes,
    });
    Ok(())
}
impl std::ops::Deref for Pending {
    type Target = str;
    fn deref(&self) -> &str {
        self.value.json()
    }
}

pub(crate) struct Observer {
    pub(crate) version: crate::wire::scoped::Version,
    pub(crate) repository: Option<crate::wire::scoped::Repository>,
    queue: Option<mpsc::Sender<Pending>>,
    budget: Arc<Semaphore>,
    last: Option<(u32, u64)>,
}

pub(crate) fn channel() -> (Observer, mpsc::Receiver<Pending>) {
    limited(SLOTS, BYTES)
}

fn limited(slots: usize, bytes: usize) -> (Observer, mpsc::Receiver<Pending>) {
    let (tx, rx, budget) = bounded(slots, bytes);
    (
        Observer {
            version: Default::default(),
            repository: None,
            queue: Some(tx),
            budget,
            last: None,
        },
        rx,
    )
}

impl Observer {
    pub(crate) fn on_accepted(&mut self, frame: Arc<AcceptedFrame>) {
        if frame.verdict.is_some() && std::env::var("VEX_READ_METRICS").as_deref() == Ok("1") {
            use std::io::Write;
            let peak = crate::tools::memory::Memory::default().peak();
            let _ = writeln!(std::io::stderr().lock(), "VEX_RETAINED_PEAK {peak}");
        }
        if self.queue.is_some()
            && let Err(reason) = self.offer(frame)
        {
            self.queue.take();
            tracing::warn!(?reason,last=?self.last,"Event stream closed");
        }
    }
    fn offer(&mut self, frame: Arc<AcceptedFrame>) -> Result<(), DeliveryError> {
        use DeliveryError::*;
        let e = frame.envelope();
        let position = (e.pulse, e.seq);
        if self.last.map_or(e.seq != 1, |(p, s)| {
            p != e.pulse || s.checked_add(1) != Some(e.seq)
        }) {
            return Err(Missed);
        }
        let frame = match self.version {
            crate::wire::scoped::Version::V1 => frame,
            crate::wire::scoped::Version::V2 => {
                let scope = matches!(
                    e.signal,
                    crate::runtime::RuntimeSignal::ApprovalRequest { .. }
                        | crate::runtime::RuntimeSignal::ApprovalResolved { .. }
                )
                .then(|| self.repository.take())
                .flatten();
                frame.projected(scope.as_ref()).ok_or(Missed)?
            }
        };
        let size = frame.json().len();
        offer(
            self.queue.as_ref().ok_or(Closed)?,
            &self.budget,
            frame,
            size,
        )?;
        self.last = Some(position);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::json_handoff::{RuntimeEnvelopeNormalizer, RuntimeSignal};

    #[test]
    fn plan_10_delivery_detaches_only_the_slow_reader() {
        let mut writer = RuntimeEnvelopeNormalizer::new("observer");
        let one = AcceptedFrame::example(writer.start_pulse(1, None).unwrap());
        let mut next = || {
            AcceptedFrame::example(
                writer
                    .emit_signal(RuntimeSignal::TranscriptLine { line: "row".into() })
                    .unwrap(),
            )
        };
        let two = next();
        let three = next();
        let (mut observer, mut rx) = limited(1, BYTES);
        observer.on_accepted(one.clone());
        observer.on_accepted(two.clone());
        assert!(observer.queue.is_none());
        observer.on_accepted(three.clone());
        assert_eq!(observer.last, Some((1, 1)));
        let pending = rx.try_recv().unwrap();
        assert!(Arc::ptr_eq(&pending.value, &one));
        assert_eq!(
            observer.budget.available_permits(),
            BYTES - one.json().len()
        );
        drop(pending);
        assert_eq!(observer.budget.available_permits(), BYTES);
        assert!(rx.is_closed());

        let (mut observer, rx) = limited(3, one.json().len());
        assert_eq!(observer.offer(one.clone()), Ok(()));
        assert_eq!(observer.offer(two.clone()), Err(DeliveryError::Full));
        assert_eq!(observer.offer(three), Err(DeliveryError::Missed));
        drop(rx);
        assert_eq!(observer.offer(two), Err(DeliveryError::Closed));
        let (mut observer, rx) = channel();
        drop(rx);
        observer.on_accepted(one);
        assert!(observer.queue.is_none());
        assert_eq!(observer.last, None);
    }
}
