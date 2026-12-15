# Releasing Lamplighter

Releases are built by GitHub Actions, not on your own computer. Pushing a version tag builds Lamplighter for Mac and Windows and puts it on a draft release. Publishing the draft is what makes installed copies offer the update.

## How updates reach people

- About 15 seconds after Lamplighter starts, and every six hours after that, it reads `latest.json` from the newest published GitHub release. Drafts and pre-releases are never offered.
- When there's a newer version, a notice appears at the bottom of the window once for that version, with **Details**. **Settings → About** shows the version, its date and notes, and **Install and restart**. Nothing is installed until you click that. **Check now** asks again straight away.
- The update is downloaded over HTTPS and installed only if its signature matches the public key built into Lamplighter, and the version inside the signature is the one announced, so an older release can't be passed off as a newer one.
- **Mac:** the new version replaces the app where it is, and Lamplighter restarts. If your account can't change that folder (a standard account with Lamplighter in Applications), macOS asks for an administrator's password.
- **Windows:** the installer runs with only a progress bar, closes Lamplighter and opens the new version.
- **Only published builds update.** The release workflow sets `LAMPLIGHTER_PUBLISHED=1` when it compiles Lamplighter, and that's what turns updates on. Nothing else sets it, so your own build (`npm run build`, `npm run build:full` or `npm run dev`) never updates itself and is never replaced by a published one. Settings says so. To try **Check now** in development, run `LAMPLIGHTER_PUBLISHED=1 npm run dev`; development builds still don't check by themselves.

## Once: the signing key

Updates are signed with a key pair made by `npx tauri signer generate -w ~/.tauri/lamplighter.key`. The public half (`lamplighter.key.pub`) is in `src-tauri/tauri.conf.json`. The private half, `~/.tauri/lamplighter.key`, goes to GitHub as a repository secret:

```bash
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/lamplighter.key
```

If you gave the key a password when you made it, add that too. It asks for the password:

```bash
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
```

Without a password, skip the second secret. The workflow then passes an empty password, which is what a key without one needs.

**Back up the private key, and its password if it has one**, for example in your password manager, and never commit them. Installed copies only accept updates signed with this key. If it's lost, every copy out there is stuck on its version, and people have to download a build with a new key by hand.

A local `npm run build` doesn't make update files, so it doesn't need the key. The workflow turns them on with `--config src-tauri/tauri.release.conf.json`.

## Once: Mac code signing

With an Apple Developer ID, the workflow signs and notarises the Mac app, so macOS opens it without **Open Anyway**. Without these secrets it's ad-hoc signed, as before. You don't need the App Store, and the Account Holder of the Apple Developer team has to make the certificate.

1. In a folder that isn't synced (not OneDrive or iCloud Desktop), make a private key and a certificate request. It asks for a passphrase for the key:

   ```bash
   openssl req -new -newkey rsa:2048 -keyout developer-id.key -out developer-id.csr -subj "/CN=Your Name/C=CA"
   ```

2. At [developer.apple.com](https://developer.apple.com/account/resources/certificates/add), add a **Developer ID Application** certificate (G2 Sub-CA), upload `developer-id.csr`, and download the `.cer`. Then turn it into PEM:

   ```bash
   openssl x509 -inform DER -in developerID_application.cer -out developer-id.pem
   ```

3. At [account.apple.com](https://account.apple.com), under **Sign-In and Security → App-Specific Passwords**, make one for notarisation.
4. Add the secrets. The last three ask for the key's passphrase, your Apple Account's email address and the app-specific password:

   ```bash
   gh secret set APPLE_DEVELOPER_ID_CERT < developer-id.pem
   gh secret set APPLE_DEVELOPER_ID_KEY < developer-id.key
   gh secret set APPLE_DEVELOPER_ID_KEY_PASSWORD
   gh secret set APPLE_ID
   gh secret set APPLE_PASSWORD
   ```

5. Back up `developer-id.key` and its passphrase in your password manager, then delete the folder.

There's no `.p12`: macOS only imports one that uses 3DES and SHA-1. So the workflow decrypts the key on the runner and imports the key and certificate into a keychain it makes for the run and deletes afterwards. It finds the signing identity and Team ID from the certificate, and adds Apple's Developer ID G2 intermediate from `.github/certs/`. After the build, it checks that the app is signed with the Developer ID, notarised and stapled, and fails if not.

The certificate's expiry date is on developer.apple.com. Before then, make a new one the same way and replace the first three secrets.

## Each release

1. Set the new version, for example 0.2.0, in `package.json` and `package-lock.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`:

   ```bash
   npm version 0.2.0 --no-git-tag-version
   ```

   Then edit the other two by hand, and run `cargo check --manifest-path src-tauri/Cargo.toml` to update `Cargo.lock`.
2. Move the changelog's **Unreleased** notes under a heading for the new version, such as `## 0.2.0 (2026-12-03)`, and commit. Those notes are what **Settings → About** shows people offered the update, as plain text: links keep only their words, and a "See [the guide](…)." sentence is left out.
3. Tag the commit and push both:

   ```bash
   git tag v0.2.0 && git push origin main v0.2.0
   ```

4. The **Release** workflow (`.github/workflows/release.yml`) checks that the tag matches all three versions and that the changelog has notes for it (`.github/scripts/update-notes.mjs`), then builds the Mac (Apple silicon) `.dmg` and the Windows setup `.exe`, both with the Local tab, and signs the update files. It uploads them, their `.sig` files and `latest.json` to a draft release called "Lamplighter 0.2.0". Its last step checks that `latest.json` has both platforms and the notes. If that fails, re-run the failed build job.
5. Open the draft under **Releases**, try the installers if you like, edit the notes, and **Publish release**. Installed copies offer it at their next check. Editing the release page's notes doesn't change the ones in `latest.json`.

**Publish only once both builds are on the draft.** The repository has immutable releases turned on, so a published release can't take more files: a build re-run after publishing fails with "Cannot upload assets to an immutable release". If one platform's build can't finish, for example when GitHub has no Mac runner free, keep re-running it and leave the draft unpublished. Releasing without it means a new version number for the missing platform, as 0.4.2 was for 0.4.1's Mac build.

With the Mac signing secrets set, the Mac app is signed and notarised, and the build fails if it isn't. The Windows installer isn't code-signed yet, so first installs still meet SmartScreen's "Run anyway". Updates don't, and they don't need code signing. `release.yml` has a commented-out place for Windows signing with Azure Trusted Signing.

## CI

`.github/workflows/ci.yml` runs `cargo test` on a Mac and on Windows for every pull request and every push to `main`.
