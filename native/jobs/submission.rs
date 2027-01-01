use super::{Receipt, Store};
use crate::{
    compat::value::{Value, json},
    error::{NumeraError, Result},
};

#[derive(Clone, Copy)]
pub struct SubmissionLimits {
    pub queued: usize,
    pub global: usize,
    pub connection: usize,
    pub bytes: i64,
    pub journal: i64,
}

/// Price snapshot for one submission; evaluated under the same SQLite writer lock as admission.
#[derive(Clone, Copy)]
pub struct BudgetAdmission<'a> {
    pub config: &'a Value,
    pub estimated_usd: Option<f64>,
}

pub struct PreparedSubmission {
    pub fresh: bool,
    pub receipt: Receipt,
    pub admission: Result<bool>,
}

impl Store {
    /// Commit a new intent and, when capacity is available, its reservation together.
    /// The caller may send only after this method returns successful admission.
    pub fn prepare_submission(
        &mut self,
        receipt: Receipt,
        hash: &str,
        identity: &str,
        limits: SubmissionLimits,
    ) -> Result<PreparedSubmission> {
        self.prepare_budgeted_submission(receipt, hash, identity, limits, None)
    }

    pub fn prepare_budgeted_submission(
        &mut self,
        receipt: Receipt,
        hash: &str,
        identity: &str,
        limits: SubmissionLimits,
        budget: Option<BudgetAdmission<'_>>,
    ) -> Result<PreparedSubmission> {
        let id = receipt.id()?.to_owned();
        let previous_generation = self.generations.get(&id).copied();
        let result = self.transaction(|store| {
            let (fresh, mut receipt) = store.prepare_in_transaction(receipt, hash, identity)?;
            let admission = if fresh {
                // Reject a hard cap before committing a fresh intent. Replays never pay again.
                if let Some(budget) = budget {
                    crate::router::usage::check_budget_opt(
                        store,
                        budget.config,
                        budget.estimated_usd,
                    )?;
                }
                store.submission_savepoint(&mut receipt, limits, true, budget)?
            } else {
                Ok(false)
            };
            Ok(PreparedSubmission {
                fresh,
                receipt,
                admission,
            })
        });
        // Restore the owner cache as well as SQL when the outer transaction fails.
        if result.is_err() {
            if let Some(generation) = previous_generation {
                self.generations.insert(id, generation);
            } else {
                self.generations.remove(&id);
            }
        }
        result
    }

    /// Retry only local admission for a persisted queued intent, never the POST.
    pub fn admit_submission(
        &mut self,
        receipt: &mut Receipt,
        limits: SubmissionLimits,
    ) -> Result<bool> {
        self.admit_budgeted_submission(receipt, limits, None)
    }

    pub fn admit_budgeted_submission(
        &mut self,
        receipt: &mut Receipt,
        limits: SubmissionLimits,
        budget: Option<BudgetAdmission<'_>>,
    ) -> Result<bool> {
        let mut candidate = receipt.clone();
        let admitted = self.transaction(|store| {
            store.submission_inner(&mut candidate, limits, false, budget)
        })?;
        if admitted {
            *receipt = candidate;
        }
        Ok(admitted)
    }

    fn submission_savepoint(
        &mut self,
        receipt: &mut Receipt,
        limits: SubmissionLimits,
        check_queue: bool,
        budget: Option<BudgetAdmission<'_>>,
    ) -> Result<Result<bool>> {
        let prepared = receipt.clone();
        self.db
            .execute_batch("SAVEPOINT submission_admission")
            .map_err(|_| NumeraError::storage())?;
        let result = self.submission_inner(receipt, limits, check_queue, budget);
        if result.is_err() {
            self.db
                .execute_batch("ROLLBACK TO submission_admission")
                .map_err(|_| NumeraError::storage())?;
            *receipt = prepared;
        }
        self.db
            .execute_batch("RELEASE submission_admission")
            .map_err(|_| NumeraError::storage())?;
        Ok(result)
    }

    fn submission_inner(
        &mut self,
        receipt: &mut Receipt,
        limits: SubmissionLimits,
        check_queue: bool,
        budget: Option<BudgetAdmission<'_>>,
    ) -> Result<bool> {
        let id = receipt.id()?.to_owned();
        let connection = receipt.value["connection"]
            .as_str()
            .ok_or_else(NumeraError::storage)?
            .to_owned();
        if check_queue && self.queued_in_transaction()? > limits.queued {
            return Err(NumeraError::new(
                "rate_limited",
                "Local bounded queue is full.",
            ));
        }
        if !self.admit_in_transaction(&id, &connection, limits.global, limits.connection)? {
            return Ok(false);
        }
        self.reserve_in_transaction(&id, limits.bytes, limits.journal)?;
        // No network request can start before this transaction commits. Check again here
        // because a queued request may have waited while other requests were admitted.
        if let Some(budget) = budget {
            if let Some(warning) = crate::router::usage::check_budget_opt(
                self,
                budget.config,
                budget.estimated_usd,
            )? {
                receipt.value["warnings"]
                    .as_array_mut()
                    .ok_or_else(NumeraError::storage)?
                    .push(json!(warning));
            }
            receipt.value["budget_reservation"] = json!({
                "estimated_usd": budget.estimated_usd.filter(|v| v.is_finite() && *v >= 0.0),
                "admitted_at": crate::time_utc::rfc3339_millis()
            });
        }
        receipt.value["status"] = json!("submitting");
        receipt.value["generation_outcome"] = json!("unknown");
        receipt.value["another_submission_may_charge"] = json!(true);
        self.update(receipt)?;
        Ok(true)
    }
}
