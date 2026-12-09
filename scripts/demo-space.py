#!/usr/bin/env python3
"""Make a demo Quipu space with invented work, for screenshots and trying the page.

    python scripts/demo-space.py <home-dir> [quipu-binary] [part-of-2]

Creates <home-dir> as a Quipu home (QUIPU_HOME), a space named `demo` in it and
fills it with a week of records about an invented team, `acme`. Nothing in it
comes from a real session. Then:

    QUIPU_HOME=<home-dir> quipu ui --space demo

With a part (0 or 1) only that half of the sessions and records is imported:
two homes made that way, paired, make a space written on two machines.
"""

import json
import os
import random
import subprocess
import sys
import tempfile
from datetime import datetime, timedelta, timezone

PROJECTS = {
    "billing": "github.com/acme/billing-api",
    "store": "github.com/acme/storefront",
    "infra": "gitlab.com/acme/infra",
    "mobile": "github.com/acme/mobile-app",
}

# One session each, oldest last: (project, goal, hours ago, its records).
# A record is (kind, title, content); kinds are the old tool's export types
# (`security_note` becomes a "learning" record). The order is made so that
# either half (see `build`) holds sessions of every project.
SESSIONS = [
    ("mobile", "Open the right screen from a push notification", 0.7, [
        ("bugfix", "Push notifications opened the wrong screen on Android 15",
         "The intent flags reused the existing task; NEW_TASK and CLEAR_TOP now open the order screen fresh."),
        ("discovery", "Notification permission is asked too early",
         "Asking on first launch got 38 % yes; asking after the first order got 71 %. The prompt moved to the order confirmation."),
        ("decision", "A notification carries a screen name and an id, never a URL",
         "Deep links built from the payload were a way to open any page in the app. The app now maps a known screen name to its route."),
    ]),
    ("infra", "Find out why backups stopped on the first of the month", 2.5, [
        ("bugfix", "Nightly backups silently stopped on the 1st",
         "The cron expression used day-of-week and day-of-month together, which matched no day in some months. Fixed and an alert added when no backup is newer than 26 h."),
        ("pattern", "A job that must run has an alert for when it does not",
         "Silence is not success: every scheduled job reports a heartbeat, and a missing heartbeat pages the on-call."),
        ("config", "Backups are restored into a scratch database every Sunday",
         "A backup that was never restored is a hope. The Sunday job restores the latest one and runs row-count checks against production."),
    ]),
    ("store", "Fix the cart that empties itself after login", 5,[
        ("bugfix", "Cart lost its items after login",
         "The anonymous cart id was dropped when the session cookie was replaced. Login now merges the anonymous cart into the user's."),
        ("security_note", "Merge carts by line, not by replacing one with the other",
         "When both carts held the same product the quantities are added up, capped at the stock, so nobody loses what they put in before signing in."),
        ("pattern", "Every form field has a visible label",
         "Placeholders are not labels: screen readers and autofill both need the label element."),
    ]),
    ("billing", "Stop double charges when the payment webhook retries", 9, [
        ("bugfix", "Webhook retries doubled charges when the first call timed out",
         "The payment provider retried after 10 s while the first request was still running. Charges now carry an idempotency key made from the invoice id and attempt."),
        ("decision", "Idempotency keys are kept for 48 hours",
         "The provider can retry for up to 24 h; keys live twice as long in the idempotency_keys table and a nightly job deletes older ones."),
        ("security_note", "A timeout is not a failure",
         "A request that timed out may still have succeeded on the provider's side. Every call that moves money has to be safe to repeat."),
    ]),
    ("infra", "Alert on the time to full, not the disk level", 14, [
        ("security_note", "Disk alerts need the rate, not the level",
         "A disk at 85 % that grows 1 % a month is fine; one at 60 % growing 10 % an hour is not. Alerts now predict the time to full."),
        ("bugfix", "A pager storm when one node restarted",
         "Every pod on the node alerted by itself. Alerts are grouped by node for five minutes before anyone is paged."),
        ("feature", "Every alert carries a link to its runbook",
         "The link is a label on the alert rule; a rule without one fails the review check."),
    ]),
    ("mobile", "Queue requests made offline and send them later", 20, [
        ("decision", "Offline first: the app writes to a local queue",
         "Requests made without network go to a queue and are sent in order when the device is back online; the UI shows them as pending."),
        ("bugfix", "Queued requests were sent in the wrong order after a crash",
         "The queue was ordered by arrival in memory. Each request now has a persisted sequence number."),
        ("pattern", "Screens get their data from one store per feature",
         "No screen calls the API directly; each feature store owns loading, caching and errors."),
    ]),
    ("billing", "Add proration for mid-cycle plan changes", 27, [
        ("feature", "Proration for mid-cycle plan changes",
         "Upgrades charge the difference for the days left; downgrades credit it to the next invoice. prorate() in internal/plans/prorate.go, tested against 40 calendar cases."),
        ("discovery", "Leap years broke the day count",
         "Proration divided by 365 even in leap years, so a February upgrade was off by a cent. The cycle's own length is used now."),
        ("config", "Proration is behind the flag billing.proration, off by default",
         "It goes on for internal tenants first and for everyone after a week without a support ticket."),
        ("pattern", "Money is int64 minor units everywhere",
         "No floats for amounts. Currency travels with the amount in the Money struct; formatting happens only at the edge."),
    ]),
    ("store", "Serve product pages from the server", 31, [
        ("decision", "Product pages are rendered on the server",
         "Client rendering left search engines with empty pages. Pages render on the server and hydrate; the cart stays client-side."),
        ("bugfix", "Hydration mismatch on the price",
         "The server formatted the price in its own locale and the browser in the buyer's. Both now take the locale from the request."),
        ("config", "Product pages are cached at the edge for 60 seconds",
         "Price and stock come from a separate small request, so a cached page never shows an old price for longer than the request takes."),
    ]),
    ("mobile", "Add passkey sign-in", 40, [
        ("feature", "Sign in with a passkey",
         "Passkeys on iOS and Android through the platform API; passwords stay as a fallback for a release."),
        ("decision", "Passkeys are offered after a successful password login",
         "People who are already signed in can finish the setup in one step; a cold prompt on the sign-in screen was dismissed 8 times in 10."),
        ("security_note", "A passkey is bound to the app's domain, and the association file must match",
         "The Android asset links file had a debug certificate hash and every release build failed to find the passkey. Both hashes are listed now."),
    ]),
    ("billing", "Number invoices per tenant", 47, [
        ("decision", "Invoices are numbered per tenant, not globally",
         "A global sequence leaked how many invoices other tenants issued. Each tenant now has its own counter in tenant_sequences, taken with SELECT ... FOR UPDATE."),
        ("bugfix", "Gaps in the invoice sequence after a rolled-back checkout",
         "The counter was taken before the transaction that could fail. It is taken last, inside the same transaction, so a rollback gives the number back."),
        ("discovery", "Auditors want no gaps, not only no duplicates",
         "In two countries a missing invoice number has to be explained in writing, so the sequence is gapless by design."),
    ]),
    ("store", "Make product images lighter on phones", 53, [
        ("feature", "Image sizes picked by the browser",
         "Product images ship in four widths with srcset; the largest page got 1.8 MB lighter on phones."),
        ("discovery", "The product photo is the largest paint on a product page",
         "In 9 visits out of 10 the photo is what the browser counts as loaded, so it is preloaded and never lazy-loaded."),
        ("config", "Images are served as AVIF with a WebP fallback",
         "The image service picks the format from the Accept header; the cache key includes it."),
    ]),
    ("infra", "Split staging and production into their own clusters", 60, [
        ("decision", "One cluster per environment, not namespaces",
         "Staging load tests starved production pods in the shared cluster. Each environment now has its own cluster; costs went up 12 %."),
        ("architecture", "Traffic enters through one load balancer per region",
         "TLS ends at the balancer; services talk inside the private network with mTLS from the mesh."),
        ("config", "Staging is scaled to zero at night",
         "A schedule drops staging's node pool at 20:00 and restores it at 07:00, which gave back most of the extra cost."),
    ]),
    ("infra", "Keep Terraform state in a bucket with a lock", 69, [
        ("config", "Terraform state lives in the infra-state bucket with locking",
         "State moved off laptops into the bucket; a lock table stops two applies at once."),
        ("security_note", "Two applies at once corrupt the state",
         "Before the lock table, two engineers applying together left the state pointing at resources that did not exist. The second one now waits."),
        ("decision", "Modules are pinned to a tag, never to main",
         "A module change should reach an environment on purpose; each environment's lockfile names the tag."),
    ]),
    ("store", "Cut the address step of checkout", 76, [
        ("discovery", "Checkout drops off at the address form",
         "Funnel data: 31 % leave at the address step. Autocomplete and fewer fields are the next experiment."),
        ("feature", "Address autocomplete",
         "Suggestions come from the postal service's API after three typed characters; the chosen one fills every field."),
        ("bugfix", "Autocomplete overwrote a phone number that was already typed",
         "A suggestion filled every field it knew. It now fills only fields the buyer has not touched."),
    ]),
    ("mobile", "Bring the cold start under two seconds", 84, [
        ("discovery", "Cold start is 2.4 s on mid-range phones",
         "Most of it is font loading and the analytics SDK. Fonts are now bundled; analytics starts after the first frame."),
        ("config", "Release builds are signed in CI only",
         "Signing keys never leave the CI secret store; local builds are debug-signed."),
        ("bugfix", "Fonts flashed unstyled on the first frame",
         "Bundled fonts load asynchronously by default. The splash screen now waits for the two fonts the first screen uses."),
    ]),
    ("mobile", "Get crash-free sessions to 99.7 %", 92, [
        ("security_note", "Most crashes were one null in the order model",
         "A field the API made optional in March was still read as required. The model has the optional type now and the compiler finds every use."),
        ("bugfix", "Crash on rotating the device during checkout",
         "The checkout view model was recreated and lost the payment intent. It is saved with the screen's state now."),
        ("pattern", "A crash report names the screen, the app version and the last three actions",
         "Without the last three actions most reports could not be reproduced."),
    ]),
    ("billing", "Cache tax rates", 101, [
        ("discovery", "Tax rates come from the provider, cached for a day",
         "The tax API is slow (p95 900 ms) and rates change rarely; a 24 h cache keyed by country and postcode cut checkout time by a third."),
        ("config", "Staging talks to the payment sandbox on port 8443",
         "PAYMENTS_URL points to the sandbox; the TLS cert is mounted from the staging-certs secret."),
        ("bugfix", "A stale tax rate after a country changed its VAT",
         "Cache keys had no version. A rate change now arrives as a new version from the provider and the old keys expire at once."),
        ("pattern", "Every outgoing call has a timeout and a budget",
         "The tax client waits 1.5 s and falls back to the cached rate; checkout never waits longer than 3 s in total."),
    ]),
    ("infra", "Send each team its weekly cost", 110, [
        ("feature", "Cost report per team every Monday",
         "Resources are tagged by team; a job sums the week's bill per tag and posts it to the team channel."),
        ("discovery", "A third of the bill had no team tag",
         "Load balancers and disks created by hand were untagged. The report now names the biggest untagged resources."),
        ("config", "Tagging is enforced at plan time",
         "The Terraform pipeline fails a plan that creates a resource without team and env tags."),
    ]),
    ("store", "Show prices in the buyer's currency", 118, [
        ("bugfix", "Prices showed in the wrong currency after switching country",
         "The price cache was keyed by product only. Key now includes the currency."),
        ("decision", "Prices are stored in one currency and converted for display",
         "Rates update every night; the checkout summary always shows the rate used and the amount in the buyer's currency."),
        ("config", "Preview deployments per pull request",
         "Each PR gets its own preview URL; the bot posts it as a comment and deletes it on merge."),
    ]),
    ("billing", "Render invoices as PDF", 126, [
        ("feature", "Invoices render to PDF in the worker",
         "PDFs are made from the same template as the e-mail by a headless renderer in the worker; the api only stores the result in object storage."),
        ("bugfix", "Non-Latin names broke the PDF",
         "The font had no Cyrillic or Greek glyphs. A fallback font is bundled, and the renderer fails the job instead of printing empty boxes."),
        ("decision", "A PDF is made once and never regenerated",
         "An invoice is a legal document: the file stored when it was issued is the one every later download returns."),
        ("architecture", "Billing runs as three services around one Postgres",
         "api (HTTP), worker (retries, dunning e-mails) and scheduler (cycle close). They share one database; the worker owns the outbox table."),
    ]),
    ("infra", "Rotate database credentials without downtime", 134, [
        ("decision", "Credentials are issued per service and rotated every 30 days",
         "A shared password meant a rotation was an outage. Each service has its own, from the secret store."),
        ("bugfix", "Connections kept the old password after a rotation",
         "The pool never reconnected. It drops connections older than ten minutes now, so a rotation takes effect without a restart."),
        ("architecture", "Services read their database password from the secret store at start",
         "Nothing is baked into an image or an environment file; a restart is the only step a rotation needs."),
    ]),
    ("mobile", "Dark mode that follows the system", 141, [
        ("feature", "Dark mode follows the system",
         "The setting is read at launch and on every change; there is no separate switch in the app."),
        ("pattern", "Colors come from named tokens, never from hex values in screens",
         "A screen asks for surface or text-primary and the theme decides what that is, so dark mode was a change in one file."),
        ("bugfix", "The map flashed white in dark mode",
         "The map view drew its background before the theme reached it. The style is passed in when the view is made."),
    ]),
    ("mobile", "Show the order status without opening the app", 148, [
        ("feature", "A live order status on the lock screen",
         "iOS Live Activities and an ongoing notification on Android; both are updated by a push, not by polling."),
        ("decision", "The status push carries the whole state, not a change",
         "A missed push must not leave the screen wrong, so each one says where the order is now."),
        ("discovery", "Android kills a foreground service after a minute without a reason shown",
         "The notification must say why it exists. It names the order and its next step."),
    ]),
    ("store", "Make search forgiving", 156, [
        ("discovery", "30 % of searches had no result",
         "Most were plural forms and hyphenated brand names. Stemming and a synonym list for the top 200 brands cut that to 9 %."),
        ("feature", "Search tolerates one typo",
         "The search index uses trigram matching for words longer than four letters; results with a typo rank below exact ones."),
        ("bugfix", "Search left out products that were out of stock",
         "They are shown last with a label now, because people searched for them to find out when they return."),
    ]),
    ("store", "Show delivery dates in the product list", 163, [
        ("feature", "The earliest delivery date under every product",
         "The date comes from the warehouse service with the buyer's postcode; the list asks once for all visible products."),
        ("pattern", "A list never makes one request per row",
         "Rows ask a batch endpoint; the page makes at most one extra request however long the list is."),
        ("bugfix", "Delivery dates ignored public holidays",
         "The warehouse calendar was added to the date calculation, and the page says when a date is an estimate."),
    ]),
]

NEXT = [
    "Watch it in production for a week.",
    "Write the follow-up for the edge cases found on the way.",
    "Ask the team to try it on a real account before it ships to everyone.",
    "Add the missing alert and close the ticket.",
    "Remove the old path once nothing calls it.",
    "Measure it again after the next release.",
]


def build(home: str, quipu: str = "quipu", part: "int | None" = None, env: "dict | None" = None) -> None:
    """Make `home` with the space `demo`; `part` keeps every other session (0 or 1), or all."""
    env = env or dict(os.environ, QUIPU_HOME=home)
    subprocess.run([quipu, "init", "--space", "demo"], env=env, check=True)

    rng = random.Random(7)
    now = datetime.now(timezone.utc)
    observations = []
    sessions = []

    def stamp(hours_ago: float) -> str:
        return (now - timedelta(hours=hours_ago)).strftime("%Y-%m-%d %H:%M:%S")

    for n, (project, goal, hours_ago, records) in enumerate(SESSIONS):
        if part is not None and n % 2 != part:  # a session and its records stay on one machine
            continue
        sid = f"demo-{n:02d}"
        sessions.append({"id": sid, "project": project, "directory": ""})
        span = rng.choice([0.4, 0.6, 0.9, 1.3, 1.8])  # hours the session took
        for k, (kind, title, content) in enumerate(records):
            observations.append({
                "sync_id": f"{sid}-{k}", "session_id": sid, "project": project,
                "type": kind, "title": title, "content": content,
                "created_at": stamp(hours_ago + span * (len(records) - k) / (len(records) + 1)),
            })
        done = "\n".join(f"- {title}." for _, title, _ in records)
        observations.append({
            "sync_id": f"{sid}-summary", "session_id": sid, "project": project,
            "type": "session_summary", "title": f"Session summary: {goal}",
            "content": f"## Goal\n{goal}.\n\n## Done\n{done}\n\n## Next\n- {NEXT[n % len(NEXT)]}",
            "created_at": stamp(hours_ago),
        })
    for i, o in enumerate(observations, 1):
        o["id"] = i

    with tempfile.TemporaryDirectory() as tmp:
        export = os.path.join(tmp, "export.json")
        with open(export, "w", encoding="utf-8") as f:
            json.dump({"version": "0.2.0", "exported_at": stamp(0),
                       "sessions": sessions, "observations": observations}, f)
        mapping = os.path.join(tmp, "map.txt")
        with open(mapping, "w", encoding="utf-8") as f:
            f.writelines(f"{name} = {key}\n" for name, key in PROJECTS.items())
        subprocess.run([quipu, "import", "engram", export, "--space", "demo", "--map", mapping],
                       env=env, check=True)
    subprocess.run([quipu, "reindex", "--space", "demo"], env=env, check=True)


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    home = os.path.abspath(sys.argv[1])
    quipu = sys.argv[2] if len(sys.argv) > 2 else "quipu"
    part = int(sys.argv[3]) if len(sys.argv) > 3 else None
    build(home, quipu, part)
    print(f"demo space ready: QUIPU_HOME={home} quipu ui --space demo")
    return 0


if __name__ == "__main__":
    sys.exit(main())
