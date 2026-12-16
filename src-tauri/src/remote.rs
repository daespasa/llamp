//! Build argv for an explicitly selected OpenSSH destination.
use crate::profiles::alias;
use std::net::Ipv6Addr;

pub fn destination(
    protocol: &str,
    host: &str,
    user: &str,
    port: &str,
) -> Result<Vec<String>, String> {
    let ipv6 = host.parse::<Ipv6Addr>().is_ok();
    if !(alias(host) || ipv6) || (!user.is_empty() && !alias(user)) {
        return Err("Host o usuario no válido".into());
    }
    let option = match protocol {
        "ssh" => "-p",
        "sftp" => "-P",
        _ => return Err("Protocolo no válido".into()),
    };
    let mut args = Vec::new();
    if !port.is_empty() {
        let n = port
            .parse::<u16>()
            .ok()
            .filter(|n| *n > 0 && n.to_string() == port)
            .ok_or("El puerto debe estar entre 1 y 65535")?;
        args.extend([option.to_owned(), n.to_string()]);
    }
    let mut target = if ipv6 && protocol == "sftp" {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    if !user.is_empty() {
        target = format!("{user}@{target}");
    }
    args.push(target);
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_ssh_config_defaults() {
        assert_eq!(destination("ssh", "build", "", "").unwrap(), ["build"]);
        assert_eq!(
            destination("ssh", "host", "dev", "2222").unwrap(),
            ["-p", "2222", "dev@host"]
        );
        assert_eq!(
            destination("sftp", "::1", "dev", "22").unwrap(),
            ["-P", "22", "dev@[::1]"]
        );
    }
    #[test]
    fn rejects_options_and_invalid_fields() {
        for (host, user, port) in [
            ("-v", "", ""),
            ("host", "-v", ""),
            ("host", "", "65536"),
            ("host", "", "0"),
            ("host user", "", ""),
            ("host", "u@x", ""),
            ("host", "", "22 -v"),
            ("a:b", "", ""),
        ] {
            assert!(destination("ssh", host, user, port).is_err());
        }
    }
}
