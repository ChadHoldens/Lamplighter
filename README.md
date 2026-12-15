<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="112" height="112" alt="">
</p>

<h1 align="center">Lamplighter</h1>

<p align="center">
  <strong>Health checks for your Azure resources, problems first.</strong><br>
  A small desktop app for macOS and Windows.
</p>

<p align="center">
  <img alt="macOS and Windows" src="https://img.shields.io/badge/platform-macOS%20%C2%B7%20Windows-4b5563">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/licence-MIT-15803d"></a>
  <a href="https://tauri.app"><img alt="Built with Tauri 2" src="https://img.shields.io/badge/built%20with-Tauri%202-0e7490?logo=tauri&amp;logoColor=white"></a>
  <a href="https://github.com/sponsors/ChadHoldens"><img alt="Buy me a Rockstar" src="https://img.shields.io/badge/buy%20me%20a-Rockstar-b45309?logo=githubsponsors&amp;logoColor=white"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#a-quick-tour">Tour</a> ·
  <a href="#what-it-checks">What it checks</a> ·
  <a href="docs/GUIDE.md">Guide</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="#build-it-yourself">Build it yourself</a>
</p>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.webp">
  <img alt="Lamplighter's Azure tab: resources grouped by subscription with problems first, and the selected app's issues in the panel on the right" src="docs/images/overview-light.webp">
</picture>

Lamplighter finds every App Service, Function App, App Service plan, SQL Managed Instance, Logic App, Data Factory, Key Vault and app registration your Azure account can see, and anything else you add to its watch list. It checks them every 15 minutes and puts whatever's wrong at the top. It signs in with your own `az login`, mostly just reads, and keeps no credentials of its own.

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>Problems first</strong><br>
      Apps that are down, certificates and secrets about to expire, runtimes past end of support, weak TLS settings, spikes in server errors, and plans running hot.
    </td>
    <td width="50%" valign="top">
      <strong>Alerts that open the problem</strong><br>
      A notification on a Mac, a toast on Windows, when a check finds something new. Click it and Lamplighter opens on that resource.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <strong>Find a request by ID</strong><br>
      Paste a correlation ID from an error page and see the whole request: the exception, every log line in order, and a timing waterfall.
    </td>
    <td valign="top">
      <strong>Log Search and KQL</strong><br>
      Search Application Insights with filters, or write your own read-only KQL, using your own access.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <strong>Restart, stop and start</strong><br>
      App Services, Function Apps, Standard Logic Apps and their slots, asking first. That's the only change Lamplighter can make in Azure.
    </td>
    <td valign="top">
      <strong>Who can do what</strong><br>
      An app's sign-in settings, managed identities, Azure roles, and the Microsoft Graph and B2C API permissions behind it.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <strong>Key Vault items</strong><br>
      Search every vault's secrets, keys and certificates by name, type or tag. Names and dates only: values are never read.
    </td>
    <td valign="top">
      <strong>At home on both systems</strong><br>
      A Mac look and a Windows look with Mica on Windows 11, each in light and dark, meeting WCAG 2.2 AA contrast.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <strong>Watch anything</strong><br>
      Add resource groups, types or single resources to a watch list, set your own limits (50% CPU instead of 80%), and open the portal's Diagnose and solve problems in one click.
    </td>
    <td valign="top">
      <strong>Quick to get around</strong><br>
      Last time's cards the moment it opens, ⌘K (Ctrl+K) to jump to any resource, view or command, and the arrow keys to move between cards.
    </td>
  </tr>
</table>

## Install

The installers are under **Releases**, on the right of this page.

| System | Installing it |
|---|---|
| **macOS**<br><sub>Apple silicon</sub> | Open the download and drag **Lamplighter** into Applications. It's signed and notarised by Apple, so the first time, macOS just asks whether to open an app from the internet: choose **Open**. |
| **Windows**<br><sub>10 and 11</sub> | Run the setup `.exe`. It installs for your account only, so it needs no admin rights. It isn't signed yet, so SmartScreen asks first: choose *More info → Run anyway*. |

Lamplighter signs in through the [Azure CLI](https://learn.microsoft.com/cli/azure/install-azure-cli), so install that and run `az login` first. On a Windows PC without admin rights, use Microsoft's ZIP package of the CLI; the [guide](docs/GUIDE.md#windows) explains how.

## A quick tour

### Find a request by ID

Paste a correlation ID, operation ID or request ID, and Lamplighter searches every Application Insights resource you can read. It lays out that request the way an error tracker would: what failed, the stack, every request, dependency and log line in order, and how long each part took.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/flow-dark.webp">
  <img alt="A failed request's flow, found by its operation ID: what it was, how long it took and where it failed, then the timeout exception" src="docs/images/flow-light.webp">
</picture>

### Log Search and KQL

Filter by app, time and log type, or switch to **KQL** and write your own query. **Start from the filters** writes one for you to begin from. Queries only read, run with your access, and nothing they find is saved.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/kql-dark.webp">
  <img alt="Log Search in KQL mode: a query over requests, exceptions, traces and dependencies, with the results in a table" src="docs/images/kql-light.webp">
</picture>

### Key Vault items

Every vault's secrets, keys and certificates, with their expiry dates, content types and tags, and a filter to find one. Click a name to open it in the Azure portal, or copy its URI for a Key Vault reference.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vault-dark.webp">
  <img alt="A Key Vault's issues and its list of items, each with its type, expiry date and tags" src="docs/images/vault-light.webp">
</picture>

### Watch list

Choose what Lamplighter checks in each account. Type part of a resource group, a type or a name, and add what it finds. Types Lamplighter has no checks of its own for get a card with Azure Resource Health and a **Diagnose** button. **Only This List** checks just what's on it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/watch-dark.webp">
  <img alt="The Watch List: a search for storage offering storage account types and single storage accounts, each with Add, above the two entries on the list so far" src="docs/images/watch-light.webp">
</picture>

### Go to anything

Press ⌘K on a Mac, or Ctrl+K on Windows, and type a few letters of a resource, server, view, account or command. Letters only have to come in order, so "tapi" finds tuition-api.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/palette-dark.webp">
  <img alt="The quick jump box over the cards: a few letters typed, and the matching resources with their types and resource groups" src="docs/images/palette-light.webp">
</picture>

### Settings and alerts

Choose the appearance, the card layout, whether to get an alert for every new problem, only when something is down, or none at all, and when CPU, memory, storage, server errors and expiry dates count as a problem.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.webp">
  <img alt="The Settings dialog, with General, Alerts, Limits and About on the left, and General showing the appearance tiles, the card layout and the keyboard shortcuts" src="docs/images/settings-light.webp">
</picture>

<sub>All screenshots use made-up sample data.</sub>

## What it checks

| Resource | Checks |
|---|---|
| App Services, Function Apps | Down or degraded (Resource Health), stopped, TLS certificate expiring (30 days warning, 7 days urgent), runtime past or near end of support (dates from Azure's own web-app-stacks list), HTTPS not enforced, FTP on, minimum TLS below 1.2, remote debugging on, 100+ HTTP 5xx in 24 h. It also shows requests per hour and average response time. |
| App Service plans | CPU and memory (80% warning, 90% urgent), and paid plans with no apps. |
| SQL Managed Instance | Storage used against reserved, and CPU, at the same thresholds. |
| Key Vaults | Expiry dates of secrets, certificates and keys: urgent if expired in the last 30 days or expiring within 7, a warning within 30. Anything expiring within 90 days is listed. Disabled items, and the secret and key a certificate manages for itself, are skipped. |
| App registrations you own | Client secret and certificate expiry, with the same thresholds. A credential that's expiring isn't raised when a newer one on the same app lasts past 30 days, since that's a rotation in progress. |
| Logic Apps, Data Factory | Resource Health only, for now. |
| Anything else on your watch list | Resource Health, where it is, and a link to the portal. Add resource groups, types or single resources from **Watch List**. |
| Certificates | Matched to apps by the thumbprint in each app's SSL bindings, so old copies left behind after a renewal don't raise alarms. Certificates no app uses get a quiet "Not in use" card. |

The thresholds above are Lamplighter's defaults. **Settings → Limits** changes them for every card, and a plan, app or SQL managed instance can have its own, for example 50% CPU instead of 80%.

Every resource but certificates and app registrations has a **Diagnose** button for the portal's **Diagnose and solve problems**, and it's on the card itself when something's wrong.

## Your access, nobody else's

- **Your own sign-in.** You see only what Azure lets your account read. Lamplighter has no login of its own and stores no credentials: it asks the Azure CLI for a short-lived token and keeps it in memory.
- **Reader is enough** for every check. Key Vault dates also need a data-plane role such as **Key Vault Reader**, which can't see secret values. Restart, Stop and Start, and an app's **App Settings**, need **Website Contributor** on the app.
- **Secrets are never read.** Key Vault and Microsoft Graph are only asked for lists, which carry names and dates but no values. Azure sends app setting values along with their names, and Lamplighter drops them before anything reaches the window, the log or the disk.
- **What you find stays with you.** Log text and search results stay in the window and aren't saved. Your own names, watch lists and limits are kept only on your computer, and so is the last check of each account, for a quick start (without Key Vault item names).

More in the [guide](docs/GUIDE.md#who-sees-what).

## Build it yourself

You need Rust, Node 18 or later, and the Azure CLI.

```bash
npm install
npm run dev        # run it
npm test           # the Rust tests for every health rule
npm run preview    # the interface in a browser, with sample data
npm run build      # an installer for this system
```

The [guide](docs/GUIDE.md#running-it) covers the Windows build, the Local tab for SSH servers (Mac and Windows), and how the code is laid out. Making a release is in [docs/RELEASING.md](docs/RELEASING.md).

## Support

Lamplighter is free. If it saves you a trip to the Azure portal, you can buy me a Rockstar.

<a href="https://github.com/sponsors/ChadHoldens"><img alt="Buy me a Rockstar" src="https://img.shields.io/badge/Buy%20me%20a%20Rockstar-b45309?style=for-the-badge&amp;logo=githubsponsors&amp;logoColor=white"></a>

## Thanks

To [u/NinjaFragrant7710](https://www.reddit.com/user/NinjaFragrant7710/) for the idea of watching more kinds of resources, and [u/berndverst](https://www.reddit.com/user/berndverst/) for the idea of linking to Diagnose and solve problems.

## Licence

Made by Chad Holden and released under the [MIT License](LICENSE).
