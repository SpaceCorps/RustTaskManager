# Centrally reviewed Windows admission: stage 1

This draft foundation is a **read-only admission workflow**, not an enabled
signer or a release. It is not called by current RTM releases. It cannot
request an OIDC token, access Azure, sign an executable, write repository
contents, or publish anything. Existing release/signing/updater workflows
remain unchanged. Do not enable a caller or signer until the appropriate
repository, deployment and identity policies receive separate approval.

## Exact prospective producer contract

The first supported product is Rust Task Manager (immutable repository ID
1512498629, owner ID 200531374). A future separate, reviewed
`.github/workflows/release-unsigned.yml` must produce an artifact called
`unsigned-windows-pe` from the exact reviewed stable tag. Build and packaging
tools are not executed in the signing job. The producer must finish before
the future explicit tag-ref `.github/workflows/release-admission.yml` caller
invokes this reusable admission workflow. Those producer/caller workflows
are not added in this stage. Main, pull requests, prereleases, other
repositories and other workflow paths are refused.

The artifact is an ordinary ZIP containing exactly five files (no extra
directory entries, archives, scripts or symbolic links):

- `manifest.json`
- `windows-x64/rust-task-manager.exe`
- `windows-x64/rtm.exe`
- `windows-arm64/rust-task-manager.exe`
- `windows-arm64/rtm.exe`

Manifest schema 1 has exactly the keys `schema`, `repository_id`,
`source_tag`, `source_commit`, `run_id`, and `files`. The latter contains
exactly four objects with `path`, integer `size`, and lower-case
`sha256`. The caller supplies the approved manifest digest and the exact
completed producer run and artifact IDs. The validator independently checks
GitHub metadata: immutable caller identity, stable tag and exact source SHA,
actual current tag and ancestry of main, producer event/workflow and success,
artifact owner/run/name/digest and expiry. It downloads only that artifact
and bounds the archive and central directory before parsing, validates exact
file set, sizes and hashes, refuses ZIP64 locator overrides and NUL filename
aliases, and checks each unsigned PE's architecture/header without running
anything. This is bounded header admission, not full PE structural validation. The manifest and all four PE
files require matching GitHub build attestation from the exact producer
workflow, tag, digest and official issuer, not a self-hosted runner.
The live tag is checked again after verification.

The job outputs a read-only admission receipt only. The temporary artifacts
are discarded. A future signing job must independently revalidate the exact
same immutable artifact/digest and must not trust a string output as
authorization. Admission is necessary but not sufficient for signing.

The validator checkout is pinned to the separate immutable source commit
added in this PR. Preserve that commit in reachable normal merge history;
do not replace the pin with main, a mutable tag, or caller source. Future
consumer calls must themselves pin the reviewed central reusable workflow
to a full immutable commit. No live call is made yet.

## Separate approval and engineering required

1. Confirm real deployment protection availability; restrict release tags
   and central workflow changes, require independent review, prevent
   self-approval/bypass, and restrict release environment to tags. The
   current workflow running on main is not a tag-ref signing caller; a
   separately reviewed producer and explicit tag-ref caller are needed.
2. Introduce a fresh isolated central signing job only after the actual
   reviewed source/manifest and protected environment are verified. Match
   the immutable repository and owner IDs and exact pinned reusable
   `job_workflow_ref` in the cloud identity policy; confirm the actual
   immutable environment subject without printing raw tokens. No new
   signing key or profile is required for this stage. Do not grant the
   signing identity to a build, provenance, publish, or installer test job.
3. Preserve existing signing order: sign RTM and CLI PE files before they
   are embedded; NSIS installer/uninstaller construction and final signing
   require a fixed, reviewed packaging recipe or explicit independent
   staged provenance. No caller-supplied scripts, arbitrary paths/wildcards,
   or executable payloads are run in a credential-bearing signing job.
   Independently verify expected timestamped Authenticode publisher and
   actual clean install/launch/uninstall. Preserve the existing separate
   updater public-key continuity and detached installer signature contract.
   Publish final exact checksums/provenance only after all required gates.
4. Inventory and migrate all actual existing callers before requesting
   separately approved retirement of broader legacy trust. No current
   release, existing signer profile or operating system trust is changed
   in this draft.

## Verification

Run the original synthetic positive/negative policy and archive tests:

    python3 -B -m unittest discover -s tools/release-admission -v

These tests never request a real token, sign, run a candidate, or contact a
network. They exercise strict caller identity, event, ref and source,
successful exact producer and artifact metadata, duplicate and malformed
manifest/ZIP rejection, path and byte budgets, and actual PE header machine
checks (including ZIP64 locator and NUL alias denial). A later signing stage
requires full PE structural validation and a normal authorized real release
candidate must demonstrate
the entire GitHub attestation path; offline fixture success is not a
claim that production admission or signing has been exercised.

Primary guidance: [Entra immutable
subjects](https://learn.microsoft.com/en-us/entra/workload-id/workload-identities-github-immutable-subjects),
[flexible FIC](https://learn.microsoft.com/en-us/entra/workload-id/workload-identities-flexible-federated-identity-credentials),
[OIDC reusable workflows](https://docs.github.com/en/actions/how-tos/secure-your-work/security-harden-deployments/oidc-with-reusable-workflows),
[environment protection](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments),
[artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations),
[secure use](https://docs.github.com/en/actions/reference/security/secure-use).
