//! Notification CRUD (infrastructure layer — DB operations for notifications).

use redb::{Database, ReadableDatabase, ReadableTable};

use super::store::RedbDataStore;
use super::tables::{NOTIF_COUNTER, NOTIFICATIONS};
use crate::domain::base::time::chrono_now_ms;
use crate::domain::notification::{NewNotification, Notification};
use crate::domain::repository::{NotificationRepository, RepositoryError};

// ---------------------------------------------------------------------------
// Notification CRUD (infrastructure layer — DB operations for notifications)
// ---------------------------------------------------------------------------

/// Ensure the notifications table exists (no-op in redb — tables are created on first use).
#[allow(dead_code)]
pub fn notification_ensure_table(_db: &Database) -> Result<(), String> {
    Ok(())
}

/// Insert a new notification, assigning an auto-increment ID.
///
/// `sound_enabled` and `default_priority` are snapshots of the current user
/// settings at notification creation time.  Callers that have access to the
/// `UserSettings` should pass real values; legacy callers (e.g. the
/// `notify_create` Tauri command) may pass `false` / `""`.
pub fn insert_notification(
    db: &Database,
    new: &NewNotification,
    sound_enabled: bool,
    default_priority: &str,
) -> Result<u64, String> {
    // Assigned inside the write transaction so concurrent inserts can't
    // return someone else's ID (re-reading the counter after commit races).
    let assigned_id;
    let write_tx = db.begin_write().map_err(|e| e.to_string())?;
    {
        let mut counter_table = write_tx
            .open_table(NOTIF_COUNTER)
            .map_err(|e| e.to_string())?;
        let next_id = counter_table
            .get("next_id")
            .map_err(|e| e.to_string())?
            .map(|g| g.value())
            .unwrap_or(1);

        let notification = Notification {
            id: next_id,
            category: new.category,
            priority: new.priority,
            title: new.title.clone(),
            body: new.body.clone(),
            notif_key: new.notif_key.clone(),
            params_json: new.params_json.clone(),
            action_route: new.action_route.clone(),
            is_read: false,
            sound_enabled,
            default_priority: default_priority.to_string(),
            created_at: chrono_now_ms(),
        };

        let json = serde_json::to_string(&notification).map_err(|e| e.to_string())?;
        let mut notif_table = write_tx
            .open_table(NOTIFICATIONS)
            .map_err(|e| e.to_string())?;
        notif_table
            .insert(next_id, json.as_bytes())
            .map_err(|e| e.to_string())?;

        assigned_id = next_id;
        counter_table
            .insert("next_id", next_id + 1)
            .map_err(|e| e.to_string())?;
    }
    write_tx.commit().map_err(|e| e.to_string())?;
    Ok(assigned_id)
}

/// List all notifications (kept for backward compatibility).
#[allow(dead_code)]
pub fn list_notifications(db: &Database) -> Result<Vec<Notification>, String> {
    let read_tx = db.begin_read().map_err(|e| e.to_string())?;
    let Ok(table) = read_tx.open_table(NOTIFICATIONS) else {
        return Ok(vec![]);
    };
    let mut result = vec![];
    for res in table.iter().map_err(|e| e.to_string())? {
        let (_id, guard) = res.map_err(|e| e.to_string())?;
        let bytes = guard.value();
        let notif: Notification = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        result.push(notif);
    }
    Ok(result)
}

/// List notifications with pagination, newest first (by ID descending).
/// Walks IDs downward from the counter bound, skipping deleted holes, so
/// `offset`/`limit` count live entries (standard pagination semantics).
pub fn list_notifications_paginated(
    db: &Database,
    limit: usize,
    offset: usize,
) -> Result<Vec<Notification>, String> {
    let read_tx = db.begin_read().map_err(|e| e.to_string())?;
    let Ok(table) = read_tx.open_table(NOTIFICATIONS) else {
        return Ok(vec![]);
    };
    let Ok(counter_table) = read_tx.open_table(NOTIF_COUNTER) else {
        return Ok(vec![]);
    };
    let next_id = counter_table
        .get("next_id")
        .map_err(|e| e.to_string())?
        .map(|g| g.value())
        .unwrap_or(1);
    // Cap pre-allocation: callers may pass u64::MAX as "no limit"
    // (capacity overflow would abort under panic=abort).
    let mut result = Vec::with_capacity(limit.min(10_000));
    if limit == 0 {
        return Ok(result);
    }
    // IDs are 1-based; `next_id` is one past the newest allocated ID.
    let mut id = next_id.saturating_sub(1);
    let mut skipped = 0usize;
    while id > 0 {
        match table.get(id) {
            Ok(Some(guard)) => {
                if skipped >= offset {
                    let notif: Notification =
                        serde_json::from_slice(guard.value()).map_err(|e| e.to_string())?;
                    result.push(notif);
                    if result.len() >= limit {
                        break;
                    }
                } else {
                    skipped += 1;
                }
            }
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
        id -= 1;
    }
    Ok(result)
}

/// Get the number of live notifications (scans the table so deletions count).
pub fn notification_count(db: &Database) -> Result<u64, String> {
    let read_tx = db.begin_read().map_err(|e| e.to_string())?;
    let Ok(table) = read_tx.open_table(NOTIFICATIONS) else {
        return Ok(0);
    };
    let mut count = 0u64;
    for res in table.iter().map_err(|e| e.to_string())? {
        res.map_err(|e| e.to_string())?;
        count += 1;
    }
    Ok(count)
}

/// Mark a notification as read.
pub fn mark_read(db: &Database, id: u64) -> Result<(), String> {
    update_notification_field(db, id, |n| n.is_read = true)
}

/// Mark a notification as unread.
pub fn mark_unread(db: &Database, id: u64) -> Result<(), String> {
    update_notification_field(db, id, |n| n.is_read = false)
}

/// Delete a notification by ID.
pub fn delete_notification(db: &Database, id: u64) -> Result<(), String> {
    let write_tx = db.begin_write().map_err(|e| e.to_string())?;
    {
        let mut table = write_tx
            .open_table(NOTIFICATIONS)
            .map_err(|e| e.to_string())?;
        table.remove(id).map_err(|e| e.to_string())?;
    }
    write_tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

/// Delete all notifications.
pub fn delete_all_notifications(db: &Database) -> Result<(), String> {
    let write_tx = db.begin_write().map_err(|e| e.to_string())?;
    {
        let mut table = write_tx
            .open_table(NOTIFICATIONS)
            .map_err(|e| e.to_string())?;
        let keys: Vec<u64> = table
            .iter()
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .map(|(k, _)| k.value())
            .collect();
        for key in keys {
            table.remove(key).map_err(|e| e.to_string())?;
        }
    }
    write_tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

/// Get unread notification count.
pub fn unread_count(db: &Database) -> Result<u64, String> {
    let read_tx = db.begin_read().map_err(|e| e.to_string())?;
    let Ok(table) = read_tx.open_table(NOTIFICATIONS) else {
        return Ok(0);
    };
    let mut count = 0u64;
    for res in table.iter().map_err(|e| e.to_string())? {
        let (_id, guard) = res.map_err(|e| e.to_string())?;
        if let Ok(notif) = serde_json::from_slice::<Notification>(guard.value())
            && !notif.is_read
        {
            count += 1;
        }
    }
    Ok(count)
}

/// Delete all read notifications created before `cutoff_ms`.
pub fn delete_read_before(db: &Database, cutoff_ms: i64) -> Result<u64, String> {
    // Phase 1: collect IDs in a read transaction — no modifications so no cursor invalidation.
    let to_delete: Vec<u64> = {
        let read_tx = db.begin_read().map_err(|e| e.to_string())?;
        let table = read_tx
            .open_table(NOTIFICATIONS)
            .map_err(|e| e.to_string())?;
        table
            .iter()
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .filter_map(|(k, v)| {
                let id = k.value();
                let bytes = v.value();
                let notif: Notification = serde_json::from_slice(bytes).ok()?;
                if notif.is_read && notif.created_at < cutoff_ms {
                    Some(id)
                } else {
                    None
                }
            })
            .collect()
    };

    // Phase 2: delete in a separate write transaction so tree mutations don't
    // invalidate the Phase-1 read cursor.
    let deleted = to_delete.len() as u64;
    if deleted == 0 {
        return Ok(0);
    }
    let write_tx = db.begin_write().map_err(|e| e.to_string())?;
    {
        let mut table = write_tx
            .open_table(NOTIFICATIONS)
            .map_err(|e| e.to_string())?;
        for id in &to_delete {
            table.remove(*id).map_err(|e| e.to_string())?;
        }
    }
    write_tx.commit().map_err(|e| e.to_string())?;
    Ok(deleted)
}

/// Helper: update a single notification field by loading, modifying, and re-saving.
fn update_notification_field(
    db: &Database,
    id: u64,
    f: impl FnOnce(&mut Notification),
) -> Result<(), String> {
    // Read phase
    let notif = {
        let read_tx = db.begin_read().map_err(|e| e.to_string())?;
        let table = read_tx
            .open_table(NOTIFICATIONS)
            .map_err(|e| e.to_string())?;
        let guard = table.get(id).map_err(|e| e.to_string())?;
        let Some(guard) = guard else {
            return Err(format!("Notification {id} not found"));
        };
        let bytes: Vec<u8> = guard.value().to_vec();
        serde_json::from_slice::<Notification>(&bytes).map_err(|e| e.to_string())?
    };

    // Write phase
    let mut notif = notif;
    f(&mut notif);
    let json = serde_json::to_string(&notif).map_err(|e| e.to_string())?;
    let write_tx = db.begin_write().map_err(|e| e.to_string())?;
    {
        let mut table = write_tx
            .open_table(NOTIFICATIONS)
            .map_err(|e| e.to_string())?;
        table
            .insert(id, json.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    write_tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Repository impls
// ---------------------------------------------------------------------------

impl NotificationRepository for RedbDataStore {
    fn notification_ensure_table(&self) -> Result<(), RepositoryError> {
        notification_ensure_table(&self.db).map_err(RepositoryError::Database)
    }

    fn notification_insert(&self, json: &str) -> Result<u64, RepositoryError> {
        let new: crate::domain::notification::NewNotification = serde_json::from_str(json)
            .map_err(|e| RepositoryError::Serialization(e.to_string()))?;
        insert_notification(&self.db, &new, false, "").map_err(RepositoryError::Database)
    }

    fn notification_insert_with_settings(
        &self,
        json: &str,
        sound_enabled: bool,
        default_priority: &str,
    ) -> Result<u64, RepositoryError> {
        let new: crate::domain::notification::NewNotification = serde_json::from_str(json)
            .map_err(|e| RepositoryError::Serialization(e.to_string()))?;
        insert_notification(&self.db, &new, sound_enabled, default_priority)
            .map_err(RepositoryError::Database)
    }

    fn notification_list(&self) -> Result<Vec<(u64, String)>, RepositoryError> {
        list_notifications(&self.db)
            .map(|list| {
                list.into_iter()
                    .map(|n| {
                        let json = serde_json::to_string(&n).unwrap_or_default();
                        (n.id, json)
                    })
                    .collect()
            })
            .map_err(RepositoryError::Database)
    }

    fn notification_list_paginated(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<(u64, String)>, RepositoryError> {
        list_notifications_paginated(&self.db, limit, offset)
            .map(|list| {
                list.into_iter()
                    .map(|n| {
                        let json = serde_json::to_string(&n).unwrap_or_default();
                        (n.id, json)
                    })
                    .collect()
            })
            .map_err(RepositoryError::Database)
    }

    fn notification_count(&self) -> Result<u64, RepositoryError> {
        notification_count(&self.db).map_err(RepositoryError::Database)
    }

    fn notification_mark_read(&self, id: u64) -> Result<(), RepositoryError> {
        mark_read(&self.db, id).map_err(RepositoryError::Database)
    }

    fn notification_mark_unread(&self, id: u64) -> Result<(), RepositoryError> {
        mark_unread(&self.db, id).map_err(RepositoryError::Database)
    }

    fn notification_delete(&self, id: u64) -> Result<(), RepositoryError> {
        delete_notification(&self.db, id).map_err(RepositoryError::Database)
    }

    fn notification_delete_all(&self) -> Result<(), RepositoryError> {
        delete_all_notifications(&self.db).map_err(RepositoryError::Database)
    }

    fn notification_unread_count(&self) -> Result<u64, RepositoryError> {
        unread_count(&self.db).map_err(RepositoryError::Database)
    }

    fn notification_delete_read_before(&self, cutoff_ms: i64) -> Result<u64, RepositoryError> {
        delete_read_before(&self.db, cutoff_ms).map_err(RepositoryError::Database)
    }
}
