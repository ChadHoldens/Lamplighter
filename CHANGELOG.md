# Changelog

## 0.4.3 (2026-12-15)

- **App settings:** the dialog said "Couldn’t read these settings." on every tab, whatever your access. Azure turned down the request because it had no `Content-Length` (HTTP 411 Length Required). **Restart**, **Stop** and **Start** send theirs the same way, so they get the same fix.

## 0.4.2 (2026-12-15)

The same as 0.4.1, now with a Mac build, which 0.4.1's release couldn't take. On Windows, 0.4.1 already has all of this.

- **App settings:** an app with deployment slots has **App Settings…** under its slots, opening a dialog with a tab for production and each slot. Each lists the app's settings and connection strings by name, marks Key Vault and App Configuration references with the vault or store they name, and marks slot settings. **Compare** shows them side by side and picks out names a slot is missing or gets from another kind of source. Values aren't shown: Azure sends them with the names, and Lamplighter drops them before they reach the window. Needs **Website Contributor** on the app. See [App settings](docs/GUIDE.md#app-settings).
- **Search Logs for more apps:** an app whose telemetry doesn't go by its own name now links to the Application Insights resource Azure tagged it with when Application Insights was turned on in the portal. **Search Logs**, and the **Logs** button on its card, open Log Search on that resource with **All apps**, instead of the portal's Log Stream. See [Log Search](docs/GUIDE.md#log-search).

## 0.4.1 (2026-12-15)

Windows only. Its Mac build couldn't be added once the release was published, so 0.4.2 brings these to the Mac.

- **App settings:** an app with deployment slots has **App Settings…** under its slots, opening a dialog with a tab for production and each slot. Each lists the app's settings and connection strings by name, marks Key Vault and App Configuration references with the vault or store they name, and marks slot settings. **Compare** shows them side by side and picks out names a slot is missing or gets from another kind of source. Values aren't shown: Azure sends them with the names, and Lamplighter drops them before they reach the window. Needs **Website Contributor** on the app. See [App settings](docs/GUIDE.md#app-settings).
- **Search Logs for more apps:** an app whose telemetry doesn't go by its own name now links to the Application Insights resource Azure tagged it with when Application Insights was turned on in the portal. **Search Logs**, and the **Logs** button on its card, open Log Search on that resource with **All apps**, instead of the portal's Log Stream. See [Log Search](docs/GUIDE.md#log-search).

## 0.3.0 (2026-12-06)

- **Watch list:** **Watch List** under Tools chooses what Lamplighter checks in each account. Search by resource group, type or name, and add any of them. Types Lamplighter has no checks for get an **Other Resources** card with Azure Resource Health. **Only This List** checks just what's on it. Thanks to [u/NinjaFragrant7710](https://www.reddit.com/user/NinjaFragrant7710/) for the idea. See [Watch list](docs/GUIDE.md#watch-list).
- **Diagnose and solve problems:** a **Diagnose** button on every Azure resource that has one opens the portal's Diagnose and solve problems page for it. When a resource needs attention, the button is on its card. Thanks to [u/berndverst](https://www.reddit.com/user/berndverst/) for the idea.
- **Your own limits:** **Settings → Limits** sets when CPU, memory, storage, server errors and expiry dates need attention or are urgent, and a plan, app or SQL managed instance can have its own from its detail panel. A change re-scores the cards straight away, without asking Azure again, and doesn't set off alerts. See [Limits](docs/GUIDE.md#limits).
- **Quick start-up:** the last check of each account shows the moment Lamplighter opens, or when you switch accounts, with a small loader on each card until its fresh copy arrives. Cards now stream in as a check reads them instead of all at the end. See [Quick start-up](docs/GUIDE.md#quick-start-up).
- **Faster checks:** the account list and the first sign-in are fetched together, other sign-ins while Resource Graph answers, queries and each app's reads run at the same time, ten resources are read at once instead of eight, and the account list from `az` is reused for ten minutes.
- **Go to anything:** ⌘K on a Mac, Ctrl+K on Windows, opens a box that finds any resource, server, view, account, subscription or command as you type. Letters only have to come in order, so "tapi" finds tuition-api. `/`, or ⌘F (Ctrl+F), goes to the search box. See [Keyboard](docs/GUIDE.md#keyboard).
- **Keyboard:** the cards are one stop in the Tab order, and the arrow keys move between them, selecting as they go. Home and End go to the first and last. **Settings → General** lists the shortcuts.
- **Smoother window:** redraws now change only what changed, so selected text, scroll positions, focus and whatever you're typing all survive a check. Cards slide to their new places as they re-sort, new ones fade in, and a card's dot pops in when its check comes back. With Reduce Motion on, nothing moves.
- **Progress:** a thin bar under the toolbar shows how far a check has got.
- **Settings in sections:** General, Alerts, Limits and About, side by side instead of one long page.
- **Tooltips:** Lamplighter's own, which appear sooner, on keyboard focus too, and above dialogs. Pointing at a bar in the requests chart shows that hour's requests and server errors.
- **Messages:** up to three stack at the bottom of the window, wait while you point at them, and can be closed. Removing something from your watch list, or a resource's own limits, can be undone, and so can going back to Lamplighter's default limits in Settings.
- **Narrow windows:** below 1,200 pixels wide, the sidebar becomes a rail of icons with their counts on them and their names as tooltips.
- **Account and subscription menus:** Lamplighter's own menus instead of plain lists, with a tick on the one showing, how many resources need attention in each, and type-ahead.

## 0.2.3 (2026-12-04)

- **Signed and notarised on Mac:** the Mac download is now signed with an Apple Developer ID and notarised by Apple, so macOS opens it the first time without **Open Anyway**.
- **Update available in the sidebar:** when a newer version is out, a notice above the signed-in area at the bottom left says so, on the Azure and Local tabs, until it's installed. Clicking it opens **Settings → About** at **Install and restart**, so there's no need to open About to find out.

## 0.2.2 (2026-12-04)

- **Local tab in the downloads:** the Mac and Windows builds on GitHub Releases now include the SSH servers tab. It stays hidden until there's a `hosts.conf` in your `.ssh` folder, so without one Lamplighter looks as it did. Only these published builds update themselves: a build you make yourself, with the Local tab or without, never does, so it's never replaced by a published one.
- **Update notes:** when Lamplighter offers a new version, **Settings → About** shows what's new in it, taken from this changelog. Until now it showed only the version and its date.

## 0.2.1 (2026-12-03)

- **Updating from 0.2.0:** the first version 0.2.0 can install by itself. **Settings → About** offers it, with **Install and restart**. The downloads are otherwise the same as 0.2.0, since the Local tab is only in your own build.
- **Local tab on Windows:** in your own build with the Local tab, the SSH servers tab works on Windows too, with Windows' own OpenSSH Client, and it only shows when there's a `hosts.conf` in your `.ssh` folder. **Settings → SSH opens in** chooses the terminal: Ghostty, iTerm2 or Terminal on a Mac, or Windows Terminal or a console window on Windows. **SSH** now runs `ssh <server>` instead of the `s` command. Cards also say when ssh doesn't know a server's name, has an option it doesn't understand, or won't use a key file others can read. See [Setting it up on Windows](docs/GUIDE.md#setting-it-up-on-windows).

## 0.2.0 (2026-12-03)

- **Updates:** Lamplighter checks for a new version when it starts and every six hours after. When there is one, a notice says so, and **Settings → About** shows the version and its notes, with **Install and restart**. Nothing installs until you click it, and an update installs only if its signature matches the key built into Lamplighter. Your own build with the Local tab never updates itself. See [docs/RELEASING.md](docs/RELEASING.md).
- **Resizable detail panel:** drag the left edge of the panel beside the cards, on the Azure and Local tabs, to make it wider or narrower, or Tab to the edge and use the arrow keys. Double-click the edge (or press Home) to go back to the usual width. Each computer remembers the width.
- **Alerts:** a desktop alert when a check finds a new problem, on Mac and Windows, saying what the problem is. Clicking it opens Lamplighter on that resource or server. **Settings → Alerts** chooses New issues, Only when down, or Off, and can send a test alert. See [Alerts](docs/GUIDE.md#alerts).
- **One copy on Windows:** starting Lamplighter again, from the Start menu or a toast, shows the window that's already running instead of opening a second copy with a second tray icon.
- **Settings look:** Appearance and Alerts are tiles with an icon each, and Cards is a toggle. They're still radio buttons, so the arrow keys move between them.
- **Scroll bars on Windows:** slim and rounded instead of Windows' grey bars with arrows.
- **About and licence:** Settings, and About Lamplighter on a Mac, say Lamplighter is made by Chad Holden and released under the MIT License. The licence's text is in [LICENSE](LICENSE).
- **Downloads:** on the GitHub Releases page instead of in a `releases` folder in the repository, built by GitHub Actions. The Mac build is now a `.dmg`.
- **README:** a new look, with screenshots. The full guide is now in [docs/GUIDE.md](docs/GUIDE.md), and this changelog has its own file.

## 0.1.9 (2026-12-02)

- **Key Vaults with more than 25 items:** Lamplighter now reads every page of a vault's secrets, keys and certificates. Key Vault sends 25 at a time, and Lamplighter stopped after the first 25 of each, so a bigger vault's item list and search were missing the rest, and the expiry check skipped them too.

## 0.1.8 (2026-12-02)

- **Settings and version:** a gear at the end of the toolbar opens **Settings**, with Appearance, the card layout and an **About** section showing the version and whether the build has the Local tab, plus **Copy version**. Windows has no About menu, so this is how to tell which version is installed. The tray menu has **Settings…** too, and Ctrl+, (⌘, on a Mac) opens it.

## 0.1.7 (2026-12-01)

- **B2C directories you've been invited to:** Lamplighter now also finds them from your own sign-in, so seeing an app's B2C registration and its API permissions no longer needs Reader on the directory's Azure resource. When it finds none, the panel says so, with the command to sign in, instead of leaving the section out. The note for a directory you can't read names the role that's enough: Directory Readers.

## 0.1.6 (2026-12-01)

- **Log Search in KQL:** a **Filters | KQL** switch for writing your own queries. They run read-only, with your own access, on the chosen resource over up to 30 days. Results show any columns, Azure's own message (with the line and column) when a query is wrong, and **Copy results** for a spreadsheet. **Start from the filters** writes a query for the current choices to begin from.
- **App names:** apps that leave `cloud_RoleName` blank, as Serilog's Application Insights sink does when it's given a connection string, now show under the `Application` name they log, for example "DocStore (Production)", in the App list, the App filter, each entry and the request flow.

## 0.1.5 (2026-12-01)

- **Local tab:** the server panel is tidier: Update, Restart and SSH, with the rest under More, and command output folded into one status line until you open it.
- **Fix buttons** on each issue, a **Commands** menu for every server shown, and **Recent activity** shared with Lamplighter for Mac, all ported from Lamplighter for Mac.
- **Rings:** the used part and the rest are separate arcs with a small gap and softly rounded ends, the rest in a lighter shade of the same colour. The status pill beside a name is tinted to match the other tags, and light mode's orange text is a touch darker so it passes 4.5:1 on the pill.

## 0.1.4 (2026-11-30)

- **Card list on the Local tab:** the same Grid / Card list switch as the Azure tab, one choice for both.
- **Loading:** while the Azure tab lists your resources, a lighthouse sweeps its beam instead of a spinner. It's drawn in the theme's colours, and stands still if Reduce Motion is on.

## 0.1.3 (2026-11-30)

- **Key Vault items:** type-ahead search across every vault's secrets, keys and certificates; a vault lists its items with a filter; a name opens that item in the Azure portal; copy an item's URI.
- **Card list:** a Grid / Card list switch for All Resources, remembered on each computer.
- **Identity and permissions** for App Services and Function Apps: built-in sign-in and its app registration's API permissions (with consent), managed identities, their Azure roles and their Microsoft Graph and other API permissions.
- **B2C API permissions:** an app's API registration in Azure AD B2C, the permissions it offers (forms.read, forms.readall) and which apps have each, with a way to choose the registration by hand.
- **Contrast:** light mode's green text is a little darker, so green tags on a green tint pass 4.5:1.

## 0.1.2 (2026-11-30)

- **Subscriptions:** a menu to show all subscriptions or one; with all, the cards are grouped by subscription, with app registrations in a Tenant-wide group. Search matches subscription names.
- **Contrast:** WCAG 2.2 AA in both looks, light and dark: the selected sidebar row in light mode, secondary text and placeholders, status dots, input and menu borders, and dark-mode red and blue text.
- **Keyboard focus** shows on search boxes.
- **README:** the Local tab is Mac only for now.

## 0.1.1 (2026-11-30)

- **Native looks:** a Windows look (Segoe UI Variable, Fluent-style controls and dialogs) and Mica on Windows 11; the Mac look is unchanged.
- **Appearance menu:** System (the default), Light or Dark, also setting the window's title bar.
- **Downloads** in `releases/`, linked from the README. Mac builds are ad-hoc signed over the whole app, so a downloaded copy opens with Open Anyway.

## 0.1.0 (2026-11-30)

- **Azure tab:** health checks for App Services, Function Apps, App Service Plans, SQL Managed Instance, Logic Apps, Data Factories, Key Vaults and app registrations, including certificate, secret and runtime end-of-support dates.
- **Restart, Stop and Start** for sites and their slots, asking first.
- **Your own names** for resources.
- **Log Search** in Application Insights, and **Find a request by ID** as a request flow.
- **Signed in as:** shows which account the window is using.
- **Windows:** a per-user installer that needs no admin rights.
- **Local tab** (Mac builds made with `--features local`): SSH servers from `~/.ssh/hosts.conf`, ported from Lamplighter for Mac.
