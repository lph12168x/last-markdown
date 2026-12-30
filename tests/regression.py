"""Run native regression suites. Offline by default, with optional real SSH and GUI fixtures."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", action="store_true", help="Launch eframe against generated samples")
    parser.add_argument("--ssh", metavar="USER@HOST", help="Explicitly enable key-based SSH tests on port 22")
    parser.add_argument("--scratch", help="Existing, writable absolute test directory on that server")
    parser.add_argument("--pcie", metavar="FILE", help="Read-only remote reference manual (requires --ssh)")
    parser.add_argument("--exe", type=Path, help="Use this prebuilt executable only for desktop probes")
    parser.add_argument("--keep", action="store_true", help="Keep JSON, screenshots and fixture files locally")
    args = parser.parse_args()
    if args.ssh and not re.fullmatch(r"[a-zA-Z0-9_.][\w.-]*@[A-Za-z0-9][A-Za-z0-9_.:-]*",args.ssh):
        parser.error("expected user@host")
    if bool(args.ssh) != bool(args.scratch):
        parser.error("--ssh and --scratch must be specified together")
    if args.scratch and (not args.scratch.startswith("/") or not args.scratch.strip("/")):
        parser.error("--scratch must be an absolute, dedicated subdirectory")
    if args.pcie and (not args.ssh or not args.pcie.startswith("/") or not args.pcie.endswith(".md")):
        parser.error("--pcie requires --ssh and an absolute remote .md path")
    if args.exe and (not args.exe.is_file() or not (args.desktop or args.pcie)):
        parser.error("--exe requires a valid file and a desktop suite")
    env = os.environ.copy()
    for key in list(env):
        if key.startswith("LAST_MD_TEST_") or key in ("LAST_MD_ASK","LAST_MD_PASSPHRASE"):
            del env[key]
    env["CARGO_TERM_COLOR"]="never"
    if os.name=="nt":
        # Large dependency graphs can exhaust the Windows compiler worker stack.
        env.setdefault("RUST_MIN_STACK","16777216")
        env.setdefault("CARGO_BUILD_JOBS","3")
    # The local Windows build copy can carry an isolated rustup installation.
    toolchain = ROOT / ".toolchain"
    if os.name == "nt" and (toolchain / "cargo/bin/cargo.exe").is_file():
        env["CARGO_HOME"] = str(toolchain / "cargo")
        env["RUSTUP_HOME"] = str(toolchain / "rustup")
        env["PATH"] = os.pathsep.join([str(toolchain / "cargo/bin"), str(toolchain / "mingw64/bin"), env["PATH"]])
    cargo=shutil.which("cargo",path=env.get("PATH"))
    if not cargo:
        parser.error("Rust toolchain not found")
    if args.ssh:
        env["LAST_MD_TEST_SSH"]=args.ssh
        env["LAST_MD_TEST_DIR"]=args.scratch
    if args.pcie:
        env["LAST_MD_TEST_MANUAL"]=args.pcie
    if args.exe:
        env["LAST_MD_TEST_EXE"]=str(args.exe.resolve())
    base = ROOT/"target/regression"
    base.mkdir(parents=True,exist_ok=True)
    out = Path(tempfile.mkdtemp(dir=base,prefix="run-"))
    print(f"Regression log: {out/'run.log'}",flush=True)
    if args.keep:
        env["LAST_MD_TEST_ARTIFACTS"]=str(out)
    desktop=[]
    if (args.desktop or args.pcie) and sys.platform.startswith("linux") and not env.get("DISPLAY") and not env.get("WAYLAND_DISPLAY"):
        if not shutil.which("xvfb-run"):
            parser.error("headless desktop tests require xvfb-run and xauth")
        desktop=["xvfb-run","-a","-s","-screen 0 1600x1000x24"]
    with (out/"run.log").open("w",encoding="utf-8") as log:
        def run(command):
            print("+",*command,flush=True)
            print("+",*command,file=log,flush=True)
            result=subprocess.run(command,cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
            output=result.stdout.decode("utf-8","replace")
            print(output,file=log,flush=True)
            lines=output.splitlines()
            for line in lines:
                if line.startswith(("test result:", "pcie-", "artifacts:")):
                    print(line,flush=True)
            if result.returncode:
                print("\n".join(lines[-55:]),file=sys.stderr)
                raise SystemExit(result.returncode)
            return sum(int(s) for s in re.findall(r"test result: ok\. (\d+) passed",output))
        def suite(name,command):
            count=run(command)
            offline_minimum = 150 if sys.platform.startswith("linux") else 148
            minimum={"offline":offline_minimum, "SSH":4, "SFTP":1, "desktop":6, "PCIe":1}[name]
            if count < minimum:
                raise SystemExit(f"Incomplete {name} suite: ran {count}, expected at least {minimum}")
            return count
        run([cargo,"fmt","--check"])
        run([cargo,"clippy","--locked","--all-targets","--","-D","warnings"])
        test=[cargo,"test","--locked","--release"]
        total=suite("offline",test+["--no-fail-fast"])
        opts=["--","--ignored","--test-threads=1","--nocapture"]
        if args.ssh:
            total+=suite("SSH",test+["--lib","--bins","ssh_"]+opts)
            total+=suite("SFTP",test+["--test","sftp_workflows"]+opts)
        if args.desktop:
            total+=suite("desktop",desktop+test+["--test","desktop","desktop_"]+opts)
        if args.pcie:
            # Check against the previously reviewed outline without distributing the manual.
            with tempfile.TemporaryDirectory(dir=out) as staging:
                location=out if args.keep else Path(staging)
                env["LAST_MD_TEST_ARTIFACTS"]=str(location)
                total+=suite("PCIe",desktop+test+["--test","desktop","pcie_reference_manual_over_ssh"]+opts)
                tocs=list(location.glob("last-md-*/pcie-*.json.toc"))
                expected="0d0b9675c4baf1951c9bc772ebaebda2ed7fd2a93b7afd58f89f7fbe3a1d58a1"
                if len(tocs)!=4 or any(hashlib.sha256(t.read_bytes()).hexdigest()!=expected for t in tocs):
                    raise SystemExit("PCIe outline changed. Review the manual revision and the 535 headings.")
                print("PCIe outline matches reviewed baseline in all four runs.",file=log)
        summary=f"PASS: {total} tests. desktop={args.desktop}, SSH={bool(args.ssh)}, PCIe={bool(args.pcie)}"
        print(summary)
        print(summary,file=log)

if __name__=="__main__":
    main()
