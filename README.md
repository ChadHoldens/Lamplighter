# Lamplighter for Mac and Windows

Lamplighter's dashboard, rebuilt with [Tauri 2](https://tauri.app): a Rust core and an HTML/CSS interface that looks the same on macOS and Windows. Version 0.1 does the **Azure** tab. It finds every App Service, Function App, App Service Plan, SQL Managed Instance, Logic App, Data Factory and Key Vault the signed-in person can see, and shows problems first.

It mostly reads. The only changes it can make in Azure are **Restart**, **Stop** and **Start** on App Services, Function Apps, Standard Logic Apps and their deployment slots, and it asks before Restart and Stop.

## Download (version 0.1.9)

New in 0.1.9: Key Vaults with more than 25 secrets, keys or certificates show all of them, and the expiry check covers them all. 0.1.8 added **Settings** (the gear at the end of the toolbar, or **Settings…** in the tray menu), which shows which version you have. Every version is in the [changelog](#changelog).

| Build | File | Installing it |
|---|---|---|
| **Windows**, Azure only | [Lamplighter_0.1.9_x64-setup.exe](https://github.com/ChadHoldens/lamplighter/releases/download/v0.1.9/Lamplighter_0.1.9_x64-setup.exe) (3.3 MB) | Per-user installer, no admin needed. It needs the Azure CLI and `az login` first; see [Windows](#windows). It isn't signed, so SmartScreen asks: choose *More info → Run anyway*. Installing it over an older version updates it in place. |
| **Mac** (Apple silicon), Azure + Local tab | [Lamplighter_0.1.9_mac_arm64.zip](https://github.com/ChadHoldens/lamplighter/releases/download/v0.1.9/Lamplighter_0.1.9_mac_arm64.zip) (3.8 MB) | Unzip it and drag **Lamplighter** into Applications, replacing the old one. It isn't notarised, so the first time macOS blocks it: open *System Settings → Privacy & Security* and choose **Open Anyway**. The Local tab reads your own `~/.ssh/hosts.conf`; without that file it just says so. |

SHA-256, to check a download:

```text
e7035d8956d3e0e83a032afc7ec57b81901ba92c39dcffccd6b3c86ea3125859  Lamplighter_0.1.9_x64-setup.exe
9e67e45fa953f2dd03788d61f4489e7f066ebcc9337d44e7008e79e7b87b360a  Lamplighter_0.1.9_mac_arm64.zip
```

Every build is on the [Releases](https://github.com/ChadHoldens/lamplighter/releases) page.

## Who sees what

Access comes from each person's own credentials, never from the app:

| | How it's kept separate |
|---|---|
| **Azure** | Each person signs in with their own `az login`. They see only what Azure RBAC lets their account read, and the account picker lists only tenants their account belongs to. The app has no login of its own and stores no credentials; it asks the Azure CLI for a short-lived token and keeps it in memory. |
| **Local (SSH servers)** | Read from the `hosts.conf` in that person's own `.ssh` folder, on a Mac or on Windows, and checked with their own SSH keys. Nothing about the servers is in the app or the installer, and without that file the tab doesn't show. |
| **Display names** | Your own names for resources live in Lamplighter's app-data folder on your computer (`nicknames.json`). Nobody else sees them, and Azure keeps its own names. |
| **Builds** | The Local tab only exists in a build made with `--features local` (`npm run build:full`), and only shows once `hosts.conf` exists. `npm run build` makes an Azure-only app with no SSH code in it. |

**Azure permissions:** Reader on a subscription is enough for every check, metrics included. Key Vault expiry dates also need a data-plane role on each vault; **Key Vault Reader** is enough, and it can't see secret values. Where that's missing, or a vault's firewall blocks the computer, the vault's card says so and the rest of the check carries on. Restart, Stop and Start need **Website Contributor** (or Contributor) on the app or its resource group; without it, Azure refuses and Lamplighter says so.

## Restart, stop and start

- **Where:** on an app's card (Restart, or Start if it's stopped), in its detail panel (Restart and Stop, or Start), next to each deployment slot, and in an App Service Plan's detail panel, which lists every app and slot on that plan.
- **Asks first:** Restart and Stop open a dialog with Cancel focused; Start doesn't, since it only brings something back.
- **Afterwards:** Azure answers as soon as it accepts the request. The row shows "Restarting…", and Lamplighter checks everything again 15 seconds later.
- **Guard rails:** the Rust side accepts only a site or slot id that the last check listed, never a URL or anything else the page sends. Each request and its result is written to the local log.

## Log Search

**Log Search** (under Tools in the sidebar) searches Application Insights with the signed-in person's own access. The **Logs** button on an app's card, or **Search Logs** in its detail panel, opens it filtered to that app.

- **What you can filter:** the Application Insights resource, the app, the time range (last hour, 24 hours or 7 days), the log types (requests, exceptions, traces, dependencies), errors only, and text that appears in messages or operation names. It shows the newest 200 entries.
- **Opening an entry:** shows the full message, its fields, and **Show this operation**, which lists every request, dependency, trace and exception from that one operation.
- **App names:** an entry's app is its `cloud_RoleName`. Apps that leave that blank, as Serilog's Application Insights sink does when it's given a connection string, go by the `Application` property they log instead, for example "DocStore (Production)". The App list holds every name seen in the last 7 days.
- **How apps are linked:** your Application Insights resources don't carry Azure's usual link tags, so each check reads those app names and matches them to App Services. Apps that send no telemetry you can read have no link, but you can still pick their resource by hand.
- **Access:** Reader on the Application Insights resource, or its Log Analytics workspace, is enough. Resources Azure refuses are listed as "no access". Ones behind a Private Link are listed as "private network only", since that's a network limit rather than a permissions one.
- **Privacy:** with the filters, the page sends choices, not a query. Rust builds the query and escapes any typed text, so typing can't change the query. Log text stays in the window: it isn't saved, and neither it nor your search text goes into Lamplighter's log.

### KQL

The **Filters | KQL** switch beside the Log Search heading swaps the filters for a query editor, for anyone who'd rather write KQL.

- **Writing a query:** it runs on the chosen resource over the **Time** range (up to 30 days); `ago()` in the query can only narrow that. The tables are the ones the portal's Logs view shows for an Application Insights resource: `requests`, `traces`, `exceptions`, `dependencies`, `customEvents` and so on. **⌘ Return** (Ctrl+Enter on Windows) runs it.
- **Start from the filters:** fills the editor with a short query for the filters' current choices, which is a quick way to begin. It asks first if you've changed the query.
- **Results:** any columns, as text, with times in UTC. The first 500 rows are shown, with the total when there were more. Open a row to see its long values in full and dynamic values as formatted JSON. **Copy results** copies the rows shown, tab-separated, for a spreadsheet.
- **Mistakes:** Azure's own message, and for syntax errors the line and column, with **Show me** to select the spot in the editor.
- **Limits:** queries only read: the query API won't run control commands, and Lamplighter refuses ones that start with a dot before sending them. At most 20,000 characters, and Lamplighter stops waiting after 2 minutes.
- **Privacy:** the query runs with your own access, only on resources from the last check. Neither the query nor what it finds goes into Lamplighter's log, only the row and column counts and the time taken.

### Find a request by ID (request flow)

Paste a correlation ID into **Find a request by ID** at the top of Log Search, for example the one an error page showed someone, and Lamplighter lays out that whole request the way Sentry shows an issue. **Open request flow** on any log entry does the same for that entry's operation.

- **What it matches:** an operation ID, a request ID, or any value your apps log in their custom properties (your telemetry uses `CorrelationId`, `RequestId`, `TraceIdentifier` and others). It searches every Application Insights resource you can read, over the last 24 hours, 7 days or 30 days. IDs can use letters, digits and `- _ . | :`.
- **The page:**
  - a header with the error or request name, status, result code, duration, app and time
  - **Highlights**
  - **Exception**, with stack frames (the first 10, then *Show more frames*)
  - **Timeline**: every request, dependency, log line, exception and event, oldest first, with each one's time from the start and its properties
  - **Trace**: a waterfall of request and dependency timings, nested and coloured by success
  - **Context**: apps, instances, SDK and app versions, and the request's properties
- **Several matches:** when an ID shows up in more than one request (retries, say), a picker lists up to five, newest first.
- **No operation:** items that carry the ID but belong to no request, such as background work, are grouped on their own, rather than with every other item that has no operation.
- **Stack traces:** where an SDK sends no parsed stack, the raw stack is shown if there is one, otherwise the method and assembly where the exception happened. The classic .NET SDK on one of your resources sends neither.
- **Privacy:** the same rules as Log Search. The ID is escaped and checked in Rust, Application Insights IDs come only from the last check, and nothing found, nor the ID itself, goes into Lamplighter's log. Only counts and timings do.

## Local tab (SSH servers)

The second tab is Lamplighter for Mac's server dashboard, on a Mac and on Windows. It's only in builds made with `--features local` (`npm run dev:full` / `npm run build:full`), and it only shows once there's a `hosts.conf` in your `.ssh` folder:

- **Each computer sees only its own servers.** Whoever runs it sees the servers in their own `hosts.conf`, checked with their own SSH keys.
- **The same ssh as the command line:** `/usr/bin/ssh` on a Mac, and Windows' own OpenSSH Client (`C:\Windows\System32\OpenSSH\ssh.exe`) on Windows. Both read your `.ssh` folder: `~/.ssh` on a Mac, `%USERPROFILE%\.ssh` on Windows.

### Setting it up on Windows

1. **OpenSSH Client.** Windows 10 (version 1809 and later) and Windows 11 have it as an optional feature. If `ssh -V` in a terminal says it isn't found, an administrator can add it in *Settings → System → Optional features*. Lamplighter says so too.
2. **Your servers.** Put `hosts.conf` in `%USERPROFILE%\.ssh\`, saved as UTF-8. So that ssh knows the names in it, `%USERPROFILE%\.ssh\config` needs this line near the top (a Mac needs it in `~/.ssh/config` too):

   ```text
   Include hosts.conf
   ```

   Without it, each card says "SSH config doesn't include hosts.conf".
3. **Your key.** Put your private key in `%USERPROFILE%\.ssh\`, readable only by your own account; otherwise the cards say "Key file is open to other users". Checks never ask for anything, so a key with a passphrase needs ssh-agent, which Windows turns off by default. Turning it on takes an administrator PowerShell, once:

   ```powershell
   Get-Service ssh-agent | Set-Service -StartupType Automatic
   Start-Service ssh-agent
   ```

   Then run `ssh-add` once, in your own terminal, to give it your key.
4. **Fingerprints.** Click **SSH** on each server once and accept its fingerprint. Until then, its card says "Fingerprint not trusted yet".
5. **Settings copied from a Mac.** Windows' ssh stops at options it doesn't know, such as the Mac's `UseKeychain`, and the cards say "SSH config has an option this ssh doesn't know". Add `IgnoreUnknown UseKeychain` at the very top of `config` to fix that.

How it works:

- **Servers** come from `hosts.conf`, with its `## Group` sections as sidebar groups. To add or edit servers, edit that file (or use Lamplighter for Mac or the `s` command).
- **Health check:** the same read-only script as the Mac app, over one SSH connection per server, six at a time, every 15 minutes. It reports updates (security first), reboot needed, disk and memory, PHP (out-of-date code, unsupported versions), certificates and auto-renewal, failed services, Docker containers, PM2 apps, log rotation errors and WordPress updates. Each site's front page is then loaded from this computer.
- **Actions:**
  - Install Updates, Refresh, Restart PHP-FPM, Update WordPress, Update WP-CLI and Restart Server, using the Mac app's exact scripts and confirmation wording.
  - The server panel's main buttons are **Update**, **Restart** and **SSH**. **More** has Refresh package lists, Restart PHP-FPM, Update WordPress and Update WP-CLI (when the server has them), Check now and Show logs in Finder (File Explorer on Windows).
  - **Fix buttons:** each issue has the button that deals with it: Restart PHP, Restart, Update WP-CLI or Update WordPress, SSH for disk, memory, certificate renewal and log rotation, or a jump to the updates, websites, services or PHP it's about.
  - **Commands for all servers:** the **Commands** menu above the cards updates, restarts PHP-FPM on, or refreshes package lists on every reachable server shown (all of them, or a group or filter), and restarts the ones that need a reboot. It asks once, then runs them one at a time, as the Mac app does.
  - **While it runs:** the panel shows one status line with the latest output; **View output** shows all of it. A restart waits until the server is back. Afterwards it says what happened, e.g. "System update completed (12 packages)", or which paid plugins or themes need a licence.
  - **SSH** (or double-clicking a card) runs `ssh <server>` in the terminal chosen in **Settings → SSH opens in**: Ghostty, iTerm2 or Terminal on a Mac (whichever are installed, Ghostty first), or a Windows Terminal tab or a console window of its own on Windows. The first time on a Mac, macOS asks whether Lamplighter may control that terminal.
- **WordPress:** each site's plugin and theme updates (current → new), whether its WordPress is behind, and WP-CLI's version against the latest release (from GitHub, as the Mac app checks it). An out-of-date WP-CLI is an issue, with Update WP-CLI next to it.
- **Recent activity:** each server's last six commands, how they went and when, with **Open** for that run's full output. On a Mac they're kept in `~/Library/Logs/Lamplighter`, the same folder and format as Lamplighter for Mac, so runs from either app show in both. On Windows they're in `%LOCALAPPDATA%\ca.charlienco.lamplighter.desktop\logs`. **Show in Finder** (**Show in File Explorer** on Windows) opens the folder.
- **Safety:** only names listed in `hosts.conf` reach ssh, and the scripts are fixed text. Nothing typed in the window goes into them.

## Subscriptions

When a tenant has more than one subscription, a second menu next to the account picker shows **All subscriptions** or just one. Each entry lists its resource count and how many need attention, so problems elsewhere stay visible.

- **All subscriptions:** the cards are grouped under a heading per subscription, problems first within each group. **Show only this** on a heading switches to that subscription.
- **One subscription:** the cards, the sidebar counts and search cover only that subscription. The choice is remembered for each tenant on that computer.
- **Tenant-wide:** app registrations belong to the tenant, not to a subscription, so they get their own group.
- **Search** also matches subscription names.

## Grid or card list

The **Grid / Card list** switch at the top right of the cards changes how they're laid out, on the Azure and Local tabs alike. It's one choice for both tabs, and each computer remembers it.

- **Grid:** cards side by side, as before.
- **Card list:** one wide card per row, read left to right: name and status, then the key numbers, then the buttons. Subscription headings, problems first and the selected card work the same in both.
- **Narrow windows:** when the middle column is narrow, the numbers and buttons move under the name, so nothing is cut off.
- **Local tab:** each server is one row: name, description and status, then its disk and memory rings, then Update, Restart and SSH. A server being checked shows its spinner where the dot goes.
- **Detail panel width:** drag the left edge of the panel beside the cards to make it wider or narrower, and double-click the edge to go back to the usual width. From the keyboard, Tab to the edge and use the Left and Right arrow keys (Shift for bigger steps), or Home for the usual width. It's one width for both tabs, and each computer remembers it. In a smaller window the panel narrows first, so there's always room for a column of cards.

## Key Vault items

Lamplighter lists each vault's secrets, keys and certificates as part of the regular check, using the same list calls as the expiry dates. It reads names, types, dates, content types and tags, never values, and names never go into Lamplighter's log.

- **Search as you type:** in **Key Vaults** (or All Resources), the toolbar search also matches item names, types, content types and tags. A vault's card shows which of its items matched.
- **A vault's items:** click a vault to list everything in it, with a filter box. Coming from a search, the filter starts with your search text. Disabled items are marked, and an item expiring soon or already expired gets a status dot.
- **Open an item:** click a name to open that secret, key or certificate in the Azure portal. The address is built in Rust, and only for items the last check listed. The copy button copies the item's URI (`https://<vault>.vault.azure.net/secrets/<name>`), for a Key Vault reference, for example.
- **Access:** listing needs a data-plane role such as **Key Vault Reader**, the same as the expiry dates. A vault your account can't list, or whose firewall blocks this computer, shows no items and says why.

## Identity and permissions (App Services and Function Apps)

Open an app and its detail panel shows who it runs as and what it may do. Lamplighter reads this when you open the app, not in the regular check, using your own access. **Refresh** reads it again.

- **Sign-in:** whether App Service's built-in sign-in is on, the identity providers, and what happens to someone who isn't signed in. For Microsoft Entra ID, it shows the app registration (client) by name and ID, with a button for its API permissions page in the portal.
- **API permissions the sign-in app asks for:** each delegated scope or application permission, grouped by API with its description, and **Granted** or **Not granted** (admin consent for delegated scopes).
- **Managed identities:** system-assigned and user-assigned, with object and client IDs.
- **Azure roles** those identities hold, and where: "Key Vault Secrets User · Key Vault kv-prod", for example. Built-in role names come from Azure's role definitions.
- **API permissions granted to its identities:** Microsoft Graph and other APIs, e.g. User.Read.All.
- **Its API in a B2C directory:** for an API protected by Azure AD B2C, the permissions its app registration offers (scopes such as forms.read, and app roles such as forms.readall), and for each one the apps it's **granted to** and the apps that **asked for it but weren't granted it**. Click an app's name to open its API permissions in that directory. Users and groups holding a permission are counted, never named. The registration's own API permissions are listed too, grouped by API with each one's type, description and grant, as on its API permissions page in the portal.
- **Which B2C registration:** Lamplighter finds the B2C directories your account belongs to, and the ones whose Azure resource is in your subscriptions, and looks for an app registration that is named in the app's sign-in settings, lists the app's web address, or whose name appears in the app's name: "Doc Store" matches `org-team-docstore-api`, and "Data Services (Reporting)" matches `org-team-dataservices`. Words like app, func, api, ui, prod and dev are ignored, except that an app ending in -ui prefers a registration with UI in its name, and -dev one with Dev. The longest matching name wins, and a name match says so. If it picks the wrong one or none, **Choose its API** sets it for that app, remembered on this computer.
- **Signing in to B2C:** each B2C directory is read with your own `az` sign-in to it, so your account needs to be in that directory (a guest account is fine) with a role that can list app registrations, such as **Directory Readers**. Guests can't list them by default. Accepting the invitation is enough for Lamplighter to find the directory: Reader on its Azure resource isn't needed. If none is found, the section says so. If you've never signed in there, the section names the directory and the command to run, e.g. `az login --tenant yourb2c.onmicrosoft.com --allow-no-subscriptions`, then **Refresh**. Directories are read at most every ten minutes.
- **What it doesn't show:** app setting values (a client ID kept there can't be read without more than Reader access), and anything your account can't read, which the section names instead.
- **Privacy:** no secrets are read, and only counts go into Lamplighter's log.

## Your own names

The pencil next to a resource's name lets you call it something clearer, for example "Tuition API (prod)" for `x100-tuit-api-cc`. Cards, search, sorting and the plan and slot lists all use your name, and the detail panel still shows the Azure name. Leave the field blank to go back to the Azure name.

## Alerts

When a check finds a problem that wasn't there last time, Lamplighter shows a desktop alert: a notification on a Mac, a toast on Windows. It names the resource or server and the problem, then says what it means, anything else that's new on it, and where it is, for example:

> **payment-api: Down**
> Your web app is unavailable. Azure is looking into what caused it.
> Also: 1,284 server errors in 24 h
> App Service · Sample Production

Clicking it brings the window up on that resource or server, with its issues showing, and clears any filter that would hide it.

- **What counts as new:** a problem the last check didn't have, or one that went from Needs Attention to Down. Lamplighter remembers what each check found, per Azure account and for the Local tab, so problems that started while it was closed alert at the next check. The very first check only remembers, so you don't get an alert for everything that's already wrong.
- **Not twice:** a problem keeps its identity when its wording changes ("expires in 5 days", then "in 4 days"), so it alerts once. One that clears and comes back within an hour isn't alerted again unless it got worse. A resource Lamplighter couldn't read this time keeps what it had, so it doesn't alert again once it can be read.
- **Not for your own changes:** for ten minutes after you restart, stop or start something, or run a command on a server, its new issues don't alert.
- **Several at once:** when more than three resources (or servers) have new problems in one check, they share one alert that lists the first two.
- **Local tab:** a server that can't be reached gets an alert, keeping its other problems for when it's back. For **Only when down**, that and a website that isn't responding both count as down.
- **Choosing:** **Settings → Alerts** offers **New issues** (the default), **Only when down**, or **Off**. **Send a test alert** shows one and says if the system has Lamplighter's alerts turned off.
- **Permission:** the first alert on a Mac asks whether Lamplighter may send notifications. Both systems' notification settings have Lamplighter listed, for turning alerts off, keeping them out of Focus or Do not disturb, or hiding them on the lock screen.
- **Windows and the notification centre:** a toast clicked while it's on screen opens its issue. Once it has moved to the notification centre, Windows only starts Lamplighter, which shows the window that's already running.
- **When the system won't:** if alerts are turned off, or in a development build on a Mac (macOS only allows them for an app bundle), the alert appears at the bottom of the window instead, with a **Show** button. The browser preview does the same.
- **Privacy:** alerts show resource and server names and the problem, which anyone near your screen can see. Nothing in an alert goes into Lamplighter's log.

## Settings and version

The gear at the right end of the toolbar opens **Settings**. So does **Settings…** in the tray (Windows) or menu bar (Mac) menu, and **Ctrl+,** on Windows or **⌘,** on a Mac.

- **Appearance:** System, Light or Dark, as three tiles, the same choice as the toolbar menu.
- **Cards:** a Grid | Card list toggle, the same choice as the switch above the cards.
- **Alerts:** New issues, Only when down, or Off, and **Send a test alert**. See [Alerts](#alerts).
- **About:** the version, whether the build is Azure only or has the Local tab, and that Lamplighter is made by Chad Holden and released under the MIT License. **Copy version** copies a line such as "Lamplighter 0.1.8 (Windows, Azure only)" to paste into a message when something goes wrong. Windows apps have no app menu with an About item, so this is where Windows shows the version. On a Mac, **Lamplighter → About Lamplighter** shows it too, with the same credit and licence.

## Looks: Mac and Windows, light and dark

- **Platform look.** One interface, styled for wherever it runs: on Windows it uses Segoe UI Variable, smaller corners, Fluent-style buttons, an accent bar on the selected sidebar row, an underline on the selected tab, and dialogs with the main button first and the buttons in a footer band. On Windows 11 the window gets the Mica backdrop. Lamplighter turns Mica on only when Windows confirms it worked, so on Windows 10 the window stays solid. On Mac it keeps the current look.
- **Appearance.** The menu at the right of the toolbar, and **Settings**, offer **System** (the default), **Light** or **Dark**. System follows the OS setting and switches when the OS does. The choice is stored on that computer and also sets the window's own title bar (and Mica's tint on Windows).
- **Scroll bars.** On Windows, every pane's scroll bar is slim and rounded, with no arrow buttons, and thickens under the pointer, as in Windows 11's own apps. The Mac keeps its native ones, which hide when you're not scrolling.
- **Contrast.** Both looks, light and dark, meet WCAG 2.2 AA. Text is at least 4.5:1 (3:1 when large). Status dots, input and menu borders, and focus rings are at least 3:1. Colours come from the tokens at the top of `ui/styles.css`, so check new colours against every panel colour there. Mica on Windows 11 lets the desktop show through, so it hasn't been measured.
- **Checking the looks in a browser.** `npm run preview` shows a small Mac/Windows switch in the corner. You can also go straight to a look with `?platform=windows` or `?platform=mac`, optionally adding `&theme=light|dark|system`.

## Running it

You need Rust, Node 18+ and the [Azure CLI](https://learn.microsoft.com/cli/azure/install-azure-cli).

```bash
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"   # Homebrew's rustup; add this line to ~/.zshrc
npm install
az login
npm run dev          # Azure only, like a colleague's copy
npm run dev:full     # with the Local tab
```

Other commands:

```bash
npm test             # Rust unit tests for every health rule
npm run preview      # the interface in a browser at http://localhost:5180, with made-up sample data
npm run build        # installer for this OS (.app/.dmg on Mac)
```

## Windows

The Windows build is a per-user installer, `Lamplighter_<version>_x64-setup.exe`. It installs into the person's own profile, adds a Start menu entry, and **needs no admin rights**. `src-tauri/tauri.windows.conf.json` limits Windows builds to that installer, so the all-users `.msi`, which does need admin, never gets made. The installer is the Azure-only build.

**On the Windows PC:**

1. **WebView2** draws the window. It's already part of Windows 11 and up-to-date Windows 10; if it's missing, the installer fetches it for the current user.
2. **Azure CLI:** Microsoft's MSI installer needs admin, but their ZIP package doesn't. Unzip it, add its `bin` folder to the user's own PATH (*Edit environment variables for your account*), then run `az login`.
3. **Run the setup `.exe`.** If it's unsigned, SmartScreen says "Windows protected your PC": choose *More info → Run anyway*, which doesn't need admin. On a managed PC, IT policy may block apps that run from user folders; if it does, IT has to approve or push it.

**Building it from a Mac** (experimental, and it can't be signed):

```bash
brew install makensis llvm lld
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
export PATH="/opt/homebrew/opt/llvm/bin:/opt/homebrew/opt/lld/bin:$PATH"
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8   # without a UTF-8 locale, Homebrew's makensis crashes (std::bad_alloc)
npx tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc
```

`cargo-xwin` downloads Microsoft's Visual C++ runtime and Windows SDK libraries the first time (under Microsoft's licence) and caches them. The installer ends up in `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/`.

**Building it on Windows:** install Rust (MSVC toolchain), the Visual Studio C++ Build Tools and Node, then run `npm install` and `npm run build`.

**Before handing it to someone:** sign it. On Mac that means an Apple Developer ID plus notarisation; on Windows, a code-signing certificate, or SmartScreen warns on first launch. Managed computers may need IT to approve or push the install.

## What it checks

| Resource | Checks |
|---|---|
| App Services, Function Apps | Down or degraded (Resource Health), stopped, TLS certificate expiring (30 days warning, 7 days urgent), runtime past or near end of support (dates from Azure's own web-app-stacks list), HTTPS not enforced, FTP on, minimum TLS below 1.2, remote debugging on, 100+ HTTP 5xx in 24 h. It also shows requests per hour and average response time. |
| App Service Plans | CPU and memory (80% warning, 90% urgent), and paid plans with no apps. |
| SQL Managed Instance | Storage used vs reserved, and CPU, at the same thresholds. |
| Key Vaults | Expiry dates of secrets, certificates and keys: urgent if expired in the last 30 days or expiring within 7, a warning within 30. Anything expiring within 90 days is listed. Items that expired more than 30 days ago are listed as stale, not raised. Disabled items, and the secret and key a certificate manages for itself, are skipped. |
| App registrations you own | Client secret and certificate expiry, with the same thresholds. A credential that's expiring isn't raised when a newer one on the same app lasts past 30 days, since that's a rotation in progress. Read from Microsoft Graph (`/me/ownedObjects`), so each person sees only their own. |
| Logic Apps, Data Factory | Resource Health only, for now. |
| Certificates | Matched to apps by the thumbprint in each app's SSL bindings, so old copies left behind after a renewal don't raise alarms. Certificates no app uses get a quiet "Not in use" card, as a clean-up list. |

Flex Consumption Function Apps don't publish HTTP metrics, so their cards show "—" for errors and response time.

**Secrets are never read.** Key Vault and Graph are only asked for *lists*, which carry names and dates but no values; Lamplighter never calls "get secret", and a client secret's hint is dropped as soon as it's parsed. Names appear in the window but aren't written to the log.

One **Check All** runs:

- two Resource Graph queries (resources and Resource Health)
- one read of Azure's runtime support dates
- one settings read and one metrics read per App Service, Function App, Plan and SQL MI, eight at a time

It runs on open and every 15 minutes. **Check Now** in the menu bar or system tray runs it too. Closing the window keeps Lamplighter in the menu bar or tray.

## Code layout

```
src-tauri/src/
  lib.rs              app setup, tray, and the commands the page can call
  alerts.rs           desktop alerts (macOS UserNotifications, Windows toasts) and their clicks
  error.rs            generic messages for the page plus a reference code; details go to the log
  model.rs            the shapes sent to the page
  azure/auth.rs       az account list / get-access-token (no shell, token kept in memory)
  azure/client.rs     ARM, Resource Graph and Azure Monitor calls (TLS verification always on)
  azure/inventory.rs  one Check All: queries, parallel reads, building each card
  azure/checks.rs     every health rule, as pure tested functions
  azure/secrets.rs    Key Vault and app registration expiry dates (names and dates only)
  azure/actions.rs    restart / stop / start, and the check that a target came from the last check
  azure/logs.rs       Application Insights search: query built from choices, results parsed by column
  azure/flow.rs       find a request by correlation ID and build its flow (exception, timeline, waterfall)
  azure/identity.rs   an app's sign-in, managed identities, Azure roles and API permissions
  azure/directory.rs  B2C directories: which registration is an app's API, what it offers and to whom
  nicknames.rs        your own display names, saved on this computer
  local/              the Local tab (only with --features local)
    hosts.rs          reads hosts.conf from your .ssh folder
    platform.rs       where ssh, your home folder and the run logs are, on a Mac and on Windows
    probe.rs          parses the health check and raises the same issues as Lamplighter for Mac
    upcheck.rs        loads each website's front page from this computer
    ssh.rs            ssh <alias> bash -s, with the script on stdin
    terminal.rs       the SSH button: Ghostty, iTerm2 or Terminal; Windows Terminal or a console window
    actions.rs        Install Updates, Refresh, Restart PHP-FPM, Update WordPress / WP-CLI, Restart Server
    scripts/          the shell scripts, copied unchanged from Lamplighter for Mac
  azure/stacks.rs     runtime names and end-of-support dates
ui/
  index.html, styles.css   the look, matching Theme.swift in the Mac app
  app.js                   state and rendering (DOM calls only, no innerHTML)
  api.js                   the bridge to Rust; sample data when opened in a plain browser
  sample-data.js           made-up data for the preview
```

The page can't open arbitrary URLs or run programs. Portal links and site links are built and checked in Rust (`open_link`), and the content security policy allows no remote scripts.

## Next

- **Logic App and Data Factory** failed runs.
- **Runtimes for Flex Consumption Function Apps and Standard Logic Apps**, which keep them somewhere other than `linuxFxVersion`.
- **More actions**, each asking first: swapping slots, and starting your existing Automation runbooks for certificate renewal and secret rotation.
- **An activity list** in the window of what was restarted, stopped or started, and by whom; today it's only in the local log.
- **Local tab, still to port from the Mac app:**
  - editing servers (for now, edit them in Lamplighter for Mac or `hosts.conf`)
  - the WP-CLI "out of date" check
  - live memory while a server is open
  - website grouping (www and redirects)
  - schedules, Ask AI and the activity log
- Ask AI, auto-update, and signed installers.

## Licence

Lamplighter is made by Chad Holden and released under the [MIT License](LICENSE).

## Changelog

### Unreleased

- **Resizable detail panel:** drag the left edge of the panel beside the cards, on the Azure and Local tabs, to make it wider or narrower, or Tab to the edge and use the arrow keys. Double-click the edge (or press Home) to go back to the usual width. Each computer remembers the width.
- **Alerts:** a desktop alert when a check finds a new problem, on Mac and Windows, saying what the problem is. Clicking it opens Lamplighter on that resource or server. **Settings → Alerts** chooses New issues, Only when down, or Off, and can send a test alert. See [Alerts](#alerts).
- **One copy on Windows:** starting Lamplighter again, from the Start menu or a toast, shows the window that's already running instead of opening a second copy with a second tray icon.
- **Settings look:** Appearance and Alerts are tiles with an icon each, and Cards is a toggle. They're still radio buttons, so the arrow keys move between them.
- **Scroll bars on Windows:** slim and rounded instead of Windows' grey bars with arrows.
- **About and licence:** Settings, and About Lamplighter on a Mac, say Lamplighter is made by Chad Holden and released under the MIT License. The licence's text is in [LICENSE](LICENSE).
- **Downloads:** on the GitHub Releases page instead of in a `releases` folder in the repository.
- **Apps under their plan:** App Services, Function Apps and Standard Logic Apps are listed under the App Service Plan they run on, in the grid and the card list, so you can see which apps share a plan. Problems first still holds: a down app brings its plan's group up with it. Apps on a plan your account can't see are grouped under that plan's name.
- **Resource group filter:** a menu after the subscription menu shows one resource group in the chosen subscription, or all of them. Each tenant remembers the choice, like the subscription. In small windows the menus are a little narrower, so they still fit on one row.
- **Local tab on Windows:** the SSH servers tab works on Windows too, with Windows' own OpenSSH Client, and it only shows when there's a `hosts.conf` in your `.ssh` folder. **Settings → SSH opens in** chooses the terminal: Ghostty, iTerm2 or Terminal on a Mac, or Windows Terminal or a console window on Windows. **SSH** now runs `ssh <server>` instead of the `s` command. Cards also say when ssh doesn't know a server's name, has an option it doesn't understand, or won't use a key file others can read. See [Setting it up on Windows](#setting-it-up-on-windows).

### 0.1.9 (2026-12-02)

- **Key Vaults with more than 25 items:** Lamplighter now reads every page of a vault's secrets, keys and certificates. Key Vault sends 25 at a time, and Lamplighter stopped after the first 25 of each, so a bigger vault's item list and search were missing the rest, and the expiry check skipped them too.

### 0.1.8 (2026-12-02)

- **Settings and version:** a gear at the end of the toolbar opens **Settings**, with Appearance, the card layout and an **About** section showing the version and whether the build has the Local tab, plus **Copy version**. Windows has no About menu, so this is how to tell which version is installed. The tray menu has **Settings…** too, and Ctrl+, (⌘, on a Mac) opens it.

### 0.1.7 (2026-12-01)

- **B2C directories you've been invited to:** Lamplighter now also finds them from your own sign-in, so seeing an app's B2C registration and its API permissions no longer needs Reader on the directory's Azure resource. When it finds none, the panel says so, with the command to sign in, instead of leaving the section out. The note for a directory you can't read names the role that's enough: Directory Readers.

### 0.1.6 (2026-12-01)

- **Log Search in KQL:** a **Filters | KQL** switch for writing your own queries. They run read-only, with your own access, on the chosen resource over up to 30 days. Results show any columns, Azure's own message (with the line and column) when a query is wrong, and **Copy results** for a spreadsheet. **Start from the filters** writes a query for the current choices to begin from.
- **App names:** apps that leave `cloud_RoleName` blank, as Serilog's Application Insights sink does when it's given a connection string, now show under the `Application` name they log, for example "DocStore (Production)", in the App list, the App filter, each entry and the request flow.

### 0.1.5 (2026-12-01)

- **Local tab:** the server panel is tidier: Update, Restart and SSH, with the rest under More, and command output folded into one status line until you open it.
- **Fix buttons** on each issue, a **Commands** menu for every server shown, and **Recent activity** shared with Lamplighter for Mac, all ported from Lamplighter for Mac.
- **Rings:** the used part and the rest are separate arcs with a small gap and softly rounded ends, the rest in a lighter shade of the same colour. The status pill beside a name is tinted to match the other tags, and light mode's orange text is a touch darker so it passes 4.5:1 on the pill.

### 0.1.4 (2026-11-30)

- **Card list on the Local tab:** the same Grid / Card list switch as the Azure tab, one choice for both.
- **Loading:** while the Azure tab lists your resources, a lighthouse sweeps its beam instead of a spinner. It's drawn in the theme's colours, and stands still if Reduce Motion is on.

### 0.1.3 (2026-11-30)

- **Key Vault items:** type-ahead search across every vault's secrets, keys and certificates; a vault lists its items with a filter; a name opens that item in the Azure portal; copy an item's URI.
- **Card list:** a Grid / Card list switch for All Resources, remembered on each computer.
- **Identity and permissions** for App Services and Function Apps: built-in sign-in and its app registration's API permissions (with consent), managed identities, their Azure roles and their Microsoft Graph and other API permissions.
- **B2C API permissions:** an app's API registration in Azure AD B2C, the permissions it offers (forms.read, forms.readall) and which apps have each, with a way to choose the registration by hand.
- **Contrast:** light mode's green text is a little darker, so green tags on a green tint pass 4.5:1.

### 0.1.2 (2026-11-30)

- **Subscriptions:** a menu to show all subscriptions or one; with all, the cards are grouped by subscription, with app registrations in a Tenant-wide group. Search matches subscription names.
- **Contrast:** WCAG 2.2 AA in both looks, light and dark: the selected sidebar row in light mode, secondary text and placeholders, status dots, input and menu borders, and dark-mode red and blue text.
- **Keyboard focus** shows on search boxes.
- **README:** the Local tab is Mac only for now.

### 0.1.1 (2026-11-30)

- **Native looks:** a Windows look (Segoe UI Variable, Fluent-style controls and dialogs) and Mica on Windows 11; the Mac look is unchanged.
- **Appearance menu:** System (the default), Light or Dark, also setting the window's title bar.
- **Downloads** in `releases/`, linked from the README. Mac builds are ad-hoc signed over the whole app, so a downloaded copy opens with Open Anyway.

### 0.1.0 (2026-11-30)

- **Azure tab:** health checks for App Services, Function Apps, App Service Plans, SQL Managed Instance, Logic Apps, Data Factories, Key Vaults and app registrations, including certificate, secret and runtime end-of-support dates.
- **Restart, Stop and Start** for sites and their slots, asking first.
- **Your own names** for resources.
- **Log Search** in Application Insights, and **Find a request by ID** as a request flow.
- **Signed in as:** shows which account the window is using.
- **Windows:** a per-user installer that needs no admin rights.
- **Local tab** (Mac builds made with `--features local`): SSH servers from `~/.ssh/hosts.conf`, ported from Lamplighter for Mac.
