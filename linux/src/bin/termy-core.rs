use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, BufRead, Write},
    os::unix::fs::PermissionsExt,
};
use termy_quota::{handle, init};
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("database path")?;
    let db = Connection::open(&path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    init(&db)?;
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let v: Value = serde_json::from_str(&line?).unwrap_or_default();
        let result = handle(&db, &v).unwrap_or_else(|_| json!({"error":true}));
        writeln!(out, "{result}")?;
        out.flush()?;
    }
    Ok(())
}
