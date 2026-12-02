//! Queue primitives under development. Not connected to the prototype server.
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

const ACTIVE: &str =
    "'retrieving','transcribing','analyzing','selecting_visuals','validating','rendering'";

pub fn claim(
    con: &mut Connection,
    owner: &str,
    now: f64,
    lease_seconds: f64,
    stamp: &str,
) -> rusqlite::Result<Option<String>> {
    let tx = con.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let moved: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM library_location)", [], |r| {
        r.get(0)
    })?;
    if moved {
        return Err(rusqlite::Error::InvalidQuery);
    }
    tx.execute(&format!("UPDATE jobs SET state='queued',lease_owner=NULL,lease_until=NULL WHERE state IN ({ACTIVE}) AND (lease_until IS NULL OR lease_until<?1)"), [now])?;
    tx.execute("UPDATE jobs SET state='cancelled',lease_owner=NULL,lease_until=NULL,updated_at=?1 WHERE cancel_requested=1 AND state IN ('queued','waiting_for_quota')", [stamp])?;
    let active: bool = tx.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM jobs WHERE state IN ({ACTIVE}) AND lease_until>=?1)"),
        [now],
        |r| r.get(0),
    )?;
    if active {
        tx.commit()?;
        return Ok(None);
    }
    let id: Option<String> = tx.query_row("SELECT id FROM jobs WHERE state IN ('queued','waiting_for_quota') AND next_run_at<=?1 AND cancel_requested=0 AND (lease_until IS NULL OR lease_until<?1) ORDER BY created_at LIMIT 1", [now], |r| r.get(0)).optional()?;
    if let Some(ref id) = id {
        tx.execute("UPDATE jobs SET state='retrieving',lease_owner=?1,lease_until=?2,heartbeat=?3,attempts=attempts+1,updated_at=?4 WHERE id=?5", params![owner, now + lease_seconds, now, stamp, id])?;
    }
    tx.commit()?;
    Ok(id)
}

fn assert_current(con: &Connection) -> rusqlite::Result<()> {
    let moved: bool = con.query_row("SELECT EXISTS(SELECT 1 FROM library_location)", [], |r| {
        r.get(0)
    })?;
    if moved {
        Err(rusqlite::Error::InvalidQuery)
    } else {
        Ok(())
    }
}

pub fn heartbeat(
    con: &mut Connection,
    id: &str,
    owner: &str,
    now: f64,
    lease_seconds: f64,
) -> rusqlite::Result<bool> {
    let tx = con.transaction_with_behavior(TransactionBehavior::Immediate)?;
    assert_current(&tx)?;
    let changed = tx.execute("UPDATE jobs SET heartbeat=?1,lease_until=?2 WHERE id=?3 AND lease_owner=?4 AND state NOT IN ('complete','failed','cancelled','awaiting_approval','waiting_for_quota')", params![now, now+lease_seconds, id, owner])? != 0;
    tx.commit()?;
    Ok(changed)
}

pub fn checkpoint(
    con: &mut Connection,
    id: &str,
    name: &str,
    value: &str,
    owner: &str,
    stamp: &str,
) -> rusqlite::Result<bool> {
    if name.is_empty()
        || name.len() > 180
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let tx = con.transaction_with_behavior(TransactionBehavior::Immediate)?;
    assert_current(&tx)?;
    let owns: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM jobs WHERE id=?1 AND lease_owner=?2 AND cancel_requested=0)",
        params![id, owner],
        |r| r.get(0),
    )?;
    if !owns {
        return Ok(false);
    }
    tx.execute("INSERT INTO checkpoints VALUES(?1,?2,?3,?4) ON CONFLICT(job_id,name) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at", params![id,name,value,stamp])?;
    tx.commit()?;
    Ok(true)
}

pub fn cancel(con: &mut Connection, id: &str, stamp: &str) -> rusqlite::Result<Option<String>> {
    let tx = con.transaction_with_behavior(TransactionBehavior::Immediate)?;
    assert_current(&tx)?;
    let state: Option<String> = tx
        .query_row("SELECT state FROM jobs WHERE id=?1", [id], |r| r.get(0))
        .optional()?;
    let Some(state) = state else { return Ok(None) };
    if state == "complete" {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let active = [
        "retrieving",
        "transcribing",
        "analyzing",
        "selecting_visuals",
        "validating",
        "rendering",
    ]
    .contains(&state.as_str());
    let result = if active {
        state
    } else {
        "cancelled".to_owned()
    };
    tx.execute(
        "UPDATE jobs SET cancel_requested=1,state=?1,updated_at=?2 WHERE id=?3",
        params![result, stamp, id],
    )?;
    tx.commit()?;
    Ok(Some(result))
}

pub fn release(con: &mut Connection, id: &str, owner: &str) -> rusqlite::Result<bool> {
    let tx = con.transaction_with_behavior(TransactionBehavior::Immediate)?;
    assert_current(&tx)?;
    let changed = tx.execute(
        "UPDATE jobs SET lease_owner=NULL,lease_until=NULL WHERE id=?1 AND lease_owner=?2",
        params![id, owner],
    )? != 0;
    tx.commit()?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run via rust/tests/verify_queue.py"]
    fn python_fixture_claim() {
        let path = std::env::var("DISTILL_QUEUE_FIXTURE").expect("fixture required");
        let mut db = Connection::open(path).unwrap();
        assert_eq!(
            claim(&mut db, "fixture-owner", 100.0, 60.0, "stamp")
                .unwrap()
                .as_deref(),
            Some("first")
        );
        assert!(heartbeat(&mut db, "first", "fixture-owner", 110.0, 60.0).unwrap());
        assert!(checkpoint(
            &mut db,
            "first",
            "source",
            "{\"ok\":true}",
            "fixture-owner",
            "stamp"
        )
        .unwrap());
        assert_eq!(
            cancel(&mut db, "first", "stamp").unwrap().as_deref(),
            Some("retrieving")
        );
        assert!(release(&mut db, "first", "fixture-owner").unwrap());
        assert_eq!(
            claim(&mut db, "next-owner", 200.0, 60.0, "stamp")
                .unwrap()
                .as_deref(),
            Some("second")
        );
    }
    #[test]
    fn leases_gate_recovery_and_cancelled_work() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE library_location(destination TEXT); CREATE TABLE jobs(id TEXT, state TEXT, lease_owner TEXT,lease_until REAL,heartbeat REAL,cancel_requested INTEGER DEFAULT 0,next_run_at REAL DEFAULT 0,created_at TEXT,updated_at TEXT,attempts INTEGER DEFAULT 0); CREATE TABLE checkpoints(job_id TEXT,name TEXT,value TEXT,updated_at TEXT,PRIMARY KEY(job_id,name)); INSERT INTO jobs(id,state,created_at) VALUES('one','queued','1'),('two','queued','2');").unwrap();
        assert_eq!(
            claim(&mut db, "a", 100.0, 60.0, "t").unwrap().as_deref(),
            Some("one")
        );
        assert_eq!(claim(&mut db, "b", 110.0, 60.0, "t").unwrap(), None);
        assert!(!heartbeat(&mut db, "one", "b", 120.0, 60.0).unwrap());
        assert!(!checkpoint(&mut db, "one", "source", "{}", "b", "t").unwrap());
        assert!(checkpoint(&mut db, "one", "source", "{}", "a", "t").unwrap());
        assert!(checkpoint(&mut db, "one", "../bad", "{}", "a", "t").is_err());
        assert!(heartbeat(&mut db, "one", "a", 120.0, 60.0).unwrap());
        assert_eq!(
            claim(&mut db, "b", 181.0, 60.0, "t").unwrap().as_deref(),
            Some("one")
        );
        assert!(!checkpoint(&mut db, "one", "source", "{}", "a", "t").unwrap());
        assert!(!release(&mut db, "one", "a").unwrap());
        assert_eq!(
            cancel(&mut db, "one", "t").unwrap().as_deref(),
            Some("retrieving")
        );
        assert!(!checkpoint(&mut db, "one", "source", "{}", "b", "t").unwrap());
        assert!(release(&mut db, "one", "b").unwrap());
        db.execute("UPDATE jobs SET state='complete' WHERE id='one'", [])
            .unwrap();
        assert!(cancel(&mut db, "one", "t").is_err());
        assert_eq!(
            cancel(&mut db, "two", "t").unwrap().as_deref(),
            Some("cancelled")
        );
        assert_eq!(cancel(&mut db, "missing", "t").unwrap(), None);
        assert_eq!(claim(&mut db, "a", 200.0, 60.0, "t").unwrap(), None);
        assert_eq!(
            db.query_row("SELECT state FROM jobs WHERE id='two'", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "cancelled"
        );
        db.execute("INSERT INTO library_location VALUES('elsewhere')", [])
            .unwrap();
        assert!(claim(&mut db, "a", 300.0, 60.0, "t").is_err());
        assert!(heartbeat(&mut db, "one", "a", 300.0, 60.0).is_err());
        assert!(checkpoint(&mut db, "one", "source", "{}", "a", "t").is_err());
    }

    #[test]
    fn two_workers_cannot_claim_at_the_same_time() {
        use std::{
            sync::{Arc, Barrier},
            thread,
            time::Duration,
        };
        let path =
            std::env::temp_dir().join(format!("distill-queue-{}.sqlite", std::process::id()));
        let setup = Connection::open(&path).unwrap();
        setup.execute_batch("CREATE TABLE library_location(destination TEXT); CREATE TABLE jobs(id TEXT, state TEXT, lease_owner TEXT,lease_until REAL,heartbeat REAL,cancel_requested INTEGER DEFAULT 0,next_run_at REAL DEFAULT 0,created_at TEXT,updated_at TEXT,attempts INTEGER DEFAULT 0); INSERT INTO jobs(id,state,created_at) VALUES('one','queued','1'),('two','queued','2');").unwrap();
        drop(setup);
        let barrier = Arc::new(Barrier::new(2));
        let threads: Vec<_> = ["a", "b"]
            .into_iter()
            .map(|owner| {
                let barrier = barrier.clone();
                let path = path.clone();
                thread::spawn(move || {
                    let mut db = Connection::open(path).unwrap();
                    db.busy_timeout(Duration::from_secs(5)).unwrap();
                    barrier.wait();
                    claim(&mut db, owner, 100.0, 60.0, "t").unwrap()
                })
            })
            .collect();
        let claimed = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .filter(Option::is_some)
            .count();
        assert_eq!(claimed, 1);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn quota_wait_and_expired_lease_are_respected() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE library_location(destination TEXT); CREATE TABLE jobs(id TEXT, state TEXT, lease_owner TEXT,lease_until REAL,heartbeat REAL,cancel_requested INTEGER DEFAULT 0,next_run_at REAL DEFAULT 0,created_at TEXT,updated_at TEXT,attempts INTEGER DEFAULT 0); INSERT INTO jobs(id,state,created_at,next_run_at) VALUES('later','waiting_for_quota','1',500),('now','queued','2',0);").unwrap();
        assert_eq!(
            claim(&mut db, "one", 100.0, 60.0, "t").unwrap().as_deref(),
            Some("now")
        );
        assert_eq!(claim(&mut db, "two", 160.0, 60.0, "t").unwrap(), None);
        assert_eq!(
            claim(&mut db, "two", 161.0, 60.0, "t").unwrap().as_deref(),
            Some("now")
        );
        db.execute("UPDATE jobs SET state='complete' WHERE id='now'", [])
            .unwrap();
        assert_eq!(claim(&mut db, "one", 499.0, 60.0, "t").unwrap(), None);
        assert_eq!(
            claim(&mut db, "one", 500.0, 60.0, "t").unwrap().as_deref(),
            Some("later")
        );
    }
}
