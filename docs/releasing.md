# Releasing

Open [Actions > Release](https://github.com/SpaceCorps/RustTaskManager/actions/workflows/release.yml) and select **Run workflow**. That is all. It

1. raises the version, if the current one is already out,
2. builds every file, and installs and starts the app on each system,
3. publishes the release, so the download links in the README work at once,
4. sends it to winget, Homebrew and the Microsoft Store.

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

A channel whose secrets are missing is skipped. To send a release again, or after a secret was added, run [Actions > Packages](https://github.com/SpaceCorps/RustTaskManager/actions/workflows/packages.yml) with its tag.

## Homebrew

This repository is a Homebrew tap by itself: each release updates `Casks/rust-task-manager.rb`. It needs no setup.

```console
$ brew tap spacecorps/rusttaskmanager https://github.com/SpaceCorps/RustTaskManager
$ brew install --cask spacecorps/rusttaskmanager/rust-task-manager
```

For one command instead of two, create a public repository `SpaceCorps/homebrew-tap` with a README, and save the token below. Each release then updates that repository too:

```console
$ brew install --cask spacecorps/tap/rust-task-manager
```

## Set up once: winget

1. Create a [classic token](https://github.com/settings/tokens/new?scopes=public_repo&description=RustTaskManager%20packages) with only the scope `public_repo`. winget's tool does not take the newer kind. The pull requests to winget come from the account that owns the token.
2. Save it as the [Actions secret](https://github.com/SpaceCorps/RustTaskManager/settings/secrets/actions/new) `PACKAGES_TOKEN`.

The first pull request to [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) asks its author to accept Microsoft's contributor agreement in a comment. A moderator checks a new package by hand. After that this works:

```console
> winget install SpaceCorps.RustTaskManager
```

## Set up once: Microsoft Store

The Store signs the package itself, so this needs no certificate, and people see no warning.

1. [Open a developer account](https://storedeveloper.microsoft.com) for the company. It is free. Microsoft checks the company, which is fastest with a D-U-N-S number.
2. In [Partner Center](https://partner.microsoft.com/dashboard), create an **MSIX or PWA app** and reserve the name.
3. Copy three values from **Product management > Product identity** to [Actions variables](https://github.com/SpaceCorps/RustTaskManager/settings/variables/actions):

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

## Windows warning

The setup is not signed, so SmartScreen can warn people who download it in a browser. The Microsoft Store version has no such warning.
