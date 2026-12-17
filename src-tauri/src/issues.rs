//! Read-only Jira search. Authentication and tenant selection remain in acli.
use serde_json::{json, Value};
use std::process::{Command, Stdio};

pub fn key(text: &str) -> bool {
    let Some((project, id)) = text.split_once('-') else {
        return false;
    };
    (2..=15).contains(&project.len())
        && project.starts_with(|c: char| c.is_ascii_uppercase())
        && project
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        && (1..=9).contains(&id.len())
        && !id.starts_with('0')
        && id.bytes().all(|c| c.is_ascii_digit())
}
pub fn jql(text: &str, sprint: bool) -> Result<String, String> {
    let q = text.trim();
    let mut clauses = Vec::new();
    if q.is_empty() {
        clauses.push("assignee = currentUser()".into());
    } else if key(&q.to_ascii_uppercase()) {
        clauses.push(format!("key = {}", q.to_ascii_uppercase()));
    } else {
        if q.chars().count() > 120 || !q.chars().all(|c| c.is_alphanumeric() || " ._-".contains(c))
        {
            return Err("Busca por clave o palabras del título".into());
        }
        clauses.push(format!("summary ~ \"{q}\""));
    }
    if sprint {
        clauses.push("sprint in openSprints()".into())
    }
    Ok(clauses.join(" AND ") + " ORDER BY updated DESC")
}
pub fn project(rows: &Value) -> Result<Value, String> {
    let rows = rows
        .as_array()
        .or_else(|| rows["issues"].as_array())
        .ok_or("Formato de Jira inesperado")?;
    let mut items = Vec::new();
    for row in rows.iter().take(40) {
        let Some(id) = row["key"].as_str().filter(|v| key(v)) else {
            continue;
        };
        let fields = &row["fields"];
        let origin = row["self"]
            .as_str()
            .and_then(|s| s.strip_prefix("https://"))
            .and_then(|s| s.split_once('/'))
            .map(|(host, _)| host)
            .filter(|s| s.ends_with(".atlassian.net") && crate::profiles::alias(s));
        items.push(json!({"key":id,"title":fields["summary"].as_str().unwrap_or_default(),"status":fields["status"]["name"].as_str().unwrap_or_default(),"priority":fields["priority"]["name"].as_str().unwrap_or_default(),"person":fields["assignee"]["displayName"].as_str().unwrap_or_default(),"url":origin.map(|host|format!("https://{host}/browse/{id}"))}));
    }
    Ok(Value::Array(items))
}
pub fn search(params: &Value) -> Result<Value, String> {
    let query = jql(
        params["text"].as_str().unwrap_or_default(),
        params["sprint"] == true,
    )?;
    let path = crate::profiles::program("acli")
        .ok_or("Conecta Jira con acli desde Herramientas y cuentas")?;
    if cfg!(windows) && path.extension().is_none_or(|x| x != "exe") {
        return Err("Instala acli.exe".into());
    }
    let output = Command::new(path)
        .args([
            "jira", "workitem", "search", "--jql", &query, "--json", "--limit", "40",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "No se pudo ejecutar acli")?;
    if !output.status.success() {
        return Err("Revisa la sesión de Jira y el filtro".into());
    }
    let data: Value =
        serde_json::from_slice(&output.stdout).map_err(|_| "Respuesta no válida de Jira")?;
    project(&data)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limited_search() {
        assert_eq!(
            jql("demo-7", true).unwrap(),
            "key = DEMO-7 AND sprint in openSprints() ORDER BY updated DESC"
        );
        assert!(jql("a\" OR key=TEST-1", false).is_err());
        assert!(jql("Versión beta", false).unwrap().starts_with("summary ~"));
    }
    #[test]
    fn limited_response() {
        let data = json!({"issues":[{"key":"DEMO-2","self":"https://demo.atlassian.net/rest/test","fields":{"summary":"Sample","description":"private"}},{"key":"../unsafe"}]});
        let rows = project(&data).unwrap();
        assert_eq!(rows[0]["url"], "https://demo.atlassian.net/browse/DEMO-2");
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert!(!rows.to_string().contains("private"));
    }
}
