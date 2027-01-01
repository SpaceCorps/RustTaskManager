"""Read-only admission of a prospective unsigned RTM PE release candidate.

No Azure access, OIDC request, executable launch, signing, or publication.
Run only the immutable centrally reviewed copy, never caller checkout code.
"""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import re
import stat
import struct
import subprocess
import tempfile
import threading
import zipfile

REPO = "SpaceCorps/rust-task-manager"
REPO_ID = 1512498629
OWNER_ID = 200531374
PRODUCER = ".github/workflows/release-unsigned.yml"
CALLER = ".github/workflows/release-admission.yml"
ARTIFACT = "unsigned-windows-pe"
MAX_MANIFEST = 64 * 1024
MAX_PE = 64 * 1024 * 1024
MAX_TOTAL = 128 * 1024 * 1024
MAX_ARCHIVE = MAX_TOTAL + MAX_MANIFEST + 1024 * 1024
FILES = {
    "windows-x64/rust-task-manager.exe": 0x8664,
    "windows-x64/rtm.exe": 0x8664,
    "windows-arm64/rust-task-manager.exe": 0xAA64,
    "windows-arm64/rtm.exe": 0xAA64,
}

class Refused(ValueError):
    """Only intended policy rejections; no raw request or credentials."""

def require(condition, label):
    if not condition:
        raise Refused(label)

def is_id(value):
    return type(value) is int and 0 < value < 2**63

def positive_id(value):
    require(isinstance(value, str) and re.fullmatch(r"[1-9][0-9]{0,18}", value), "invalid numeric ID")
    number = int(value)
    require(is_id(number), "out-of-range numeric ID")
    return number

def commit(value):
    require(isinstance(value, str) and re.fullmatch(r"[0-9a-f]{40}", value), "invalid exact source commit")
    return value

def sha256(value):
    require(isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value), "invalid SHA-256")
    return value

def stable_tag(ref):
    require(isinstance(ref, str) and re.fullmatch(
        r"refs/tags/v(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})", ref
    ), "not exact stable release tag")
    return ref.removeprefix("refs/tags/")

def unique_json(raw):
    def pairs(items):
        result = {}
        for key, value in items:
            require(key not in result, "duplicate JSON key")
            result[key] = value
        return result
    try:
        return json.loads(raw, object_pairs_hook=pairs,
                          parse_constant=lambda _: (_ for _ in ()).throw(Refused("invalid JSON constant")))
    except (UnicodeError, json.JSONDecodeError, RecursionError):
        raise Refused("invalid JSON") from None

def exact_keys(obj, keys, label):
    require(isinstance(obj, dict) and set(obj) == set(keys), label)

def context(env):
    require(env.get("CALLER_REPO") == REPO
            and positive_id(env.get("CALLER_REPO_ID", "")) == REPO_ID
            and positive_id(env.get("CALLER_OWNER_ID", "")) == OWNER_ID,
            "caller repository identity mismatch")
    ref = env.get("CALLER_REF", "")
    tag = stable_tag(ref)
    source = commit(env.get("CALLER_SHA", ""))
    require(env.get("CALLER_EVENT") == "workflow_dispatch"
            and env.get("CALLER_WORKFLOW") == f"{REPO}/{CALLER}@{ref}",
            "caller workflow/ref/event mismatch")
    return tag, source, positive_id(env.get("BUILD_RUN_ID", "")), positive_id(env.get("ARTIFACT_ID", "")), sha256(env.get("MANIFEST_SHA256", ""))

def run_metadata(run, tag, source, run_id):
    require(run.get("id") == run_id and run.get("path") == PRODUCER
            and run.get("event") in ("push", "workflow_dispatch")
            and run.get("head_branch") == tag and run.get("head_sha") == source
            and run.get("status") == "completed" and run.get("conclusion") == "success"
            and run.get("repository", {}).get("id") == REPO_ID
            and run.get("head_repository", {}).get("id") == REPO_ID,
            "unsigned producer run not exact completed trusted source")

def artifact_metadata(artifact, artifact_id, run_id, source):
    size = artifact.get("size_in_bytes")
    require(artifact.get("id") == artifact_id and artifact.get("name") == ARTIFACT
            and artifact.get("expired") is False
            and type(size) is int and 0 < size <= MAX_ARCHIVE
            and artifact.get("workflow_run", {}).get("id") == run_id
            and artifact.get("workflow_run", {}).get("head_sha") == source,
            "artifact identity, size or run mismatch")
    digest = artifact.get("digest")
    require(isinstance(digest, str) and digest.startswith("sha256:"), "artifact digest unavailable")
    return size, sha256(digest.removeprefix("sha256:"))

def manifest(raw, expected_digest, tag, source, run_id):
    require(0 < len(raw) <= MAX_MANIFEST and hashlib.sha256(raw).hexdigest() == expected_digest,
            "manifest length or digest mismatch")
    data = unique_json(raw)
    exact_keys(data, ("schema", "repository_id", "source_tag", "source_commit", "run_id", "files"), "manifest schema mismatch")
    require(type(data["schema"]) is int and data["schema"] == 1
            and type(data["repository_id"]) is int and data["repository_id"] == REPO_ID
            and data["source_tag"] == tag and data["source_commit"] == source
            and type(data["run_id"]) is int and data["run_id"] == run_id,
            "manifest source/run identity mismatch")
    require(isinstance(data["files"], list) and len(data["files"]) == len(FILES), "manifest PE set mismatch")
    entries = {}
    total = 0
    for item in data["files"]:
        exact_keys(item, ("path", "size", "sha256"), "manifest file keys mismatch")
        path, size = item["path"], item["size"]
        require(isinstance(path, str) and path in FILES and path not in entries, "unexpected or duplicate PE path")
        require(type(size) is int and 0 < size <= MAX_PE, "PE size limit")
        total += size
        require(total <= MAX_TOTAL, "combined PE byte limit")
        entries[path] = (size, sha256(item["sha256"]))
    require(set(entries) == set(FILES), "manifest expected PE set mismatch")
    return entries

def verify_pe(path, machine):
    with path.open("rb") as f:
        dos = f.read(64)
        require(len(dos) == 64 and dos[:2] == b"MZ", "not a PE")
        offset = struct.unpack_from("<I", dos, 60)[0]
        require(64 <= offset <= min(path.stat().st_size - 26, 1024 * 1024), "PE offset invalid")
        f.seek(offset)
        pe = f.read(26)
        require(len(pe) == 26 and pe[:4] == b"PE\0\0", "PE signature invalid")
        actual, sections = struct.unpack_from("<HH", pe, 4)
        optional_size, flags, magic = struct.unpack_from("<HHH", pe, 20)
        require(actual == machine and 1 <= sections <= 96 and 152 <= optional_size <= 4096
                and offset + 24 + optional_size <= path.stat().st_size
                and flags & 2 and not flags & 0x2000 and magic == 0x20B,
                "expected architecture/executable PE required")
        # Require the admitted binaries to be unsigned inputs. The PE32+
        # security-directory entry describes a certificate table by file
        # offset; existing nonzero offset or length is not our unsigned stage.
        f.seek(offset + 24)
        optional = f.read(optional_size)
        directories = struct.unpack_from("<I", optional, 108)[0]
        certificate = struct.unpack_from("<II", optional, 112 + 4 * 8)
        require(directories >= 5 and certificate == (0, 0), "unsigned PE required")

def hash_file(path):
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()

def zip_preflight(archive):
    # Reject ZIP64/multi-disk/massive central directories before zipfile
    # allocates a member list. Exactly five ordinary members are expected.
    size = archive.stat().st_size
    require(22 <= size <= MAX_ARCHIVE, "archive byte limit")
    with archive.open("rb") as f:
        start = max(0, size - 65557)
        f.seek(start)
        tail = f.read()
    at = tail.rfind(b"PK\x05\x06")
    require(at >= 0 and at + 22 <= len(tail), "missing ordinary ZIP directory")
    # Python's ZIP reader probes for a ZIP64 locator exactly 20 bytes
    # before the classic EOCD, even when classic fields are not sentinels.
    # Refuse that independent override before ZipFile allocates metadata.
    eocd = start + at
    if eocd >= 20:
        with archive.open("rb") as f:
            f.seek(eocd - 20)
            require(f.read(4) != b"PK\x06\x07", "ZIP64 locator is unsupported")
    disk, cd_disk, count_disk, count, cd_size, cd_offset, comment = struct.unpack_from("<HHHHIIH", tail, at + 4)
    require(disk == cd_disk == 0 and count_disk == count == len(FILES) + 1
            and 0 < cd_size <= 65536 and cd_offset + cd_size == start + at
            and comment <= 4096 and at + 22 + comment == len(tail),
            "unsupported or oversized ZIP directory")

def extract_candidate(archive, target, expected_digest, tag, source, run_id):
    try:
        zip_preflight(archive)
        with zipfile.ZipFile(archive) as z:
            infos = z.infolist()
            names = [i.filename for i in infos]
            require(len(names) == len(FILES) + 1 and set(names) == {"manifest.json", *FILES},
                    "unexpected, missing or duplicate archive entries")
            for info in infos:
                mode = info.external_attr >> 16
                require(info.orig_filename == info.filename
                        and not info.is_dir() and not info.flag_bits & 1
                        and (stat.S_IFMT(mode) in (0, stat.S_IFREG))
                        and info.compress_type in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED),
                        "unsupported archive entry type")
            info = z.getinfo("manifest.json")
            require(0 < info.file_size <= MAX_MANIFEST, "manifest archive size limit")
            raw = z.read(info)
            entries = manifest(raw, expected_digest, tag, source, run_id)
            (target / "manifest.json").write_bytes(raw)
            for name, (size, digest) in entries.items():
                info = z.getinfo(name)
                require(info.file_size == size, "archive PE declared size mismatch")
                dest = target / name
                dest.parent.mkdir(parents=True, exist_ok=True)
                actual = hashlib.sha256()
                remaining = size
                with z.open(info) as inp, dest.open("xb") as out:
                    while remaining:
                        chunk = inp.read(min(remaining, 65536))
                        require(bool(chunk), "truncated archive PE")
                        remaining -= len(chunk)
                        actual.update(chunk)
                        out.write(chunk)
                    require(not inp.read(1), "oversized archive PE")
                require(actual.hexdigest() == digest, "PE SHA-256 mismatch")
                verify_pe(dest, FILES[name])
    except (OSError, zipfile.BadZipFile, RuntimeError, NotImplementedError):
        raise Refused("invalid archive or output") from None
    return entries

def github_json(endpoint):
    ret = subprocess.run(["gh", "api", endpoint], capture_output=True, timeout=45, check=True)
    require(len(ret.stdout) <= 2 * 1024 * 1024, "unexpected API metadata size")
    return unique_json(ret.stdout)

def fetch_archive(artifact_id, out, length, digest):
    endpoint = f"repos/{REPO}/actions/artifacts/{artifact_id}/zip"
    p = subprocess.Popen(["gh", "api", endpoint], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    timer = threading.Timer(120, p.kill)
    timer.start()
    try:
        seen = 0
        with out.open("xb") as f:
            while True:
                chunk = p.stdout.read(65536)
                if not chunk:
                    break
                seen += len(chunk)
                require(seen <= length and seen <= MAX_ARCHIVE, "archive download byte limit")
                f.write(chunk)
        require(p.wait(timeout=10) == 0 and seen == length and hash_file(out) == digest,
                "artifact download length/digest mismatch")
    finally:
        timer.cancel()
        if p.poll() is None:
            p.kill()
            p.wait(timeout=10)
        p.stdout.close()

def verify_attestation(file, tag, source):
    subprocess.run(["gh", "attestation", "verify", str(file), "-R", REPO,
                    "--signer-workflow", f"{REPO}/{PRODUCER}",
                    "--cert-identity", f"https://github.com/{REPO}/{PRODUCER}@refs/tags/{tag}",
                    "--cert-oidc-issuer", "https://token.actions.githubusercontent.com",
                    "--source-ref", f"refs/tags/{tag}", "--source-digest", source,
                    "--deny-self-hosted-runners"], check=True, timeout=90,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

def main():
    try:
        tag, source, run_id, artifact_id, manifest_digest = context(os.environ)
        require(github_json(f"repos/{REPO}/commits/{tag}").get("sha") == source, "live tag moved")
        require(github_json(f"repos/{REPO}/compare/{source}...main").get("status") in ("ahead", "identical"),
                "release source is not on reviewed main history")
        run_metadata(github_json(f"repos/{REPO}/actions/runs/{run_id}"), tag, source, run_id)
        size, digest = artifact_metadata(github_json(f"repos/{REPO}/actions/artifacts/{artifact_id}"), artifact_id, run_id, source)
        with tempfile.TemporaryDirectory(prefix="rtm-admission-") as work:
            root = Path(work)
            archive = root / "candidate.zip"
            fetch_archive(artifact_id, archive, size, digest)
            target = root / "verified"
            target.mkdir()
            entries = extract_candidate(archive, target, manifest_digest, tag, source, run_id)
            for file in ("manifest.json", *entries):
                verify_attestation(target / file, tag, source)
            require(github_json(f"repos/{REPO}/commits/{tag}").get("sha") == source, "live tag moved during admission")
        print(f"READ-ONLY ADMISSION PASS: {tag} {source}; four PE files + manifest attested; NO signing or publication")
    except (Refused, subprocess.SubprocessError, OSError):
        raise SystemExit("Admission refused: provenance, policy, source, or artifact validation failed") from None

if __name__ == "__main__":
    main()
