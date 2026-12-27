"""Smoke-test a locally built, packaged hmux Windows candidate in isolation."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import uuid
import zipfile

from scripts import package_windows_conpty as package


def require(ok: bool, message: str) -> None:
    if not ok:
        raise RuntimeError(message)


def check_profile_paths(raw: bytes, profile: str, username: str) -> None:
    # A bare account name such as "user" also occurs in USERPROFILE, and
    # "win" in Windows. Match actual profile paths in both path syntaxes.
    lower = raw.lower()
    for separator in ("\\", "/"):
        home = profile.replace("/", separator).replace("\\", separator).rstrip(separator)
        paths = [home] if home else []
        if username:
            paths.append(separator.join(["", "Users", username, ""]))
        for path in paths:
            for encoding in ("utf-8", "utf-16le"):
                require(path.encode(encoding).lower() not in lower, f"embedded profile path ({encoding})")


def check_archive(archive: Path, executable: Path, temp: Path) -> Path:
    metadata = package.load_metadata(package.DEFAULT_METADATA)
    expected = package.expected_stage_files(metadata, "x86_64")
    app = temp / "便携版"
    with zipfile.ZipFile(archive) as z:
        names = z.namelist()
        require(len(set(names)) == len(names) and set(names) == expected, "unexpected ZIP contents")
        require(z.testzip() is None, "ZIP CRC mismatch")
        z.extractall(app)

    package.validate_stage(package.DEFAULT_METADATA, "x86_64", app)
    exe = app / "herdr.exe"
    require(package.sha256_file(exe) == package.sha256_file(executable), "wrong executable in ZIP")
    check_profile_paths(exe.read_bytes(), os.environ.get("USERPROFILE", ""), os.environ.get("USERNAME", ""))
    second = temp / "second.zip"
    package.archive_bundle(package.DEFAULT_METADATA, "x86_64", app, second)
    require(package.sha256_file(second) == package.sha256_file(archive), "repacked ZIP differs")
    return exe


def check_candidate(exe: Path, temp: Path, version: str, rounds: int) -> None:
    project = temp / "unrelated project"
    project.mkdir()
    env = {
        key: os.environ[key] for key in ("SYSTEMROOT", "PATH", "PATHEXT", "COMSPEC", "WINDIR")
        if key in os.environ
    }
    env.update(
        TEMP=str(temp), TMP=str(temp), USERPROFILE=str(temp / "user"),
        HOME=str(temp / "user"), APPDATA=str(temp / "roaming"), LOCALAPPDATA=str(temp / "local"),
        HERDR_LANGUAGE="en",
    )
    session = ["--session", "hmux-check-" + uuid.uuid4().hex[:12]]

    def cli(*args: str, status: int = 0, **overrides: str) -> str:
        result = subprocess.run(
            [str(exe), *args], stdin=subprocess.DEVNULL, capture_output=True,
            cwd=project, env={**env, **overrides}, timeout=30,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        output = (result.stdout + result.stderr).decode("utf-8", errors="replace")
        require(result.returncode == status, f"{args}: exit {result.returncode}, {output[:240]}")
        return output

    (exe.parent / "herdr.portable").touch()
    config = exe.parent / "data" / "config" / "herdr" / "config.toml"
    require(version in cli("--version").split(), "wrong release version")
    require(str(config) in cli("--help", XDG_CONFIG_HOME="", XDG_STATE_HOME=""), "wrong portable path")
    require("HERDR_DISABLE_GUI" in cli("--gui", status=1, HERDR_DISABLE_GUI="1"), "GUI flag")
    cli("--gui", "--tui", status=2)
    require("herdr-api-bridge-v1" in cli("remote-api-bridge", "--check"), "unexpected bridge")
    for lang, expected in (("en", "self-update is disabled"), ("zh", "Windows 便携版已禁用自动更新")):
        require(expected in cli("update", status=1, HERDR_LANGUAGE=lang), "portable update gate")

    config.parent.mkdir(parents=True, exist_ok=True)
    damaged = b"\xef\xbb\xbf[keys]\nprefix = \n"
    config.write_bytes(damaged)
    cli("config", "reset-keys", status=1)
    require(config.read_bytes() == damaged, "damaged config changed")
    config.write_text('[keys]\nprefix = "ctrl+b"\n[ui]\nmode = "gui"\n', encoding="utf-8")
    # Reproduce two resets within one second without relying on the test
    # machine's precise process startup latency.
    start = int(time.time())
    occupied = {config.with_name(f"{config.name}.bak-keybind-v2-{start + i}") for i in range(30)}
    for old in occupied:
        old.write_bytes(b"earlier backup")
    original = config.read_bytes()
    cli("config", "reset-keys")
    require(all(p.read_bytes() == b"earlier backup" for p in occupied), "existing backup overwritten")
    created = set(config.parent.glob(f"{config.name}.bak-keybind-v2-*")) - occupied
    require(len(created) == 1 and created.pop().read_bytes() == original, "missing or incorrect backup")
    after = config.read_text(encoding="utf-8")
    require("[keys]" not in after and 'mode = "gui"' in after, "unsafe key reset")
    require(not any(project.iterdir()), "portable client wrote to the launch directory")

    settings = "onboarding = false\n[update]\nversion_check = false\nmanifest_check = false\n"
    config.write_text(settings, encoding="utf-8")
    with subprocess.Popen(
        [str(exe), *session, "server"], cwd=project, env=env,
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        creationflags=subprocess.CREATE_NO_WINDOW,
    ) as server:
        try:
            deadline = time.monotonic() + 30
            while True:
                require(server.poll() is None, "isolated server exited during startup")
                try:
                    json.loads(cli(*session, "api", "snapshot"))
                    break
                except (RuntimeError, ValueError):
                    if time.monotonic() >= deadline:
                        raise
                    time.sleep(0.15)
            for index in range(rounds):
                mode = "gui" if index % 2 else "tui"
                config.write_text(settings + f'[ui]\nmode = "{mode}"\n', encoding="utf-8")
                cli(*session, "server", "reload-config")
                json.loads(cli(*session, "api", "snapshot"))
            cli(*session, "server", "stop")
            require(server.wait(timeout=20) == 0, "server did not exit cleanly")
        finally:
            if server.poll() is None:
                server.terminate()
                server.wait(timeout=10)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--exe", required=True, type=Path, help="Trusted local release binary")
    parser.add_argument("--version", required=True)
    parser.add_argument("--rounds", default=32, type=int)
    args = parser.parse_args()
    if os.name != "nt" or args.rounds < 1:
        parser.error("requires Windows and a positive round count")
    with tempfile.TemporaryDirectory(prefix="hmux-candidate-") as td:
        temp = Path(td)
        exe = check_archive(args.archive, args.exe, temp)
        check_candidate(exe, temp, args.version, args.rounds)
    print(f"Windows package verified, {args.rounds} reloads and reconnects")
    print(f"{package.sha256_file(args.archive)}  {args.archive.name}")


if __name__ == "__main__":
    main()
