//! Notify Studio only after the existing submission transaction commits a durable intent.
//! This signal never reserves capacity, retries work, or submits a provider request itself.
use crate::{error::Result, jobs::Receipt};
use std::sync::Mutex;
use tokio::sync::oneshot;

tokio::task_local! {
    static ADMISSION: Mutex<Option<oneshot::Sender<Result<Receipt>>>>;
}

pub async fn observe<F: std::future::Future>(
    sender: oneshot::Sender<Result<Receipt>>,
    future: F,
) -> F::Output {
    ADMISSION.scope(Mutex::new(Some(sender)), future).await
}

/// Call immediately after a successful durable transaction, including an existing intent.
pub fn persisted(receipt: &Receipt) {
    finish(Ok(receipt.clone()));
}

/// Deliver preflight failure if no intent was persisted, without inventing an accepted job.
pub fn finish(result: Result<Receipt>) {
    let _ = ADMISSION.try_with(|sender| {
        if let Ok(mut slot) = sender.lock()
            && let Some(sender) = slot.take()
        {
            let _ = sender.send(result);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compat::value::json, error::NumeraError};

    #[tokio::test]
    async fn committed_receipt_is_delivered_once_and_isolated_between_tasks() {
        let (tx, mut rx) = oneshot::channel();
        observe(tx, async {
            assert!(matches!(
                rx.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));
            let receipt = Receipt::new(json!({"request_id":"committed","status":"prepared"}));
            persisted(&receipt);
            finish(Err(NumeraError::runtime()));
            assert_eq!(rx.await.unwrap().unwrap().id().unwrap(), "committed");
        })
        .await;
        let (tx, rx) = oneshot::channel();
        observe(tx, async {
            finish(Err(NumeraError::new(
                "invalid_input",
                "Rejected before admission.",
            )));
        })
        .await;
        assert_eq!(rx.await.unwrap().unwrap_err().code, "invalid_input");
        // Ordinary MCP/CLI calls have no observer and keep their original behavior.
        finish(Err(NumeraError::runtime()));
    }
}
