#!/usr/bin/env python3
"""trial.py <package.deb> <out folder> --image noble.img [--older DEB] [--docs DIR] [--models DIR] [--seconds N]

Boots a fresh copy of Ubuntu's official 24.04 cloud image, installs the package there with apt and uses it as an
ordinary person. guest.py holds the steps. The image is only read:
https://cloud-images.ubuntu.com/releases/noble/release/ubuntu-24.04-server-cloudimg-amd64.img (check SHA256SUMS).
The machine reaches the network for apt's own packages. --models holds the model folders under the names
`jsr models` gives them. Pictures and result.json go to <out>. Needs qemu with KVM, genisoimage and ssh."""
import argparse
import json
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent


def main():
    ask = argparse.ArgumentParser(usage=__doc__)
    ask.add_argument("package", type=Path)
    ask.add_argument("out", type=Path)
    ask.add_argument("--image", type=Path, required=True)
    for name in ["--older", "--docs", "--models"]:
        ask.add_argument(name, type=Path)
    ask.add_argument("--seconds", type=int, default=1100)
    a = ask.parse_args()
    out, end = a.out.resolve(), time.monotonic() + a.seconds
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="justsearch-ubuntu-") as work, (out / "machine.log").open("wb") as log:
        work = Path(work)
        bundle = work / "bundle"
        (bundle / "docs").mkdir(parents=True)
        shutil.copy(HERE / "guest.py", bundle)
        shutil.copy(a.package, bundle / "new.deb")
        if a.older:
            shutil.copy(a.older, bundle / "older.deb")
        for path in sorted(a.docs.iterdir()) if a.docs else []:
            shutil.copy(path, bundle / "docs")
        if a.models:
            shutil.copytree(a.models, bundle / "models")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "trial", "-f", work / "key"], check=True)
        (work / "meta-data").write_text("instance-id: trial\nlocal-hostname: clean\n")
        (work / "user-data").write_text("#cloud-config\n" + json.dumps(dict(
            users=[dict(name="tester", shell="/bin/bash", sudo="ALL=(ALL) NOPASSWD:ALL", ssh_authorized_keys=[(work / "key.pub").read_text().strip()])],
            package_update=False, package_upgrade=False)))
        subprocess.run(["genisoimage", "-quiet", "-J", "-r", "-V", "cidata", "-o", work / "seed.iso", work / "user-data", work / "meta-data"], check=True)
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-b", a.image.resolve(), "-F", "qcow2", work / "disk.qcow2", "20G"], check=True)
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        machine = subprocess.Popen(
            ["qemu-system-x86_64", "-machine", "q35,accel=kvm", "-cpu", "host", "-smp", "4", "-m", "4G", "-nodefaults", "-display", "none",
             "-serial", "stdio", "-run-with", "exit-with-parent=on", "-drive", f"file={work / 'disk.qcow2'},if=virtio,cache=unsafe",
             "-drive", f"file={work / 'seed.iso'},if=virtio,media=cdrom,readonly=on", "-device", "virtio-rng-pci",
             "-nic", f"user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:{port}-:22"], stdin=subprocess.DEVNULL, stdout=log, stderr=log)
        common = ["-i", work / "key", "-o", "IdentitiesOnly=yes", "-o", "StrictHostKeyChecking=no", "-o", f"UserKnownHostsFile={work / 'known'}",
                  "-o", "LogLevel=ERROR", "-o", "ConnectTimeout=4"]
        ssh = ["ssh", "-F", "/dev/null", *common, "-p", str(port), "tester@127.0.0.1"]
        scp = ["scp", "-F", "/dev/null", *common, "-P", str(port), "-q", "-r"]
        try:
            while subprocess.run([*ssh, "cloud-init status --wait >/dev/null; true"], stderr=subprocess.DEVNULL).returncode:
                if time.monotonic() > end or machine.poll() is not None:
                    sys.exit("the machine did not come up; see machine.log")
                time.sleep(1)
            subprocess.run([*scp, bundle, "tester@127.0.0.1:/home/tester/trial"], check=True)
            # A login of its own keeps the person's service manager alive, as a desktop session does.
            subprocess.run([*ssh, "sudo loginctl enable-linger tester"], check=True)
            try:
                status = subprocess.run([*ssh, "python3 -B trial/guest.py"], timeout=max(10, end - time.monotonic())).returncode
            except subprocess.TimeoutExpired:
                status = "time is up"
            subprocess.run([*scp, "tester@127.0.0.1:/home/tester/seen/.", out])
        finally:
            machine.kill()
            machine.wait()
    print(f"trial ended with {status}")
    return 0 if status == 0 else 1


sys.exit(main())
