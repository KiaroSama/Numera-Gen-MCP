use crate::compat::value::{Value, json};
use crate::error::{NumeraError, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashMap, path::Path};
use uuid::Uuid;

type StoredRequestRow = (
    String,
    String,
    String,
    Option<String>,
    Option<i64>,
    i64,
    i64,
);

#[derive(Clone, Debug)]
pub struct Receipt {
    pub value: Value,
    pub generation: Option<i64>,
}

impl Receipt {
    pub fn new(value: Value) -> Self {
        Self {
            value,
            generation: None,
        }
    }
    pub fn id(&self) -> Result<&str> {
        self.value["request_id"]
            .as_str()
            .ok_or_else(NumeraError::runtime)
    }
    pub fn status(&self) -> &str {
        self.value["status"].as_str().unwrap_or("")
    }
    pub fn stamp(&mut self, generation: i64) {
        self.generation = Some(generation);
    }
    pub fn touch(&mut self) {
        self.value["updated_at"] = json!(timestamp());
    }
}

pub struct RequestRow {
    pub receipt: Receipt,
    pub identity: String,
    pub fingerprint: String,
    pub owner: Option<String>,
    pub lease: i64,
    pub generation: i64,
    pub reservation: i64,
}

pub struct Store {
    pub(super) db: Connection,
    pub owner: String,
    pub(super) generations: HashMap<String, i64>,
    lease_clock: Box<dyn Fn() -> i64 + Send + Sync>,
    pub(crate) persistence: Box<dyn super::Persistence>,
}

pub(super) fn timestamp() -> String {
    crate::time_utc::rfc3339_millis()
}
pub(super) fn busy(status: &str) -> bool {
    matches!(status, "prepared" | "submitting" | "running" | "finalizing")
}
pub(super) fn terminal(status: &str) -> bool {
    matches!(status, "completed" | "partial" | "failed" | "cancelled")
}

impl Store {
    pub const LEASE_MS: i64 = 30000;
    pub fn open(directory: &Path) -> Result<Self> {
        Self::open_with_lease_clock(directory, crate::time_utc::now_millis)
    }

    /// Supplies lease time only; receipt timestamps and I/O deadlines remain real-time.
    pub fn open_with_lease_clock(
        directory: &Path,
        clock: impl Fn() -> i64 + Send + Sync + 'static,
    ) -> Result<Self> {
        Self::open_with_ports(directory, clock, super::NativePersistence)
    }

    /// Keeps ordinary file I/O while allowing an instance-owned persistence implementation.
    pub fn open_with_persistence(
        directory: &Path,
        persistence: impl super::Persistence + 'static,
    ) -> Result<Self> {
        Self::open_with_ports(directory, crate::time_utc::now_millis, persistence)
    }

    fn open_with_ports(
        directory: &Path,
        clock: impl Fn() -> i64 + Send + Sync + 'static,
        persistence: impl super::Persistence + 'static,
    ) -> Result<Self> {
        Ok(Self {
            db: super::migration::open(directory)?,
            owner: Uuid::new_v4().to_string(),
            generations: HashMap::new(),
            lease_clock: Box::new(clock),
            persistence: Box::new(persistence),
        })
    }

    pub(super) fn lease_now(&self) -> i64 {
        (self.lease_clock)()
    }

    pub(super) fn transaction<T>(
        &mut self,
        action: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.db
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(|_| NumeraError::storage())?;
        match action(self) {
            Ok(value) => {
                if self.db.execute_batch("COMMIT").is_err() {
                    let _ = self.db.execute_batch("ROLLBACK");
                    return Err(NumeraError::storage());
                }
                Ok(value)
            }
            Err(error) => {
                let _ = self.db.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    pub(super) fn row(&self, id: &str) -> Result<RequestRow> {
        let row: Option<StoredRequestRow> = self.db.query_row(
            "SELECT receipt,identity,fingerprint,owner,lease,generation,reservation FROM requests WHERE id=?",
            [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?)))
            .optional().map_err(|_|NumeraError::storage())?;
        let (receipt, identity, fingerprint, owner, lease, generation, reservation) =
            row.ok_or_else(|| NumeraError::new("invalid_input", "Unknown owned request ID."))?;
        Ok(RequestRow {
            receipt: Receipt {
                value: Value::parse_with_limit(&receipt, 128 * 1024 * 1024)
                    .map_err(|_| NumeraError::storage())?,
                generation: Some(generation),
            },
            identity,
            fingerprint,
            owner,
            lease: lease.unwrap_or(0),
            generation,
            reservation,
        })
    }

    pub fn get(&self, id: &str) -> Result<Receipt> {
        Ok(self.row(id)?.receipt)
    }
    pub fn identity(&self, id: &str) -> Result<String> {
        Ok(self.row(id)?.identity)
    }
    pub fn owns(&self, id: &str, receipt: Option<&Receipt>) -> Result<bool> {
        let row = self.row(id)?;
        let generation = receipt.and_then(|r| r.generation).or_else(|| {
            if receipt.is_none() {
                self.generations.get(id).copied()
            } else {
                None
            }
        });
        Ok(row.owner.as_deref() == Some(self.owner.as_str())
            && Some(row.generation) == generation
            && row.lease > self.lease_now())
    }

    pub(super) fn fence(&self, id: &str, receipt: Option<&Receipt>) -> Result<RequestRow> {
        let row = self.row(id)?;
        if receipt.is_some() && !self.owns(id, receipt)? {
            return Err(NumeraError::new(
                "outcome_unknown",
                "Request writer generation changed; stale writes are fenced.",
            )
            .stage("storage"));
        }
        if !self.owns(id, None)? {
            return Err(NumeraError::new("outcome_unknown","Request writer lease changed; stale writes are fenced. Recover the existing request, never resubmit.").stage("storage"));
        }
        Ok(row)
    }

    pub fn prepare(
        &mut self,
        receipt: Receipt,
        hash: &str,
        identity: &str,
    ) -> Result<(bool, Receipt)> {
        self.transaction(|store| store.prepare_in_transaction(receipt, hash, identity))
    }

    pub(super) fn prepare_in_transaction(
        &mut self,
        mut receipt: Receipt,
        hash: &str,
        identity: &str,
    ) -> Result<(bool, Receipt)> {
        let id = receipt.id()?.to_owned();
        let old: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT fingerprint,identity FROM requests WHERE id=?",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| NumeraError::storage())?;
        if let Some((old_hash, old_identity)) = old {
            if old_hash != hash || old_identity != identity {
                return Err(NumeraError::new(
                    "request_id_conflict",
                    "Request ID is already bound to different effective inputs or connection identity.",
                ));
            }
            self.expire(Some(&id))?;
            return Ok((false, self.get(&id)?));
        }
        self.db.execute("INSERT INTO requests(id,fingerprint,identity,receipt,owner,lease) VALUES(?,?,?,?,?,?)",
            params![id,hash,identity,receipt.value.to_string(),self.owner,self.lease_now()+Self::LEASE_MS]).map_err(|_|NumeraError::storage())?;
        self.generations.insert(id, 1);
        receipt.stamp(1);
        Ok((true, receipt))
    }

    pub fn update(&self, receipt: &mut Receipt) -> Result<()> {
        self.persistence.before_receipt_update()?;
        let id = receipt.id()?.to_owned();
        self.fence(&id, None)?;
        if receipt.generation != self.generations.get(&id).copied() {
            return Err(NumeraError::new(
                "outcome_unknown",
                "Receipt belongs to an earlier writer generation; stale writes are fenced.",
            )
            .stage("storage"));
        }
        receipt.touch();
        let changed = self.db.execute(
            "UPDATE requests SET receipt=?,reservation=CASE WHEN ? THEN reservation ELSE 0 END WHERE id=? AND owner=? AND generation=? AND lease>?",
            params![
                receipt.value.to_string(),
                busy(receipt.status()),
                id,
                self.owner,
                receipt.generation,
                self.lease_now()
            ],
        )
        .map_err(|_| NumeraError::storage())?;
        if changed != 1 {
            return Err(NumeraError::new(
                "outcome_unknown",
                "Receipt lease expired or writer generation was superseded; stale writes are fenced.",
            )
            .stage("storage"));
        }
        Ok(())
    }

    /// Publish the final receipt and relinquish its writer in one durable commit.
    pub fn update_and_release(&mut self, receipt: &mut Receipt) -> Result<()> {
        let id = receipt.id()?.to_owned();
        let before = receipt.clone();
        let generation = self.generations.get(&id).copied();
        let result = self.transaction(|store| {
            store.update(receipt)?;
            store.release(&id, Some(receipt))
        });
        if result.is_err() {
            *receipt = before;
            if let Some(generation) = generation {
                self.generations.insert(id, generation);
            }
        }
        result
    }

    pub fn renew(&self, id: &str, receipt: Option<&Receipt>) -> Result<bool> {
        let generation = receipt.and_then(|r| r.generation).or_else(|| {
            if receipt.is_none() {
                self.generations.get(id).copied()
            } else {
                None
            }
        });
        let Some(generation) = generation else {
            return Ok(false);
        };
        Ok(self
            .db
            .execute(
                "UPDATE requests SET lease=? WHERE id=? AND owner=? AND generation=? AND lease>?",
                params![
                    self.lease_now() + Self::LEASE_MS,
                    id,
                    self.owner,
                    generation,
                    self.lease_now()
                ],
            )
            .map_err(|_| NumeraError::storage())?
            == 1)
    }

    pub fn release(&mut self, id: &str, receipt: Option<&Receipt>) -> Result<()> {
        let generation = receipt.and_then(|r| r.generation).or_else(|| {
            if receipt.is_none() {
                self.generations.get(id).copied()
            } else {
                None
            }
        });
        if let Some(generation) = generation {
            self.db.execute("UPDATE requests SET owner=NULL,lease=0,reservation=CASE WHEN json_extract(receipt,'$.upstream_terminal') IS NOT NULL THEN 0 ELSE reservation END WHERE id=? AND owner=? AND generation=?",
                params![id,self.owner,generation]).map_err(|_|NumeraError::storage())?;
        }
        if self.generations.get(id).copied() == generation {
            self.generations.remove(id);
        }
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        self.get(id)?;
        self.db
            .execute("UPDATE requests SET cancel=1 WHERE id=?", [id])
            .map_err(|_| NumeraError::storage())?;
        Ok(())
    }
    pub fn cancelled(&self, id: &str) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT cancel FROM requests WHERE id=?", [id], |r| {
                r.get::<_, i64>(0)
            })
            .optional()
            .map_err(|_| NumeraError::storage())?
            == Some(1))
    }
    pub fn add_output(&self, output: &Value) -> Result<()> {
        let text = |key: &str| {
            output[key]
                .as_js_string()
                .map(|value| String::from_utf16_lossy(value.as_utf16()))
                .ok_or_else(NumeraError::storage)
        };
        self.db
            .execute(
                "INSERT INTO outputs VALUES(?,?,?)",
                params![text("output_id")?, text("request_id")?, output.to_string()],
            )
            .map_err(|_| NumeraError::storage())?;
        Ok(())
    }
    pub fn output(&self, id: &str) -> Result<Value> {
        let value: Option<String> = self
            .db
            .query_row("SELECT metadata FROM outputs WHERE id=?", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|_| NumeraError::storage())?;
        Value::parse_with_limit(
            &value.ok_or_else(|| NumeraError::new("invalid_input", "Unknown owned output ID."))?,
            128 * 1024 * 1024,
        )
        .map_err(|_| NumeraError::storage())
    }
    pub fn delete_output(&self, id: &str) -> Result<()> {
        let changed = self
            .db
            .execute("DELETE FROM outputs WHERE id=?", [id])
            .map_err(|_| NumeraError::storage())?;
        if changed == 0 {
            return Err(NumeraError::new(
                "invalid_input",
                "Unknown owned output ID.",
            ));
        }
        Ok(())
    }
    /// Looks up compact request receipt metadata (model, connection, cost_usd, cost_source) for an output.
    pub fn receipt_meta_for_request(
        &self,
        request_id: &str,
    ) -> Option<(String, String, Option<f64>, String)> {
        let raw: String = self
            .db
            .query_row(
                "SELECT receipt FROM requests WHERE id=?",
                [request_id],
                |r| r.get(0),
            )
            .optional()
            .ok()??;
        let v = Value::parse_with_limit(&raw, 128 * 1024 * 1024).ok()?;
        let model = v["model"]
            .as_str()
            .or_else(|| v["requested_model"].as_str())
            .or_else(|| v["effective"]["model"].as_str())
            .or_else(|| v["route"]["model"].as_str())
            .unwrap_or("")
            .to_owned();
        let connection = v["connection"]
            .as_str()
            .or_else(|| v["effective"]["connection"].as_str())
            .or_else(|| v["route"]["connection"].as_str())
            .unwrap_or("")
            .to_owned();
        let mut cost = v["cost"]["cost_usd"]
            .as_f64()
            .or_else(|| v["cost_usd"].as_f64());
        let mut cost_source = v["cost"]["source"]
            .as_str()
            .or_else(|| v["cost_source"].as_str())
            .unwrap_or("")
            .to_owned();
        if cost.is_none() && !model.is_empty() {
            let est = crate::router::usage::estimate_cost(
                crate::router::usage::lookup_catalog_model_for(
                    v["provider"].as_str().unwrap_or(""),
                    &model,
                ),
                &model,
                &serde_json::json!({}),
            );
            if let Some(usd) = est.estimated_usd {
                cost = Some(usd);
                if cost_source.is_empty() {
                    cost_source = est.source.to_owned();
                }
            }
        }
        Some((model, connection, cost, cost_source))
    }

    pub fn list_jobs(&self, status: Option<&str>, offset: u32, limit: u32) -> Result<Vec<Value>> {
        let mut statement = self
            .db
            .prepare("SELECT receipt FROM requests ORDER BY rowid DESC")
            .map_err(|_| NumeraError::storage())?;
        let rows = statement
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|_| NumeraError::storage())?;
        let mut matched = Vec::new();
        let mut skipped = 0u32;
        let target = usize::try_from(limit).unwrap_or(20).saturating_add(1);
        for row in rows {
            let text = row.map_err(|_| NumeraError::storage())?;
            let receipt = Value::parse_with_limit(&text, 128 * 1024 * 1024)
                .map_err(|_| NumeraError::storage())?;
            let row_status = receipt["status"].as_str().unwrap_or("");
            if let Some(filter) = status
                && row_status != filter
            {
                continue;
            }
            if skipped < offset {
                skipped += 1;
                continue;
            }
            let output_count = receipt["outputs"].as_array().map_or(0, Vec::len);
            let has_upstream_job = !receipt["upstream_job"].is_null();
            matched.push(json!({
                "request_id": receipt["request_id"],
                "status": receipt["status"],
                "connection": receipt["connection"],
                "model": receipt.get("model").filter(|v| !v.is_null()).or_else(|| receipt.get("requested_model")).cloned().unwrap_or(Value::Null),
                "provider": receipt["provider"], "mode": receipt["mode"],
                "cost_usd": receipt["cost_usd"],
                "icon_url": receipt.get("icon_url").or_else(|| receipt.get("iconUrl")).cloned().unwrap_or(Value::Null),
                "created_at": receipt["created_at"],
                "updated_at": receipt["updated_at"],
                "output_count": output_count,
                "has_upstream_job": has_upstream_job,
            }));
            if matched.len() >= target {
                break;
            }
        }
        Ok(matched)
    }
    /// Reads all stored request receipts (bounded to 5000 most recent) for local cost summaries.
    pub fn list_receipts_for_usage(&self) -> Result<Vec<Value>> {
        let mut stmt = self
            .db
            .prepare("SELECT receipt FROM requests ORDER BY rowid DESC LIMIT 5000")
            .map_err(|_| NumeraError::storage())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|_| NumeraError::storage())?;
        let mut out = Vec::new();
        for row in rows {
            let text = row.map_err(|_| NumeraError::storage())?;
            if let Ok(receipt) = Value::parse_with_limit(&text, 128 * 1024 * 1024) {
                out.push(receipt);
            }
        }
        Ok(out)
    }
    pub fn list_outputs(&self, offset: u32, limit: u32) -> Result<Vec<Value>> {
        let mut stmt = self
            .db
            .prepare("SELECT metadata FROM outputs ORDER BY rowid DESC LIMIT ? OFFSET ?")
            .map_err(|_| NumeraError::storage())?;
        let rows: Vec<String> = stmt
            .query_map(params![limit + 1, offset], |r| r.get(0))
            .and_then(Iterator::collect)
            .map_err(|_| NumeraError::storage())?;
        rows.into_iter()
            .map(|v| {
                Value::parse_with_limit(&v, 128 * 1024 * 1024).map_err(|_| NumeraError::storage())
            })
            .collect()
    }
    /// Studio Library view: strips Windows `\\?\` prefixes and joins model/connection/cost metadata.
    pub fn list_outputs_enriched(&self, offset: u32, limit: u32) -> Result<Vec<Value>> {
        let mut stmt = self
            .db
            .prepare(
                "SELECT o.metadata, r.receipt FROM outputs o LEFT JOIN requests r ON r.id = o.request_id ORDER BY o.rowid DESC LIMIT ? OFFSET ?",
            )
            .map_err(|_| NumeraError::storage())?;
        let rows: Vec<(String, Option<String>)> = stmt
            .query_map(params![limit + 1, offset], |r| Ok((r.get(0)?, r.get(1)?)))
            .and_then(Iterator::collect)
            .map_err(|_| NumeraError::storage())?;
        rows.into_iter()
            .map(|(v, receipt_raw)| {
                let mut out = Value::parse_with_limit(&v, 128 * 1024 * 1024)
                    .map_err(|_| NumeraError::storage())?;
                if let Some(raw) = out["path"].as_str().map(str::to_owned) {
                    out["path"] = json!(crate::files::output::strip_windows_unc(&raw));
                }
                if let Some(raw_r) = receipt_raw
                    && let Ok(r) = Value::parse_with_limit(&raw_r, 128 * 1024 * 1024)
                {
                    if out.get("model").is_none()
                        && let Some(m) = r["model"]
                            .as_str()
                            .or_else(|| r["requested_model"].as_str())
                            .or_else(|| r["effective"]["model"].as_str())
                            .or_else(|| r["route"]["model"].as_str())
                    {
                        out["model"] = json!(m);
                    }
                    if out.get("connection").is_none()
                        && let Some(c) = r["connection"]
                            .as_str()
                            .or_else(|| r["effective"]["connection"].as_str())
                            .or_else(|| r["route"]["connection"].as_str())
                    {
                        out["connection"] = json!(c);
                    }
                    if out.get("provider").is_none()
                        && let Some(p) = r["provider"].as_str()
                    {
                        out["provider"] = json!(p);
                    }
                    if out.get("adapter").is_none()
                        && let Some(a) = r["adapter"].as_str()
                    {
                        out["adapter"] = json!(a);
                    }
                    if out.get("icon_url").is_none()
                        && let Some(ic) = r.get("icon_url").or_else(|| r.get("iconUrl"))
                        && (ic.is_string() || ic.is_null())
                    {
                        out["icon_url"] = ic.clone();
                    }
                    if out.get("engine").is_none()
                        && let Some(eng) = r["upstream_job"]["engine"].as_str()
                    {
                        out["engine"] = json!(eng);
                    }
                    if out.get("cost_usd").is_none()
                        && let Some(usd) = r["cost"]["cost_usd"]
                            .as_f64()
                            .or_else(|| r["cost_usd"].as_f64())
                    {
                        out["cost_usd"] = json!(usd);
                    }
                    if out.get("cost_source").is_none()
                        && let Some(src) = r["cost"]["source"]
                            .as_str()
                            .or_else(|| r["cost_source"].as_str())
                    {
                        out["cost_source"] = json!(src);
                    }
                    if out.get("cost_usd").is_none()
                        && let Some(m) = out["model"].as_str()
                    {
                        let est = crate::router::usage::estimate_cost(
                            crate::router::usage::lookup_catalog_model_for(
                                out["provider"].as_str().unwrap_or(""),
                                m,
                            ),
                            m,
                            &serde_json::json!({}),
                        );
                        if let Some(usd) = est.estimated_usd {
                            out["cost_usd"] = json!(usd);
                            if out.get("cost_source").is_none() {
                                out["cost_source"] = json!(est.source);
                            }
                        }
                    }
                }
                Ok(out)
            })
            .collect()
    }
    pub fn save_continuation(&self, id: &str, scope: &str, value: &Value) -> Result<()> {
        let text = value.to_string();
        if text.len() > 1024 * 1024 {
            return Err(NumeraError::new(
                "invalid_response",
                "Continuation metadata exceeds private state limit.",
            ));
        }
        self.db
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(|_| NumeraError::storage())?;
        let outcome = (|| -> Result<()> {
            self.fence(id, None)?;
            self.db
                .execute(
                    "INSERT INTO continuation VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET scope=excluded.scope,value=excluded.value",
                    params![id, scope, text],
                )
                .map_err(|_| NumeraError::storage())?;
            Ok(())
        })();
        match outcome {
            Ok(()) => self
                .db
                .execute_batch("COMMIT")
                .map_err(|_| NumeraError::storage()),
            Err(error) => {
                let _ = self.db.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }
    pub fn continuation(&self, id: &str, scope: &str) -> Result<Value> {
        let row: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT scope,value FROM continuation WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| NumeraError::storage())?;
        match row {
            None => Ok(Value::Null),
            Some((old, value)) if old == scope => {
                Value::parse_with_limit(&value, 1024 * 1024).map_err(|_| NumeraError::storage())
            }
            _ => Err(NumeraError::new(
                "permission_denied",
                "Continuation scope does not match the selected connection/account/model.",
            )),
        }
    }
}

#[cfg(test)]
mod tests_meta {
    use super::*;

    #[test]
    fn receipt_meta_resolves_nested_model_and_fallback_cost() {
        let dir = std::env::temp_dir().join(format!("numera-store-meta-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir).unwrap();
        for (id, payload) in [
            (
                "r1",
                serde_json::json!({
                    "request_id": "r1",
                    "model": "gpt-image-2",
                    "connection": "c1",
                    "cost": { "cost_usd": 0.04, "source": "reported" }
                }),
            ),
            (
                "r2",
                serde_json::json!({
                    "request_id": "r2",
                    "effective": { "model": "gpt-image-1.5", "connection": "c2" },
                    "cost_usd": 0.02,
                    "cost_source": "estimated"
                }),
            ),
            (
                "r3",
                serde_json::json!({
                    "request_id": "r3",
                    "route": { "model": "gpt-image-1", "connection": "c3" }
                }),
            ),
            (
                "r4",
                serde_json::json!({
                    "request_id": "r4",
                    "requested_model": "unknown-xyz"
                }),
            ),
        ] {
            store
                .db
                .execute(
                    "INSERT INTO requests(id,fingerprint,identity,receipt,owner,lease,cancel,generation,reservation) VALUES(?,?,?,?,?,?,?,?,?)",
                    params![id, "h1", "id1", payload.to_string(), Option::<String>::None, Option::<i64>::None, 0i64, 1i64, 0i64],
                )
                .unwrap();
        }
        for (oid, rid, meta) in [
            (
                "o1",
                "r1",
                serde_json::json!({
                    "output_id": "o1",
                    "request_id": "r1",
                    "path": r"\\?\G:\out\a.png",
                    "model": "preset",
                    "connection": "preset-c",
                    "cost_usd": 0.09,
                    "cost_source": "preset"
                }),
            ),
            (
                "o2",
                "r2",
                serde_json::json!({ "output_id": "o2", "request_id": "r2", "path": r"\\?\G:\out\b.png" }),
            ),
            (
                "o3",
                "r3",
                serde_json::json!({ "output_id": "o3", "request_id": "r3", "path": r"G:\out\c.png" }),
            ),
        ] {
            store
                .db
                .execute(
                    "INSERT INTO outputs(id,request_id,metadata) VALUES(?,?,?)",
                    params![oid, rid, meta.to_string()],
                )
                .unwrap();
        }
        let (m1, c1, u1, s1) = store.receipt_meta_for_request("r1").unwrap();
        assert_eq!(
            (m1.as_str(), c1.as_str(), u1, s1.as_str()),
            ("gpt-image-2", "c1", Some(0.04), "reported")
        );
        let (m2, c2, u2, s2) = store.receipt_meta_for_request("r2").unwrap();
        assert_eq!(
            (m2.as_str(), c2.as_str(), u2, s2.as_str()),
            ("gpt-image-1.5", "c2", Some(0.02), "estimated")
        );
        let (m3, c3, _u3, _s3) = store.receipt_meta_for_request("r3").unwrap();
        assert_eq!((m3.as_str(), c3.as_str()), ("gpt-image-1", "c3"));
        let (m4, _c4, u4, _s4) = store.receipt_meta_for_request("r4").unwrap();
        assert_eq!((m4.as_str(), u4), ("unknown-xyz", None));
        assert!(store.receipt_meta_for_request("missing").is_none());
        let enriched = store.list_outputs_enriched(0, 10).unwrap();
        assert_eq!(enriched.len(), 3);
        assert!(
            enriched
                .iter()
                .all(|o| !o["path"].as_str().unwrap().starts_with(r"\\?\"))
        );
        assert!(
            enriched
                .iter()
                .any(|o| o["output_id"] == "o1" && o["model"] == "preset")
        );
        assert!(enriched.iter().any(|o| o["output_id"] == "o2"
            && o["model"] == "gpt-image-1.5"
            && o["cost_usd"] == 0.02));
        assert!(
            enriched
                .iter()
                .any(|o| o["output_id"] == "o3" && o["model"] == "gpt-image-1")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
