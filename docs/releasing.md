# Releasing

1. Set the new `version` in `Cargo.toml` and run `cargo check`, so `Cargo.lock` follows.
2. Open **Actions > Release** on GitHub and select **Run workflow**, or push a tag with the same version, such as `v0.1.0`. This builds everything and creates a **draft** release.
3. Try the installers, then publish the draft, which also creates the tag. The steps below need its public links.

| System | Files |
|---|---|
| Windows x64 and Arm64 | `…-setup.exe`, for one user, without administrator rights |
| macOS, Apple silicon and Intel | `….dmg` and `….pkg` |
| Linux x64 and Arm64 | `….deb` and `….tar.gz` |
| Package managers | `package-manifests.tar.gz` |

## winget

`package-manifests.tar.gz` has the manifests in the layout of [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs). Test them on Windows, then open a pull request there with the `manifests` folder:

```console
> winget settings --enable LocalManifestFiles
> winget validate manifests\s\SpaceCorps\RustTaskManager\0.1.0
> winget install --manifest manifests\s\SpaceCorps\RustTaskManager\0.1.0
```

After Microsoft merges it, `winget install SpaceCorps.RustTaskManager` works everywhere. Releases must be public, because winget downloads them without an account.

The setup is not code-signed, so SmartScreen can warn people who download it in a browser.

## macOS signing

Gatekeeper blocks an app from the internet unless Apple has notarized it. That needs an [Apple Developer](https://developer.apple.com/programs/) membership, and two certificates: *Developer ID Application* and *Developer ID Installer*. With them in the keychain:

```console
$ xcrun notarytool store-credentials rtm
$ APP_IDENTITY="Developer ID Application: …" \
  INSTALLER_IDENTITY="Developer ID Installer: …" \
  NOTARY_PROFILE=rtm packaging/macos/build.sh dist
```

The release workflow does not sign yet. Until it does, a person has to allow the app under **System Settings > Privacy & Security** after the first try.

## Homebrew

`package-manifests.tar.gz` has a cask for a tap of our own, which is a repository named `homebrew-tap`. Copy the `Casks` folder into it. Then this works:

```console
$ brew install --cask spacecorps/tap/rust-task-manager
```

Homebrew 6 asks people to [trust a tap](https://docs.brew.sh/Tap-Trust) that is not its own. The official cask repository only takes apps that pass Gatekeeper.
