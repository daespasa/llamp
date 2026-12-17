fn main() {
    for name in std::env::args_os().skip(1) {
        println!(
            "{}",
            termy_quota::quota::read(std::path::Path::new(&name))
                .unwrap_or(serde_json::Value::Null)
        );
    }
}
