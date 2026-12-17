use serde_json::{json, Value};
use termy_quota::{discovery::Search, profiles, tools};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let v: Value = serde_json::from_reader(std::io::stdin().lock())?;
    let result = match v["op"].as_str() {
        Some("projects") => {
            let search = Search::default();
            let grant = search.prepare(&v["roots"])?;
            search.scan(grant["id"].as_u64().ok_or("selection")?, &v["existing"])?
        }
        Some("clients") => {
            json!({"info":profiles::scan(),"clients":tools::detect(serde_json::from_value(v["manual"].clone())?)})
        }
        Some("jira_search") => {
            termy_quota::issues::search(&v).unwrap_or_else(|error| json!({"error":error}))
        }
        Some("profiles") => json!(profiles::profiles()),
        _ => return Err("unknown request".into()),
    };
    println!("{result}");
    Ok(())
}
