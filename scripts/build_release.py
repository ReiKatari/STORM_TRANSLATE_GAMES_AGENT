#!/usr/bin/env python3
"""
Unified parameterized DFM build, verification, signing, and packaging pipeline
for STORM TRANSLATE GAMES AGENT (zero hardcoded machine paths, strictly silent background).

Usage:
  python scripts/build_release.py --verify-only
  python scripts/build_release.py --build-all
  python scripts/build_release.py --build-all --allow-unsigned-dev
"""
import argparse
import hashlib
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
EXPECTED_SUBJ = os.environ.get("STORM_CERT_SUBJECT", "CN=STORM TEAM, O=STORM TEAM")
EXPECTED_THUMB = os.environ.get("STORM_CERT_THUMBPRINT", "D996584B7CA0B17D2A348D321D06F1071CA46E58")
TSA_URL = os.environ.get("STORM_TSA_URL", "http://timestamp.digicert.com")
CREATE_NO_WINDOW = 0x08000000
BELOW_NORMAL = 0x00004000
FORBIDDEN_DASHES = ("\u2012", "\u2013", "\u2014", "\u2015")


def read_cargo_version() -> str:
    txt = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"\s*$', txt)
    if not m:
        raise RuntimeError("Could not read package version from Cargo.toml")
    return m.group(1)


def run_bg(cmd, cwd=None, env=None, check=True):
    merged_env = os.environ.copy()
    merged_env["PYTHONUTF8"] = "1"
    merged_env["STORM_QA_HIDDEN"] = "1"
    merged_env["STORM_QA_SILENT_BG"] = "1"
    merged_env["STORM_TEST_HEADLESS"] = "1"
    merged_env["SDL_AUDIODRIVER"] = "dummy"
    merged_env["RUSTC_WRAPPER"] = ""
    if env:
        merged_env.update(env)
    flags = (CREATE_NO_WINDOW | BELOW_NORMAL) if os.name == "nt" else 0
    return subprocess.run(
        cmd,
        cwd=str(cwd or ROOT),
        env=merged_env,
        creationflags=flags,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=check,
    )


def find_signtool() -> pathlib.Path | None:
    if os.environ.get("SIGNTOOL_EXE") and pathlib.Path(os.environ["SIGNTOOL_EXE"]).is_file():
        return pathlib.Path(os.environ["SIGNTOOL_EXE"])
    kit_root = pathlib.Path(r"C:\Program Files (x86)\Windows Kits\10\bin")
    if kit_root.is_dir():
        cands = sorted(kit_root.glob("10.*/x64/signtool.exe"), reverse=True)
        if cands:
            return cands[0]
    found = shutil.which("signtool.exe")
    return pathlib.Path(found) if found else None


def sign_binary(target: pathlib.Path, allow_unsigned: bool = False) -> None:
    if allow_unsigned:
        print(f"WARN: Skipping Authenticode signing (--allow-unsigned-dev) for {target.name}")
        return
    signtool = find_signtool()
    if not signtool:
        raise RuntimeError("signtool.exe not found! Install Windows 10/11 SDK or pass --allow-unsigned-dev.")
    # Try with RFC 3161 TSA first, fallback to offline signature if network TSA unreachable
    cmd_tsa = [
        str(signtool), "sign", "/sha1", EXPECTED_THUMB,
        "/fd", "SHA256", "/tr", TSA_URL, "/td", "SHA256",
        str(target),
    ]
    res = run_bg(cmd_tsa, check=False)
    if res.returncode != 0:
        raise RuntimeError(f"RFC 3161 TSA signing failed for {target.name} (rc={res.returncode}); release requires TSA_OK")
    print(f"SIGNED (TSA_OK): {target.name} ({EXPECTED_SUBJ})")


def sha256_of(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def verify_static_and_tests(version: str, check_artifacts: bool = False, allow_unsigned: bool = False) -> list[str]:
    errs: list[str] = []

    # 1. Version parity across Cargo.toml, Installer.csproj, Program.cs
    csproj = (ROOT / "installer" / "StormTranslateGamesAgent.Installer.csproj").read_text(encoding="utf-8")
    prog_cs = (ROOT / "installer" / "Program.cs").read_text(encoding="utf-8")
    if f"<Version>{version}</Version>" not in csproj:
        errs.append(f"Installer.csproj <Version> != {version}")
    if f'AppVersion = "{version}"' not in prog_cs:
        errs.append(f"installer/Program.cs AppVersion != {version}")
    app_manifest = (ROOT / "installer" / "app.manifest").read_text(encoding="utf-8")
    if f'version="{version}.0"' not in app_manifest:
        errs.append(f"installer/app.manifest version != {version}.0")

    # 2. Zero forbidden dashes in tracked sources/docs/scripts
    scan_paths = (
        list((ROOT / "src").glob("*.rs"))
        + list((ROOT / "ui").glob("*.js"))
        + list((ROOT / "ui").glob("*.css"))
        + list((ROOT / "ui").glob("*.html"))
        + [
            ROOT / "installer" / "Program.cs",
            ROOT / "installer" / "StormTranslateGamesAgent.Installer.csproj",
            ROOT / "installer" / "app.manifest",
            ROOT / "README.md",
            ROOT / "LICENSE",
            ROOT / "PRIVACY_POLICY.md",
            ROOT / "THIRD_PARTY_LICENSES.md",
        ]
        + list((ROOT / "scripts").glob("*.py"))
    )
    for sp in scan_paths:
        if not sp.is_file():
            continue
        content = sp.read_text(encoding="utf-8", errors="replace")
        if any(d in content for d in FORBIDDEN_DASHES):
            errs.append(f"Forbidden dash U+2012..U+2015 in {sp.relative_to(ROOT)}")

    # 3. Zero .lock().unwrap() across src/ (ignore #[cfg(test)] sections)
    for rs in sorted((ROOT / "src").glob("*.rs")):
        txt = rs.read_text(encoding="utf-8")
        prod = txt.split("#[cfg(test)]", 1)[0]
        if ".lock().unwrap()" in prod:
            errs.append(f"Unsafe .lock().unwrap() in production code: {rs.name}")

    # 4. Node JS syntax check
    if shutil.which("node"):
        for js_name in ("app.js", "i18n.js", "storm_uniform_icon_grid.js"):
            r = run_bg(["node", "--check", str(ROOT / "ui" / js_name)], check=False)
            if r.returncode != 0:
                errs.append(f"JS syntax error in ui/{js_name}")

    # 5. Cargo unit tests
    r_test = run_bg(["cargo", "test", "--locked", "-j", "4"], check=False)
    if r_test.returncode != 0:
        errs.append("cargo test --locked failed")

    # 6. Icon asset integrity (1024x1024 PNG + 9-layer ICO)
    ico_bytes = (ROOT / "assets" / "AppIcon.ico").read_bytes()
    ico_cnt = struct.unpack_from("<H", ico_bytes, 4)[0]
    if ico_cnt != 9:
        errs.append(f"assets/AppIcon.ico expected 9 layers, got {ico_cnt}")

    # 7. Optional artifact verification (Files/)
    def check_authenticode(target: pathlib.Path, label: str) -> None:
        ps = (
            "$s=Get-AuthenticodeSignature -LiteralPath $env:STORM_VERIFY_TARGET; "
            "$tsa = if ($s.TimeStamperCertificate) { 'TSA_OK' } else { 'NO_TSA' }; "
            "$subj = if ($s.SignerCertificate) { $s.SignerCertificate.Subject } else { '' }; "
            "$thumb = if ($s.SignerCertificate) { $s.SignerCertificate.Thumbprint } else { '' }; "
            "Write-Output ($s.Status.ToString() + '|' + $subj + '|' + $thumb + '|' + $tsa)"
        )
        env = os.environ.copy()
        env["STORM_VERIFY_TARGET"] = str(target)
        out = subprocess.check_output(
            ["powershell", "-NoProfile", "-Command", ps],
            text=True,
            env=env,
            creationflags=CREATE_NO_WINDOW,
        ).strip()
        print(f"AUTHENTICODE ({label}): {out}")
        if not out.startswith(f"Valid|{EXPECTED_SUBJ}|{EXPECTED_THUMB}|TSA_OK"):
            errs.append(f"{label} Authenticode/TSA mismatch: {out}")

    if check_artifacts:
        setup = ROOT / "Files" / f"STORM_TRANSLATE_GAMES_AGENT_{version}_Setup.exe"
        port = ROOT / "Files" / f"STORM_TRANSLATE_GAMES_AGENT_{version}_Portable.zip"
        for a in (setup, port):
            if not a.is_file():
                errs.append(f"Missing release artifact: {a.name}")
        if setup.is_file() and not allow_unsigned and os.name == "nt":
            check_authenticode(setup, setup.name)
        if setup.is_file():
            # Inspect embedded payload bytes directly (zero UAC elevation required)
            raw_setup = setup.read_bytes()
            if b"STORM TRANSLATE GAMES AGENT.exe" not in raw_setup:
                errs.append("Setup.exe missing embedded Payload.zip application entry")
            if not allow_unsigned and b"STORM_SERTIFICATE.cer" not in raw_setup:
                errs.append("Setup.exe missing embedded STORM_SERTIFICATE.cer resource")
        if port.is_file():
            with zipfile.ZipFile(port, "r") as zf:
                if "STORM TRANSLATE GAMES AGENT.exe" not in zf.namelist():
                    errs.append("Portable.zip missing STORM TRANSLATE GAMES AGENT.exe")
                elif not allow_unsigned and os.name == "nt":
                    with tempfile.TemporaryDirectory(prefix="stga_port_sig_") as tmpdir:
                        extracted = pathlib.Path(zf.extract("STORM TRANSLATE GAMES AGENT.exe", tmpdir))
                        check_authenticode(extracted, f"{port.name} -> STORM TRANSLATE GAMES AGENT.exe")
                if ".portable" not in zf.namelist():
                    errs.append("Portable.zip missing .portable marker")
        sums_file = ROOT / "Files" / "SHA256SUMS.txt"
        if not sums_file.is_file():
            errs.append("Missing Files/SHA256SUMS.txt")
        else:
            recorded: dict[str, str] = {}
            for line in sums_file.read_text(encoding="utf-8", errors="replace").splitlines():
                stripped = line.strip()
                if not stripped:
                    continue
                parts = stripped.split(None, 1)
                if len(parts) == 2:
                    recorded[parts[1].strip()] = parts[0].strip().lower()
            for artifact in (setup, port):
                if artifact.is_file():
                    expected_hash = sha256_of(artifact).lower()
                    actual_hash = recorded.get(artifact.name)
                    if not actual_hash:
                        errs.append(f"Files/SHA256SUMS.txt missing entry for {artifact.name}")
                    elif actual_hash != expected_hash:
                        errs.append(
                            f"Files/SHA256SUMS.txt hash mismatch for {artifact.name}: "
                            f"recorded={actual_hash} actual={expected_hash}"
                        )
    return errs


def build_all(version: str, allow_unsigned: bool = False) -> None:
    print(f"=== BUILDING STORM TRANSLATE GAMES AGENT {version} ===")
    run_bg(["cargo", "build", "--release", "--locked", "-j", "4"])
    exe_src = ROOT / "target" / "release" / "storm_translate_games_agent.exe"
    if not exe_src.is_file():
        raise RuntimeError(f"Release binary missing: {exe_src}")

    # Run --self-test on freshly built binary
    r_st = run_bg([str(exe_src), "--self-test"], check=False)
    if r_st.returncode != 0:
        raise RuntimeError(f"--self-test failed (rc={r_st.returncode})")

    files_dir = ROOT / "Files"
    files_dir.mkdir(parents=True, exist_ok=True)
    stage_dir = pathlib.Path(tempfile.mkdtemp(prefix="stga_stage_"))
    try:
        staged_exe = stage_dir / "STORM TRANSLATE GAMES AGENT.exe"
        shutil.copy2(exe_src, staged_exe)
        sign_binary(staged_exe, allow_unsigned=allow_unsigned)

        def add_det(zf: zipfile.ZipFile, arcname: str, data: bytes) -> None:
            zi = zipfile.ZipInfo(arcname, date_time=(1980, 1, 1, 0, 0, 0))
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.external_attr = 0o100644 << 16
            zf.writestr(zi, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)

        exe_bytes = staged_exe.read_bytes()
        lic_bytes = (ROOT / "LICENSE").read_bytes()
        tp_bytes = (ROOT / "THIRD_PARTY_LICENSES.md").read_bytes()

        # Pack deterministic installer/Payload.zip (includes LICENSE & THIRD_PARTY_LICENSES.md)
        payload_zip = ROOT / "installer" / "Payload.zip"
        with zipfile.ZipFile(payload_zip, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
            add_det(zf, "STORM TRANSLATE GAMES AGENT.exe", exe_bytes)
            add_det(zf, "LICENSE", lic_bytes)
            add_det(zf, "THIRD_PARTY_LICENSES.md", tp_bytes)
        print(f"PACKED: installer/Payload.zip ({payload_zip.stat().st_size:,} B)")

        # Pack deterministic Portable.zip (includes LICENSE & THIRD_PARTY_LICENSES.md)
        portable_zip = files_dir / f"STORM_TRANSLATE_GAMES_AGENT_{version}_Portable.zip"
        with zipfile.ZipFile(portable_zip, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
            add_det(zf, "STORM TRANSLATE GAMES AGENT.exe", exe_bytes)
            add_det(zf, "LICENSE", lic_bytes)
            add_det(zf, "THIRD_PARTY_LICENSES.md", tp_bytes)
            add_det(zf, ".portable", b"")
        print(f"PACKED: {portable_zip.name} ({portable_zip.stat().st_size:,} B, sha256={sha256_of(portable_zip)})")

        # Publish StormInstaller (.NET WinForms)
        pub_dir = stage_dir / "installer_pub"
        dotnet_cmd = [
            "dotnet", "publish",
            str(ROOT / "installer" / "StormTranslateGamesAgent.Installer.csproj"),
            "-c", "Release",
            "-r", "win-x64",
            "--self-contained", "false",
            "-p:PublishSingleFile=true",
            "-m:3",
            "-o", str(pub_dir),
        ]
        if allow_unsigned:
            dotnet_cmd.append("-p:AllowUnsignedDev=true")
        run_bg(dotnet_cmd)
        built_setup = pub_dir / f"STORM_TRANSLATE_GAMES_AGENT_{version}_Setup.exe"
        if not built_setup.is_file():
            raise RuntimeError(f"Installer EXE missing: {built_setup}")
        dest_setup = files_dir / built_setup.name
        shutil.copy2(built_setup, dest_setup)
        sign_binary(dest_setup, allow_unsigned=allow_unsigned)
        setup_sha = sha256_of(dest_setup)
        port_sha = sha256_of(portable_zip)
        print(f"PACKED: {dest_setup.name} ({dest_setup.stat().st_size:,} B, sha256={setup_sha})")
        sums = f"{setup_sha}  {dest_setup.name}\n{port_sha}  {portable_zip.name}\n"
        (files_dir / "SHA256SUMS.txt").write_text(sums, encoding="utf-8")
        print(f"WROTE: Files/SHA256SUMS.txt")
    finally:
        shutil.rmtree(stage_dir, ignore_errors=True)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--verify-only", action="store_true")
    ap.add_argument("--build-all", action="store_true")
    ap.add_argument("--allow-unsigned-dev", action="store_true")
    args = ap.parse_args()
    version = read_cargo_version()
    print(f"Version from Cargo.toml: {version}")
    if args.build_all:
        build_all(version, allow_unsigned=args.allow_unsigned_dev)
    errs = verify_static_and_tests(
        version,
        check_artifacts=args.build_all or (ROOT / "Files" / f"STORM_TRANSLATE_GAMES_AGENT_{version}_Setup.exe").is_file(),
        allow_unsigned=args.allow_unsigned_dev,
    )
    if errs:
        print("VERIFICATION FAILED:")
        for e in errs:
            print("  -", e)
        sys.exit(1)
    print(f"ALL DFM PIPELINE GATES PASSED FOR {version}!")


if __name__ == "__main__":
    main()
