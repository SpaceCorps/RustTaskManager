# Releasing

Open [Actions > Release](https://github.com/SpaceCorps/rust-task-manager/actions/workflows/release.yml) and select **Run workflow**. That is all. It

1. raises the version, if the current one is already out,
2. builds every file, and installs and starts the app on each system,
3. publishes the release, so the download links in the README work at once,
4. sends it to configured package managers and, if enabled, the Microsoft Store.

It also starts when a push to `main` has a new `version` in `Cargo.toml`. If the build for Windows or Linux fails, nothing is published.

The macOS files follow in the same release, because a Mac at GitHub can take an hour to get, and Apple can take days to check the first app of a new account. The build waits 15 minutes for Apple per file. After that it publishes the signed files as they are, and Macs trust them as soon as Apple is done.

If only macOS failed, open the run and select **Re-run failed jobs**.

| System | Files |
|---|---|
| Windows x64 and Arm64 | `…-setup.exe`, for one user, without administrator rights |
| macOS, Apple silicon and Intel | `….dmg` and `….pkg` |
| Linux x64 and Arm64 | `….deb` and `….tar.gz` |
| Microsoft Store | `RustTaskManager-store.msixupload` |
| winget | `winget-manifests.tar.gz` |
| Homebrew | `rust-task-manager.rb` |

A channel whose secrets are missing is skipped. To send a release again, or after a secret was added, run [Actions > Packages](https://github.com/SpaceCorps/rust-task-manager/actions/workflows/packages.yml) with its tag.

## Homebrew

This repository is a Homebrew tap by itself: each release updates `Casks/rust-task-manager.rb`. It needs no setup.

```console
$ brew tap spacecorps/rusttaskmanager https://github.com/SpaceCorps/rust-task-manager
$ brew install --cask spacecorps/rusttaskmanager/rust-task-manager
```

For one command instead of two, create a public repository `SpaceCorps/homebrew-tap` with a README, and save the token below. Each release then updates that repository too:

```console
$ brew install --cask spacecorps/tap/rust-task-manager
```

## Set up once: winget

1. Create a [classic token](https://github.com/settings/tokens/new?scopes=public_repo&description=RustTaskManager%20packages) with only the scope `public_repo`. winget's tool does not take the newer kind. The pull requests to winget come from the account that owns the token.
2. Save it as the [Actions secret](https://github.com/SpaceCorps/rust-task-manager/settings/secrets/actions/new) `PACKAGES_TOKEN`.

The first pull request to [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) asks its author to accept Microsoft's contributor agreement in a comment. A moderator checks a new package by hand. After that this works:

```console
> winget install SpaceCorps.RustTaskManager
```

## Set up once: Microsoft Store

The Store signs the package itself, so this needs no certificate, and people see no warning.

1. [Open a developer account](https://storedeveloper.microsoft.com) for the company. It is free. Microsoft checks the company, which is fastest with a D-U-N-S number.
2. In [Partner Center](https://partner.microsoft.com/dashboard), create an **MSIX or PWA app** and reserve the name **Rust Task Manager**.
3. Copy three values from **Product management > Product identity** to [Actions variables](https://github.com/SpaceCorps/rust-task-manager/settings/variables/actions):

   | Variable | Value in Partner Center |
   |---|---|
   | `STORE_IDENTITY` | Package/Identity/Name |
   | `STORE_PUBLISHER` | Package/Identity/Publisher, which starts with `CN=` |
   | `STORE_COMPANY` | Package/Properties/PublisherDisplayName |

4. Run **Release** again, because the package has to carry these names.
5. Send the first version by hand: price, category *Utilities & tools*, age rating, a description, at least one screenshot, and `RustTaskManager-store.msixupload`. Partner Center asks why the app needs `runFullTrust`: *It is a task manager. It lists, ends and changes the priority of other programs, which the app container does not allow.*

For later versions, `packages.yml` can do it. Connect Partner Center to Microsoft Entra ID, add an Entra application there with the role **Manager**, and save:

| Name | Kind | Value |
|---|---|---|
| `STORE_PRODUCT` | variable | Store ID of the app |
| `STORE_SELLER` | secret | Seller ID |
| `STORE_TENANT` | secret | Tenant ID of Entra |
| `STORE_CLIENT` | secret | Application ID |
| `STORE_CLIENT_SECRET` | secret | A client secret of the application |

[Microsoft's guide](https://learn.microsoft.com/windows/apps/publish/msstore-dev-cli/github-actions) shows where each one is.

## Set up once: no warning on macOS

macOS blocks the first start of an app that Apple has not checked, also when it comes from Homebrew. People can allow it under **System Settings > Privacy & Security**. To avoid that, join the [Apple Developer Program](https://developer.apple.com/programs/), create the certificates *Developer ID Application* and *Developer ID Installer*, export both into one `.p12` file, and save these secrets:

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATES` | The `.p12` file in base64 |
| `APPLE_CERTIFICATES_PASSWORD` | The password of the file |
| `APPLE_ID` | The email address of the Apple account |
| `APPLE_TEAM_ID` | The team ID |
| `APPLE_APP_PASSWORD` | An [app-specific password](https://support.apple.com/102654) |

The next release is then signed and notarized. Homebrew's own list of apps only takes apps like that.

## Windows updates

Use the Microsoft Store MSIX listing. Keep `STORE_SUBMISSIONS_ENABLED` unset until
Partner Center has approved the first manual submission. After approval, set it
to `true` to let the Packages job submit future versions from main. The job
checks both manifests against the configured identity, publisher, company,
architecture and tag. An MSI/EXE Store listing would require a different plan.

The release job packages the website installer first. It then rebuilds the GUI
with `--features store` for MSIX, excluding the updater. A normal Windows build
also checks package identity and disables the updater if packaged or uncertain.

Users on 0.1.1 or older need to close the app and run a newer website installer once.
The new app checks GitHub Releases daily and on demand in Settings. With no
signing key the notification links to the versioned release page. For in-app
installation, set up a dedicated Ed25519 key **before** shipping the first
updater-enabled version. Generate it in secure storage outside the checkout
with OpenSSL 3, then save the private PEM as the GitHub Actions secret
`RTM_UPDATE_PRIVATE_KEY`. Save the lowercase public key from the second
command as the Actions variable `RTM_UPDATE_PUBLIC_KEY`.

```sh
umask 077
openssl genpkey -algorithm ED25519 -out update-private.pem
openssl pkey -in update-private.pem -pubout -outform DER | tail -c 32 | od -An -tx1 -v | tr -d ' \n'
```

Back up the key securely. Each installed app trusts its embedded public key.
Rotate by shipping a build containing the new public key signed by the old
key before switching signers. The standard job rejects a mismatched pair, so
plan that transition separately. Never replace a published tag or its assets.

The signing step binds the tag, architecture-specific filename and SHA-256
of each installer to its detached signature. Missing or invalid signatures
block installation. This protects the update path. Windows Authenticode
signing for initial downloads is separate and should run before this step.
Use `cargo test --locked -p rtm-gui check_live_release -- --ignored` on
unpackaged Windows to smoke-test the live feed without installing anything.

## Free Mac App Store edition

Keep the existing DMG and PKG for direct downloads. The sandboxed edition
contains just the GUI. It opens on Performance, observes the data macOS makes
available, and disables process actions, command line collection and Ports.
The Mac App Store handles all updates. No network entitlement is requested.

1. On a Mac with Xcode, run `bash packaging/macos/store.sh dist-mas 1`.
   Open the resulting ad hoc app. Verify CPU, memory, history, process
   visibility, missing data and read-only behavior on Intel and Apple silicon.
   Check the sandbox in Activity Monitor. Do not promise unavailable readings.
2. In Apple Developer, register the explicit macOS bundle ID
   `com.spacecorpstechnology.rust-task-manager`. In App Store Connect create
   **Rust Task Manager** for macOS in Utilities. Choose **Free (0)** under
   Pricing and Availability, with manual release. Verify all regions are free.
3. Install Mac App Store distribution application and installer certificates
   with their private keys in the Mac keychain. Export `MAS_APPLICATION` and
   `MAS_INSTALLER` with these identity names and `MAS_PROFILE` with the
   matching Mac App Store provisioning profile path. Developer ID credentials
   for the website cannot sign this submission.
4. Run `bash packaging/macos/store.sh dist-mas 2` with a fresh build number
   for each upload. Use Transporter to validate and deliver only the signed
   Store package to App Store Connect. Test the processed build via TestFlight.
   Add real screenshots, support and privacy URLs, privacy answers, age rating
   and review notes before submitting. Packaging and CI never upload to Apple.

Use **CPU, memory and recent history** as the subtitle. Describe the app as
a local, read-only system monitor. In review notes explain that the sandbox
limits which processes can be observed, and no administrator access is needed.

## Windows warning

The release signs `rust-task-manager.exe`, `rtm.exe`, the setup and the uninstaller with [Azure Artifact Signing](https://learn.microsoft.com/azure/artifact-signing/), as SpaceCorps Technology AB. The Microsoft Store signs its own package. SmartScreen can still warn about a new file until enough people have downloaded it.

### Signing in any SpaceCorps repository

There is nothing to set up per repository: no secrets and no variables. Add this to a Windows job that runs for `main` or a `v*` tag:

```yaml
    permissions:
      contents: read
      id-token: write
    steps:
      # ...build...
      - uses: SpaceCorps/rust-task-manager/.github/actions/sign-windows@main
        with:
          files: |
            dist/*.exe
```

The action also sets `SIGN_SCRIPT`, so a later step can sign more files: `& $env:SIGN_SCRIPT file.msi`.

### What allows this

The Entra app `github-codesign` has the role **Artifact Signing Certificate Profile Signer** on the `spacecorps-public` certificate profile. Its two [flexible federated credentials](https://learn.microsoft.com/entra/workload-id/workload-identities-flexible-federated-identity-credentials) accept `main` and `v*` tags of any repository owned by the SpaceCorps organization (ID 200531374). So whoever can push to such a branch or tag can sign as SpaceCorps Technology AB. To stop all signing from GitHub, delete that app.
