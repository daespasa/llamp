"""Local SSH destinations. Leave authentication and host verification to OpenSSH."""

import ipaddress
import re
import shlex
from pathlib import Path


def ssh_args(target, port=""):
    user, sep, host = target.rpartition("@")
    if sep and not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*", user):
        raise ValueError("Usuario SSH no válido.")
    if ":" in host:
        ipaddress.IPv6Address(host)
    elif not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*", host):
        raise ValueError("Indica un alias, servidor o usuario@servidor válido.")
    if port and (not re.fullmatch("[0-9]{1,5}", port) or not 1 <= int(port) <= 65535):
        raise ValueError("El puerto debe estar entre 1 y 65535.")
    return ["/usr/bin/ssh", *(["-p", port] if port else []), "--", target]


def aliases(path=None):
    """Read literal Host names without evaluating Match exec or connecting."""
    path = path or Path.home() / ".ssh/config"
    found = {}
    try:
        lines = path.read_text(errors="replace").splitlines()
    except FileNotFoundError:
        return []
    for line in lines:
        match = re.match(r"^\s*host(?:\s*=\s*|\s+)(.*)", line, re.I)
        if not match:
            continue
        try:
            names = shlex.split(match[1], comments=True)
        except ValueError:
            continue
        for name in names:
            try:
                ssh_args(name)
            except ValueError:
                continue
            found.setdefault(name.casefold(), name)
    return list(found.values())


def device_key(device):
    return device.get("id") or "alias:" + device["target"].casefold()


def device_info(d):
    return " · ".join(
        filter(
            None,
            [
                d.get("group"),
                d.get("type"),
                d.get("subtitle"),
                " ".join(filter(None, [d.get("os"), d.get("version")])),
                d.get("specs"),
                d.get("tags"),
                d.get("created"),
                d.get("review"),
            ],
        )
    )


def device_search(d):
    return " ".join([d["name"], d["target"], d["port"], device_info(d)]).casefold()
