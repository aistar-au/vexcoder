use crate::api::client::MockStreamProducer;
use crate::api::stream::StreamParser;
use crate::runtime::backend::SignalStream;
use crate::types::ApiMessage;
use anyhow::Result;
use futures::stream;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct MockApiClient {
    responses: Arc<Mutex<Vec<Vec<String>>>>,
}

impl MockApiClient {
    #[cfg(all(test, unix))]
    pub(crate) fn remaining(&self) -> usize {
        self.responses.lock().unwrap().len()
    }

    pub fn new(responses: Vec<Vec<String>>) -> Self {
        Self {
            responses: Arc::new(Mutex::new(responses)),
        }
    }
}

#[cfg(test)]
impl MockStreamProducer for MockApiClient {
    fn create_mock_stream(&self, _messages: &[ApiMessage]) -> Result<SignalStream> {
        let mut responses_guard = self.responses.lock().unwrap();
        if responses_guard.is_empty() {
            return Err(anyhow::anyhow!(
                "MockApiClient: No more responses configured"
            ));
        }
        let chunks = responses_guard.remove(0);

        let stream = stream::try_unfold(
            (
                chunks.into_iter(),
                StreamParser::new(),
                VecDeque::new(),
                false,
            ),
            |(mut chunks, mut parser, mut pending, mut finished)| async move {
                loop {
                    if let Some(envelope) = pending.pop_front() {
                        return Ok(Some((envelope, (chunks, parser, pending, finished))));
                    }
                    if let Some(error) = parser.take_error() {
                        return Err(error);
                    }
                    if finished {
                        return Ok(None);
                    }
                    if parser.protocol_stream_terminated() {
                        finished = true;
                        pending.extend(parser.finish()?);
                        continue;
                    }
                    match chunks.next() {
                        None => {
                            finished = true;
                            pending.extend(parser.finish()?);
                        }
                        Some(chunk) => {
                            let framed = if chunk.ends_with("\n\n") {
                                chunk
                            } else {
                                format!("{chunk}\n\n")
                            };
                            parser.process_into(framed.as_bytes(), &mut pending);
                        }
                    }
                }
            },
        );

        Ok(Box::pin(stream))
    }
}
