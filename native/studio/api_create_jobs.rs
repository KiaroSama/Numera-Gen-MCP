//! Run one approved operation while reporting acceptance only after durable admission.
use super::{Result, Studio, api_create::PlanTicket};
use crate::{
    compat::value::{Value as Compat, json as compat_json},
    error::NumeraError,
    services::{
        admission,
        finalization::locked,
        preview_events::{validate_phase, with_active_preview},
    },
};
use serde_json::{Value, json};

impl Studio {
    pub(super) async fn dispatch_ticket(&self, ticket: PlanTicket) -> Result<Value> {
        let request_id = ticket.args["request_id"]
            .as_str()
            .ok_or_else(NumeraError::runtime)?
            .to_owned();
        let modality = ticket.modality;
        let args = Compat::from_serde(&ticket.args)?;
        let app = self.app.clone();
        let background_id = request_id.clone();
        let (sender, receiver) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            admission::observe(sender, async {
                let result = with_active_preview(
                    app.previews.clone(),
                    background_id.clone(),
                    modality,
                    app.call_snapshot(ticket.generation, &ticket.operation, args, &app.stop),
                )
                .await;
                // An old receipt with the same ID is not acceptance of conflicting new inputs.
                // After genuine admission this notification is already consumed and is a no-op.
                if let Err(error) = &result {
                    admission::finish(Err(error.clone()));
                }
                // The store, including partial and ambiguous results, owns the displayed status.
                let persisted = locked(&app.store).and_then(|store| store.get(&background_id));
                match persisted {
                    Ok(receipt) => {
                        admission::persisted(&receipt);
                        if let Err(error) = super::api_jobs::publish_persisted(&app, &background_id)
                        {
                            app.logger.log(
                                "WARNING",
                                "studio",
                                "Could not reconcile the preview with its durable job.",
                                compat_json!({"requestId": background_id, "code": error.code}),
                            );
                        }
                    }
                    Err(storage_error) => {
                        let error = result.err().unwrap_or(storage_error);
                        app.logger.log(
                            "WARNING",
                            "studio",
                            "Generation was not accepted before durable admission.",
                            compat_json!({"requestId": background_id, "code": error.code}),
                        );
                        admission::finish(Err(error));
                    }
                }
            })
            .await;
        });
        let admitted = receiver.await.map_err(|_| NumeraError::new("outcome_unknown",
            "Submission acknowledgement was interrupted. Inspect this request in Jobs before another submission."))??;
        // The admission signal is emitted by the existing transaction, before any paid POST.
        // Dropping this HTTP response never restarts or duplicates the background operation.
        let snapshot = super::api_jobs::publish_persisted(&self.app, &request_id).ok();
        let status = snapshot
            .as_ref()
            .and_then(|s| s["status"].as_str())
            .unwrap_or_else(|| validate_phase(admitted.status()));
        self.app.logger.log(
            "INFO",
            "studio",
            "Approved job is durably recorded.",
            compat_json!({"requestId": request_id, "status": status}),
        );
        Ok(
            json!({"submitted": true, "request_id": request_id, "job_id": request_id,
            "modality": modality, "status": status, "durable": true}),
        )
    }
}
