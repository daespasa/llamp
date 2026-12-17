//! A disposable, network-free stand-in for the three programs launched in CI.
//! Print only fixed test markers. Arguments and environment never go to logs.
use std::env;
use std::path::PathBuf;

fn main() {
    let exe = env::current_exe().unwrap();
    let command = exe.file_stem().unwrap().to_str().unwrap();
    let args: Vec<_> = env::args().skip(1).collect();
    let cwd = env::current_dir().unwrap();
    let home = PathBuf::from(env::var_os("LLAMP_CI_HOME").unwrap());
    assert_eq!(env::var("TERM_PROGRAM").unwrap(), "Llamp");
    match command {
        "codex" => {
            assert_eq!(
                cwd.canonicalize().unwrap(),
                PathBuf::from(env::var_os("LLAMP_CI_FIXTURE").unwrap())
                    .canonicalize()
                    .unwrap()
            );
            let profile = PathBuf::from(env::var_os("CODEX_HOME").unwrap());
            let name = profile.file_name().unwrap().to_str().unwrap();
            assert!(matches!(name, ".codex-work" | ".codex-personal"));
            assert_eq!(profile.parent(), Some(home.as_path()));
            assert_eq!(
                args,
                [
                    "--model",
                    "local-test",
                    "-c",
                    r#"model_reasoning_effort="high""#,
                    "Llamp · revisar $HOME"
                ]
            );
            println!("LLAMP_TEST_{name}");
        }
        "ssh" | "sftp" => {
            assert_eq!(cwd.canonicalize().unwrap(), home.canonicalize().unwrap());
            let port = if command == "ssh" { "-p" } else { "-P" };
            assert_eq!(args, [port, "2222", "qa@dev-box"]);
            println!("LLAMP_TEST_{command}");
        }
        _ => panic!("Unknown fixture"),
    }
}
