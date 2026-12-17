// Compiled only into the disposable smoke build. Never serve files or make
// outbound requests. The page can only report a fixed result by navigating.
fn ci_web_server() -> Result<String, String> {
    use std::{io::Read, net::TcpListener, time::Duration};
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        for mut stream in listener.incoming().take(24).flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut bytes = [0; 4096];
            let Ok(size) = stream.read(&mut bytes) else {
                continue;
            };
            let data = &bytes[..size];
            let html = if data.starts_with(b"GET /probe ") {
                r#"<!doctype html><title>Llamp test</title><script>
                (async()=>{
                  if(!window.__TAURI_INTERNALS__) return location.replace("/isolated");
                  try {
                    const v=await window.__TAURI_INTERNALS__.invoke("query",{params:{op:"ci_guard"}});
                    location.replace(v===true?"/unexpected":"/invalid");
                  } catch {location.replace("/isolated");}
                })();
                </script>"#
            } else {
                "<!doctype html><title>Local page</title><p>Fixture</p>"
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
                html.len(),html
            );
        }
    });
    Ok(format!("http://{address}/probe"))
}
