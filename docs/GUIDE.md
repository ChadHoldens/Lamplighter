# Lamplighter guide

Everything Lamplighter does, in detail. For an overview, see the [README](../README.md); for what changed in each version, the [changelog](../CHANGELOG.md).

**Contents:** [Who sees what](#who-sees-what) · [Restart, stop and start](#restart-stop-and-start) · [App settings](#app-settings) · [Log Search](#log-search) · [KQL](#kql) · [Find a request by ID](#find-a-request-by-id-request-flow) · [Local tab](#local-tab-ssh-servers) · [Subscriptions](#subscriptions) · [Grid or card list](#grid-or-card-list) · [Key Vault items](#key-vault-items) · [Identity and permissions](#identity-and-permissions-app-services-and-function-apps) · [Your own names](#your-own-names) · [Watch list](#watch-list) · [Limits](#limits) · [Quick start-up](#quick-start-up) · [Diagnose and solve problems](#diagnose-and-solve-problems) · [Keyboard](#keyboard) · [Alerts](#alerts) · [Settings and version](#settings-and-version) · [Looks](#looks-mac-and-windows-light-and-dark) · [Running it](#running-it) · [Windows](#windows) · [What it checks](#what-it-checks) · [Code layout](#code-layout) · [Next](#next)

## Who sees what

Access comes from each person's own credentials, never from the app:

| | How it's kept separate |
|---|---|
| **Azure** | Each person signs in with their own `az login`. They see only what Azure RBAC lets their account read, and the account picker lists only tenants their account belongs to. The app has no login of its own and stores no credentials; it asks the Azure CLI for a short-lived token and keeps it in memory. |
| **Local (SSH servers)** | Read from the `hosts.conf` in that person's own `.ssh` folder, on a Mac or on Windows, and checked with their own SSH keys. Nothing about the servers is in the app or the installer, and without that file the tab doesn't show. |
| **Display names** | Your own names for resources live in Lamplighter's app-data folder on your computer (`nicknames.json`). Nobody else sees them, and Azure keeps its own names. |
| **Watch list, limits and the last check** | Also kept only in that folder: your watch lists (`watch.json`), your limits (`limits.json`), and the last check of each account with the account list (`cache/`), so the window can show them the moment it opens. See [Quick start-up](#quick-start-up). |
| **Builds** | The published builds on GitHub Releases, Mac and Windows, have the Local tab, and so does a build made with `--features local` (`npm run build:full`). Either way the tab only shows once `hosts.conf` exists, so someone without one sees only Azure. `npm run build` makes an Azure-only app with no SSH code in it. |

**Azure permissions:** Reader on a subscription is enough for every check, metrics included. Key Vault expiry dates also need a data-plane role on each vault; **Key Vault Reader** is enough, and it can't see secret values. Where that's missing, or a vault's firewall blocks the computer, the vault's card says so and the rest of the check carries on. Restart, Stop and Start need **Website Contributor** (or Contributor) on the app or its resource group; without it, Azure refuses and Lamplighter says so. So does an app's **App Settings**, because Azure only lists settings with their values.

## Restart, stop and start

- **Where:** on an app's card (Restart, or Start if it's stopped), in its detail panel (Restart and Stop, or Start), next to each deployment slot, and in an App Service Plan's detail panel, which lists every app and slot on that plan.
- **Asks first:** Restart and Stop open a dialog with Cancel focused; Start doesn't, since it only brings something back.
- **Afterwards:** Azure answers as soon as it accepts the request. The row shows "Restarting…", and Lamplighter checks everything again 15 seconds later.
- **Guard rails:** the Rust side accepts only a site or slot id that the last check listed, never a URL or anything else the page sends. Each request and its result is written to the local log.

## App settings

An app with deployment slots has **App Settings…** under its slots. It opens a dialog with a tab for production and each slot, and a **Compare** tab, read when it opens with your own access. **Refresh** reads them again.

- **Each slot's tab:** its application settings and connection strings, by name. A **Key Vault** or **App Config** tag marks a value that's a reference, with the vault and secret (or store and key) it names, so you can check that a slot points at the right vault. Connection strings show their type (SQL Database, Redis and so on). **Slot setting** marks a name that stays with its slot when slots are swapped.
- **Compare:** every name, with what production and each slot have for it: a plain value, a reference (and which vault or store), or **Missing**. A name differs when a slot lacks it or gets it from another kind of source; **Only names that differ** is on when any do. Names match exactly, as they do on Linux. Values aren't read, so two plain values with the same name may still differ.
- **Filter by name** narrows every tab, Compare included. Esc clears it, then closes the dialog. The arrow keys move between tabs.
- **Access:** Azure lists setting names only with their values, so this needs **Website Contributor** (or Contributor) on the app or its resource group. Reader can't list them. A slot your account can't read says so, shows **Not read** in Compare, and doesn't count towards the differences.
- **Privacy:** Lamplighter drops each value in Rust as soon as it has checked whether it's a reference. Values never reach the window, the log or the disk, and nothing from the dialog is saved. Only counts go into Lamplighter's log, never names. Only apps and slots the last check listed can be read.

## Log Search

**Log Search** (under Tools in the sidebar) searches Application Insights with the signed-in person's own access. The **Logs** button on an app's card, or **Search Logs** in its detail panel, opens it filtered to that app.

- **What you can filter:** the Application Insights resource, the app, the time range (last hour, 24 hours or 7 days), the log types (requests, exceptions, traces, dependencies), errors only, and text that appears in messages or operation names. It shows the newest 200 entries.
- **Opening an entry:** shows the full message, its fields, and **Show this operation**, which lists every request, dependency, trace and exception from that one operation.
- **App names:** an entry's app is its `cloud_RoleName`. Apps that leave that blank, as Serilog's Application Insights sink does when it's given a connection string, go by the `Application` property they log instead, for example "DocStore (Production)". The App list holds every name seen in the last 7 days.
- **How apps are linked:** each check reads the app names in every Application Insights resource you can read and matches them to App Services and Function Apps: the same name, or the name followed by `-` or `_`. Failing that, an app links to the resource Azure tagged it with when Application Insights was turned on in the portal (`hidden-link: /app-insights-resource-id`; no other tag is read), and opens there on **All apps**, since its telemetry goes by another name. Failing both, it links to a resource with the app's own name. An app with none of these has no **Search Logs**, and its card's **Logs** opens the portal's Log Stream, but you can still pick its resource by hand.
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

- **What it matches:** an operation ID, a request ID, or any value your apps log in their custom properties (such as `CorrelationId`, `RequestId` or `TraceIdentifier`). It searches every Application Insights resource you can read, over the last 24 hours, 7 days or 30 days. IDs can use letters, digits and `- _ . | :`.
- **The page:**
  - a header with the error or request name, status, result code, duration, app and time
  - **Highlights**
  - **Exception**, with stack frames (the first 10, then *Show more frames*)
  - **Timeline**: every request, dependency, log line, exception and event, oldest first, with each one's time from the start and its properties
  - **Trace**: a waterfall of request and dependency timings, nested and coloured by success
  - **Context**: apps, instances, SDK and app versions, and the request's properties
- **Several matches:** when an ID shows up in more than one request (retries, say), a picker lists up to five, newest first.
- **No operation:** items that carry the ID but belong to no request, such as background work, are grouped on their own, rather than with every other item that has no operation.
- **Stack traces:** where an SDK sends no parsed stack, the raw stack is shown if there is one, otherwise the method and assembly where the exception happened. Some older SDKs, such as the classic .NET SDK, send neither.
- **Privacy:** the same rules as Log Search. The ID is escaped and checked in Rust, Application Insights IDs come only from the last check, and nothing found, nor the ID itself, goes into Lamplighter's log. Only counts and timings do.

## Local tab (SSH servers)

The second tab is the server dashboard from Lamplighter for Mac, an earlier Mac-only app, now on a Mac and on Windows. It's in the published builds and in builds made with `--features local` (`npm run dev:full` / `npm run build:full`), and it only shows once there's a `hosts.conf` in your `.ssh` folder:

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

## Watch list

**Watch List** (under Tools in the sidebar) chooses what Lamplighter checks in each Azure account.

- **Everything, Plus This List** (the default): every App Service, Function App, plan, SQL managed instance, Logic App, Data Factory and Key Vault you can see is checked, and the list adds anything else.
- **Only This List:** only what's on the list is checked. App registrations you own are always checked.
- **Adding:** type part of a resource group, a type or a name, for example `rg-data`, `storage` or `redis`. Lamplighter searches every subscription in the account with your own access and offers resource groups, types (with how many of each, per subscription) and single resources, each with **Add**. Types can be found in words ("storage account", "Cosmos") as well as by their Azure name.
- **What gets a card:** a resource group brings in everything in it, except alert rules, dashboards and similar items that have no health of their own (adding their type, or the resource itself, still works). A site's deployment slots come with the site. Types Lamplighter has no checks for get an **Other Resources** card with what Azure Resource Health says about them, where they are, and a link to the portal.
- **When it applies:** a change is checked a moment after you make it, so several quick changes make one check. Resources a change brings in remember their current problems rather than alerting about them.
- **Limits:** up to 200 entries per account, and up to 500 resources of other types are shown. Each account has its own list, kept on your computer.
- **Removing:** **Remove** on an entry takes it off straight away, and the message that says so has **Undo**.

## Limits

**Settings → Limits** sets when a card needs attention (orange) or is urgent (red):

| | Lamplighter's default |
|---|---|
| CPU, memory, storage | 80% needs attention, 90% urgent |
| Server errors (HTTP 5xx in 24 hours) | 100 needs attention, never urgent (leave Urgent blank for never) |
| Expiry of secrets, keys and certificates | 30 days before needs attention, 7 days before urgent |

- **One resource:** an App Service Plan (CPU and memory), an App Service or Function App (server errors) and a SQL managed instance (CPU and storage) can have their own, from **Change Limits…** in their detail panel. A limit set back to your default follows the default from then on; **Use your defaults** drops them all.
- **At once:** changing a limit scores the last check again straight away, without asking Azure. If a check is running, it's scored again as soon as that check is done. What a new limit flags is remembered, not alerted, so lowering a limit doesn't set off a round of alerts.
- **Checked:** limits are whole numbers from 1 to 100 (server errors up to 1,000,000; expiry up to 90 days), and Urgent is never easier to reach than Needs Attention. **Use Lamplighter's Defaults** goes back to the table above.

## Quick start-up

Lamplighter keeps the last check of each account, and the account list, on your computer. When it opens, or when you switch accounts, those cards show straight away while a fresh check runs:

- **A loader on each card:** every card from last time shows a small spinner in place of its status dot until its fresh copy arrives. The cards Resource Graph can answer for come back first, then each app, plan, SQL managed instance and Key Vault as its own reads finish. The detail panel says "From last time" until then.
- **Until the check lists the account:** Restart, Stop and Start, and the identity and permissions panel, wait for the fresh list, since Lamplighter only acts on what this session's check found. Log Search opens once the check has finished.
- **What's kept:** the cards as they were shown (names, statuses, issues, numbers and dates). Key Vault item names are left out of the file; a vault's item list comes back with the fresh check. Nothing else from Azure is saved, and no tokens or secret values ever are.
- **Faster checks:** the sign-ins for Key Vault, Microsoft Graph and Application Insights are fetched while Resource Graph answers, the queries run at the same time, and each app's settings and metrics are read together, ten resources at a time. The account list from `az` is reused for ten minutes; **Check All** reads it again.

## Diagnose and solve problems

Every Azure resource that has the portal's **Diagnose and solve problems** page gets a **Diagnose** button in its detail panel, which opens that page for it (certificates and app registrations don't have one). When a resource needs attention, **Diagnose** is on its card too, in place of the last button. The portal opens in your browser, signed in to the right directory, and Lamplighter checks the resource id before opening anything.

## Keyboard

- **Go to anything:** **⌘K** on a Mac, **Ctrl+K** on Windows (or the key badge in the search box) opens a box that finds any resource, server, view, account, subscription or command as you type: **Needs Attention**, **Log Search**, **Watch List**, **Check All**, **Settings**, an appearance, or a card by its name, your own name for it, its resource group or its type. Letters only have to come in order, so "tapi" finds tuition-api, and the letters that matched are underlined. The arrow keys move through the list, Return (Enter) goes there, and Esc closes it. With nothing typed, it lists the views and what needs attention.
- **Search:** **/**, or **⌘F** (Ctrl+F), goes to the search box above the cards; Esc clears it.
- **Cards:** the cards are one stop in the Tab order (the selected card, or the first). The arrow keys move between them, selecting each as they go: Left and Right in order, Up and Down to the card above or below. Home and End go to the first and last. Tab moves on to the selected card's buttons, then the detail panel.
- **Menus:** the account and subscription menus open with the Down arrow, start on the one showing, and jump to an entry as you type its first letters.
- **Settings:** **⌘,** (Ctrl+,). **Settings → General** lists these shortcuts.

## Alerts

When a check finds a problem that wasn't there last time, Lamplighter shows a desktop alert: a notification on a Mac, a toast on Windows. It names the resource or server and the problem, then says what it means, anything else that's new on it, and where it is, for example:

> **payment-api: Down**
> Your web app is unavailable. Azure is looking into what caused it.
> Also: 1,284 server errors in 24 h
> App Service · Sample Production

Clicking it brings the window up on that resource or server, with its issues showing, and clears any filter that would hide it.

- **What counts as new:** a problem the last check didn't have, or one that went from Needs Attention to Down. Lamplighter remembers what each check found, per Azure account and for the Local tab, so problems that started while it was closed alert at the next check. The very first check only remembers, so you don't get an alert for everything that's already wrong.
- **Not twice:** a problem keeps its identity when its wording changes ("expires in 5 days", then "in 4 days"), so it alerts once. One that clears and comes back within an hour isn't alerted again unless it got worse. A resource Lamplighter couldn't read this time keeps what it had, so it doesn't alert again once it can be read.
- **Not for your own changes:** for ten minutes after you restart, stop or start something, or run a command on a server, its new issues don't alert. Nor do problems that a new limit flags, or that a watch list change brings in: they're remembered instead.
- **Several at once:** when more than three resources (or servers) have new problems in one check, they share one alert that lists the first two.
- **Local tab:** a server that can't be reached gets an alert, keeping its other problems for when it's back. For **Only when down**, that and a website that isn't responding both count as down.
- **Choosing:** **Settings → Alerts** offers **New issues** (the default), **Only when down**, or **Off**. **Send a test alert** shows one and says if the system has Lamplighter's alerts turned off.
- **Permission:** the first alert on a Mac asks whether Lamplighter may send notifications. Both systems' notification settings have Lamplighter listed, for turning alerts off, keeping them out of Focus or Do not disturb, or hiding them on the lock screen.
- **Windows and the notification centre:** a toast clicked while it's on screen opens its issue. Once it has moved to the notification centre, Windows only starts Lamplighter, which shows the window that's already running.
- **When the system won't:** if alerts are turned off, or in a development build on a Mac (macOS only allows them for an app bundle), the alert appears at the bottom of the window instead, with a **Show** button. The browser preview does the same.
- **Privacy:** alerts show resource and server names and the problem, which anyone near your screen can see. Nothing in an alert goes into Lamplighter's log.

## Settings and version

The gear at the right end of the toolbar opens **Settings**. So does **Settings…** in the tray (Windows) or menu bar (Mac) menu, and **Ctrl+,** on Windows or **⌘,** on a Mac.

Its sections are listed on the left; the arrow keys move between them, and it opens on the one you used last.

- **General:** **Appearance** (System, Light or Dark, as three tiles, the same choice as the toolbar menu), **Cards** (a Grid | Card list toggle, the same choice as the switch above the cards), **SSH opens in** when the Local tab has a choice of terminals, and the keyboard shortcuts.
- **Alerts:** New issues, Only when down, or Off, and **Send a test alert**. See [Alerts](#alerts).
- **Limits:** when CPU, memory, storage, server errors and expiry dates need attention or are urgent. See [Limits](#limits).
- **About:** the version, whether the build is Azure only or has the Local tab, and that Lamplighter is made by Chad Holden and released under the MIT License. **Copy version** copies a line such as "Lamplighter 0.1.8 (Windows, Azure only)" to paste into a message when something goes wrong. Windows apps have no app menu with an About item, so this is where Windows shows the version. On a Mac, **Lamplighter → About Lamplighter** shows it too, with the same credit and licence.
- **Updates:** published builds check GitHub Releases when they start and every six hours. A new version gets a notice at the bottom of the window, and stays marked **Update available** above the signed-in area at the bottom of the sidebar, on both tabs, until it's installed. Clicking that opens About at **Install and restart**. About shows the version, date and notes, with **Install and restart** and **Check now**. Only published builds update: your own build, with the Local tab or without, never updates itself, so it's never replaced by a published one. To move it onto updates, install the published version over it. How releases are made, and how updates are checked, is in [RELEASING.md](RELEASING.md).

## Looks: Mac and Windows, light and dark

- **Platform look.** One interface, styled for wherever it runs: on Windows it uses Segoe UI Variable, smaller corners, Fluent-style buttons, an accent bar on the selected sidebar row, an underline on the selected tab, and dialogs with the main button first and the buttons in a footer band. On Windows 11 the window gets the Mica backdrop. Lamplighter turns Mica on only when Windows confirms it worked, so on Windows 10 the window stays solid. On Mac it keeps the current look.
- **Appearance.** The menu at the right of the toolbar, and **Settings**, offer **System** (the default), **Light** or **Dark**. System follows the OS setting and switches when the OS does. The choice is stored on that computer and also sets the window's own title bar (and Mica's tint on Windows).
- **Scroll bars.** On Windows, every pane's scroll bar is slim and rounded, with no arrow buttons, and thickens under the pointer, as in Windows 11's own apps. The Mac keeps its native ones, which hide when you're not scrolling.
- **Contrast.** Both looks, light and dark, meet WCAG 2.2 AA. Text is at least 4.5:1 (3:1 when large). Status dots, input and menu borders, and focus rings are at least 3:1. Colours come from the tokens at the top of `ui/styles.css`, so check new colours against every panel colour there. Mica on Windows 11 lets the desktop show through, so it hasn't been measured.
- **Narrow windows.** Below 1,200 pixels wide, the sidebar becomes a rail of icons, each with its count on it and its name as a tooltip, so the cards keep their room.
- **Motion.** A thin bar under the toolbar shows a check's progress. Cards slide to their new places as they re-sort, new ones fade in, and a card's status dot pops in when its check comes back. Colours ease from one state to the next. With Reduce Motion on (macOS Accessibility, or Windows' Animation effects off), nothing moves.
- **Tooltips and messages.** Tooltips are Lamplighter's own: they appear after half a second (straight away when moving from one to the next), on keyboard focus too, and above dialogs. Messages at the bottom of the window stack, three at most, wait while the pointer is over them, and have a close button; removing something from the watch list, or a resource's own limits, has **Undo**.
- **Checking the looks in a browser.** `npm run preview` shows a small Mac/Windows switch in the corner. You can also go straight to a look with `?platform=windows` or `?platform=mac`, optionally adding `&theme=light|dark|system`.

## Running it

You need Rust, Node 18+ and the [Azure CLI](https://learn.microsoft.com/cli/azure/install-azure-cli).

```bash
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"   # Homebrew's rustup; add this line to ~/.zshrc
npm install
az login
npm run dev          # Azure only
npm run dev:full     # with the Local tab, like the published builds
```

Other commands:

```bash
npm test             # Rust unit tests for every health rule
npm run preview      # the interface in a browser at http://localhost:5180, with made-up sample data
npm run build        # installer for this OS (.app/.dmg on Mac)
```

## Windows

The Windows build is a per-user installer, `Lamplighter_<version>_x64-setup.exe`. It installs into the person's own profile, adds a Start menu entry, and **needs no admin rights**. `src-tauri/tauri.windows.conf.json` limits Windows builds to that installer, so the all-users `.msi`, which does need admin, never gets made. The published installer has the Local tab, which only shows once there's a `hosts.conf` (see [Setting it up on Windows](#setting-it-up-on-windows)).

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

The checks for each kind of resource are listed in the [README](../README.md#what-it-checks). A few more details:

Flex Consumption Function Apps don't publish HTTP metrics, so their cards show "—" for errors and response time.

**Secrets are never read.** Key Vault and Graph are only asked for *lists*, which carry names and dates but no values; Lamplighter never calls "get secret", and a client secret's hint is dropped as soon as it's parsed. App settings are the one list Azure sends with values: each is dropped in Rust once it's been checked for a Key Vault or App Configuration reference (see [App settings](#app-settings)). Names appear in the window but aren't written to the log.

One **Check All** runs, mostly at the same time:

- Resource Graph queries for resources, Resource Health and Application Insights, plus one for other types on your watch list
- one read of Azure's runtime support dates
- one settings read and one metrics read per App Service, Function App, Plan and SQL MI, ten resources at a time, each card shown as soon as its reads finish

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
  azure/appsettings.rs an app's and its slots' setting names, references and slot settings (values dropped)
  azure/directory.rs  B2C directories: which registration is an app's API, what it offers and to whom
  nicknames.rs        your own display names, saved on this computer
  limits.rs           your limits: defaults and per-resource, checked and saved on this computer
  watch.rs            watch lists: rules, the Resource Graph query they add, and the search to build them
  cache.rs            the last check and account list, kept for a quick start (no Key Vault item names)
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
  dom.js                   h() and s(), the element builders; a title becomes a data-tip
  morph.js                 redraws by changing the page to match a freshly built tree
  tips.js                  the tooltips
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
- Ask AI, and code-signed installers.
