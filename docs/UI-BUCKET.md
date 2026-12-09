# Connecting a bucket from the interface — brief for the design

A self-contained brief: it can be read without the rest of the notes. Quipu memory keeps what coding agents learn on one machine; a *store* lets the owner's other machines share it. Everything is sealed on the machine before it leaves, so a store only ever holds unreadable packs. The interface is a local web page with a sidebar (Overview, Records, Sessions, Projects, Machines, Storage & sync, …); its visual language is the existing Quipu design.


The owner's requirement: an S3-compatible bucket is connected from the interface, comfortably, with a good-looking instruction beside the form — not by editing a config file. The program side is built (the bucket, its check, and the requests of the page: UI.md C.8); the screen is being built from the design made from this brief.

## 1. Where it lives

The *Storage & sync* screen. Two states of the screen:

- **No store.** One sentence on what a store is for ("your other machines read and write the same memory through it; everything is sealed on this machine before it leaves"), and three cards: **Bucket** (recommended: nothing to keep running), **Folder** (a path both machines see), **Quipu server** (drawn, marked "later"). Choosing *Bucket* opens the flow in section 2.
- **A store is connected.** The card in section 5.

A *work* space shows the same screen with one extra line under the title: the store of a work space must be a work store; the page cannot check that, so it says it.

## 2. The flow: four steps, one page

A two-column layout: the form on the left, the instruction on the right, and the instruction follows the step and the provider. On a narrow window the instruction folds under each step as "How do I get this?".

1. **Provider.** A row of choices: Cloudflare R2 · Backblaze B2 · Amazon S3 · Other (MinIO, Wasabi, any S3-compatible). The choice changes only the instruction, the placeholder texts and which fields are shown; the result is the same four values.
2. **Bucket.** Fields in section 3. Each field has its own line of help and its own error; a pasted value is trimmed and checked for shape as it is typed (an endpoint must be `https://…`, a bucket name has no slash or space).
3. **Check.** One button, *Check the bucket*. A checklist appears and each line resolves in turn (a reusable checklist component: a line is waiting, running, passed or failed, and a failed line opens to show details):
   - the address answers
   - the keys are accepted
   - can write an object · can read it back · can list · can delete it
   - the bucket is empty, or holds this space already ("found 2 machines, 418 packs"), or holds **another** space or foreign files
   A failed line shows what the bucket answered in plain words and the usual cause ("403 on write: the key is read-only — make one with read and write for this bucket"). *Connect* is disabled until every line is green. A bucket holding foreign files can still be connected after an explicit tick: Quipu keeps to its own prefix.
4. **Connect.** Says what happens next: how many packs will be uploaded and about how large; that the page can be closed; then a progress line, then the connected card (section 5) and one action: **Add your other machine** (the pairing flow: the first machine shows a one-time pairing string, the second pastes it — and the string now also carries the bucket's address and keys, so the second machine types nothing).

Moving from a folder to a bucket is the same flow with one more line in step 4: "what is in the folder is uploaded again to the bucket; the folder is left as it is".

## 3. Fields

| Field | Shown for | Notes |
|---|---|---|
| Endpoint | R2, B2, Other | R2: built from an *Account ID* field instead (`https://<account id>.r2.cloudflarestorage.com`), shown read-only under it. Amazon: built from the region. |
| Region | Amazon, B2, Other | R2 has none to choose (`auto`); hidden. |
| Bucket name | all | |
| Prefix | all, under "More" | Empty by default. For a bucket shared with other things. |
| Access key ID | all | Plain text field. |
| Secret access key | all | Masked, with a show toggle; paste works; never filled back in. |

## 4. The instruction panel

This is the part that must be good, not an afterthought. For each provider, numbered steps, each one short sentence with the provider's own names for buttons and fields in bold, and a small schematic drawing of where that control is (drawn by us, not a screenshot: screenshots go stale and are the provider's). Each value the provider shows is tied to the field it goes into: hovering or focusing a field highlights the step that produces it, and the other way round.

Content per provider (the wording of the provider's own pages is to be checked against those pages when this is built, and dated in the panel — "checked 2026-12"):

- **Cloudflare R2:** create a bucket → copy the *Account ID* → create an API token with *Object Read & Write* limited to this one bucket → it shows an *Access Key ID* and a *Secret Access Key* once.
- **Backblaze B2:** create a private bucket → note its *Endpoint* → create an application key limited to this bucket with read and write → *keyID* is the access key ID, *applicationKey* is the secret.
- **Amazon S3:** create a bucket, public access blocked → create a user with a policy for this bucket only (the policy text is given in the panel with a copy button, bucket name filled in from the form) → create an access key for it.
- **Other:** what is needed, in general words, and the same policy text.

Above the steps, always: **what this costs** in one line (a year of one person's memory is tens of megabytes — inside every listed provider's free allowance; state it as an estimate from this space's real size, which the program reports), and **what the provider can see**: object names like `<space id>/<machine>/<number>.pack`, sizes and times — never text. And one fixed advice line: make a key for this bucket only, not an account-wide one.

## 5. The connected card

Provider and bucket name, endpoint, prefix; the access key ID with all but its last four characters hidden; the secret is never shown. Used size and object count; last cycle (when, what was sent and received); the last error in plain words with *Try again*. Actions: *Check again* (the checklist of section 2, step 3), *Replace keys* (the two key fields only, checked before they replace the old ones), *Disconnect* (says: nothing is deleted in the bucket or here; machines stop exchanging; the pairing strings given out stop working for new machines).

## 6. States to draw

Empty (no store) · form untouched · field errors · checking (lines resolving) · check failed at each of the four kinds of line · bucket holds another space · first upload running · connected and healthy · connected with an error (keys revoked, bucket gone, no network — three different messages) · replacing keys · narrow window.

## 7. What this asks of the program (for the build, not the design)

- The interface server is read-only today apart from one request. This adds the first requests that change the machine: check a bucket, connect, replace keys, disconnect. They need a guard the read requests do not — a token in the request body tied to the page's session, so that another site cannot make the browser send them.
- The secret goes from the form to the program once and is written to an owner-only file beside `sync.key` (the owner's decision for the space key, DESIGN.md §7.3, applied here too; it replaces the "OS key store" line in UI.md B.1); no request ever returns it.
- The check and the upload run through the system `curl`, keys passed on its standard input, never on its command line.
- If the interface is ever served from a server and not from this machine (UI.md B.5), these requests need that server's own decisions first; until then they exist only on `127.0.0.1`.
