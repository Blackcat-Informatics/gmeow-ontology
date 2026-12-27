<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Accounts — online accounts, centralized and decentralized, as peers

> **Slice:** `https://blackcatinformatics.ca/gmeow/slices/accounts` · **tier: core**
> The FOAF `OnlineAccount` superset plus the decentralized-identity layer: handles,
> Nostr keys, ActivityPub actors, and domain-verified identifiers.

FOAF gave the web `foaf:OnlineAccount` and then the web moved on: today an agent's online
presence spans platform accounts (a code forge, a social service) *and* decentralized
identities (a Nostr keypair, a federated ActivityPub actor) that have no "service provider"
in the FOAF sense. GMEOW models both in one class, as **co-equal accounts** (Principle 9's
co-equality stance applied to digital presence): a self-sovereign key-based identity is not
an exotic footnote to a platform handle, and a platform handle is not less real for being
custodial. There is no primary-account slot, for the same reason names has no primary name
— an agent holds many accounts via `holdsAccount`, and selection is the consumer's
frame, never the graph's hierarchy.

An account is an `InformationObject`, not the agent: the **account ≠ agent** distinction is
load-bearing exactly the way appellation ≠ person is in names. Accounts are *claimed* by
agents, get suspended, abandoned, and reused — facts about the account, not the person.
A defunct account is suppressed or time-scoped, never deleted (Principle 10): account
history is provenance for everything the mail corpus and the memory products ingest. The
slice is deliberately slim (Principle 16's small-core discipline) with named consumers —
the mail corpus, email delivery, and finance (Principle 15).

## The core pair

### gmeow:OnlineAccount

An account an agent holds with an online service — a social profile, a code-forge account,
or a decentralized identity. An `InformationObject` under `kernel`, so it bears the shared
machinery: external identifiers, `wasAttributedTo` provenance, and statement-level clocks
(`validFrom`/`validUntil`) for the holding period — flat-first, like the contacts slice's
tenures.

### gmeow:holdsAccount

Agent → account. Non-functional in both directions by design: an agent holds many accounts,
and (honestly modelled) a shared or transferred account relates to more than one agent over
time — disambiguate with the statement clocks. No inference runs from an account's display
name back to the agent's identity facets: handles are *address*, not identity (the
seven-axis matrix's address ≠ identity tenet, applied to the digital realm).

## Identifiers on the account

### gmeow:accountName

The handle or user name identifying the account *on its service* — a service-scoped string,
meaningful only paired with the service, and never a name of the *person* (a person's names
are co-equal `gmeow:PersonName`s in the names slice; an account handle never outranks or
implies them).

### gmeow:nostrPubkey

The Nostr public key (npub / hex) identifying a key-based, self-sovereign account. The key
*is* the account's identity on the protocol — no provider exists to ask — which is exactly
why decentralized accounts needed first-class modelling rather than a stretched FOAF
`accountServiceHomepage`.

### gmeow:activityPubActor

The ActivityPub actor IRI of a federated-social account — a dereferenceable identity in
fediverse space. Carried as `xsd:anyURI` data, not conflated with the account's own GMEOW
IRI: the actor IRI is what the *protocol* calls the account, an alignment in the same
spirit as language's registry codes — never identity within the graph.

### gmeow:nip05

A Nostr NIP-05 identifier (`user@domain`) verifying a Nostr account against a DNS domain —
the protocol's own claim-verification bridge. Recording it lets the trust module (keys,
certifications, owner-trust live there, not here) weigh a domain-backed account above an
unverified key without this slice ever ranking accounts itself.

```turtle
ex:kit a gmeow:Person ;
    gmeow:holdsAccount ex:forgeAcct , ex:nostrAcct .   # co-equal

ex:forgeAcct a gmeow:OnlineAccount ;
    gmeow:accountName "kit-dev" .

ex:nostrAcct a gmeow:OnlineAccount ;
    gmeow:nostrPubkey "npub1examplekey…" ;
    gmeow:nip05 "kit@example.ca" .
```

## Seams, solver, and alignment

The contacts slice joins in through `gmeow:deliversToAccount` (an email *address* delivers
to an *account* — the seam the mail corpus walks from address book to mailbox), and finance
reaches accounts for service relationships. Key verification — checking a NIP-05 document,
resolving an ActivityPub actor, proving control of a key — is solver-layer work
(Principle 12): the graph records the identifiers and the trust module records the
attestations; nothing here computes or asserts verification outcomes. Alignment is by
reference (Principle 5): `OnlineAccount`/`holdsAccount`/`accountName` map to FOAF's
`OnlineAccount`/`account`/`accountName`, with the decentralized-identity properties as
GMEOW's canonical superset — FOAF-bound projections drop them as documented lossy drops
(Principle 4).
`accountServiceEndpoint` is a close match to the `serviceEndpoint` of
[DID Core services](https://www.w3.org/TR/did-core/#services)<!-- cite:accounts-docs-did-core-services -->.
`accountDid` has no mapping: DID Core uses the DID as the subject of a document and defines no
property that carries it. `accountName` is a related match to
[DID Core `alsoKnownAs`](https://www.w3.org/TR/did-core/#also-known-as)<!-- cite:accounts-docs-did-core-also-known-as -->,
which DID Core takes from the ActivityStreams namespace. The two overlap for AT Protocol handles only. A DID document may
list a current handle there as an `at://` URI; it may list none, when the account has no valid
handle, or several, of which a client uses the first that is syntactically valid. A former
handle need not be listed, and an account name on another service need not be a DID alias.

## Dependencies

Depends on `logic` and `kernel` — accounts sit near the bottom of the core stack so that contacts
(`deliversToAccount`), the email extension, finance, and organization can all build on them
without cycles. Consumers: the mail corpus, email delivery, finance, and organization's
`acceptsPaymentMethod` (Principle 15, named in the manifest).

## Online-presence history

### gmeow:OnlineService · gmeow:accountService · gmeow:accountServiceHomepage · gmeow:serviceShutdownDate · gmeow:serviceStatus

The **service** an account is held with is a first-class `gmeow:OnlineService`
(`gmeow:accountService`, functional). Its liveness rides the flat
`gmeow:serviceStatus` (live / shut-down) and `gmeow:serviceShutdownDate` — so a
historical service (Yahoo 360, shut 2009-07-13) stays first-class with its shutdown
recorded (→ `schema:dissolutionDate`). `gmeow:accountServiceHomepage` is FOAF's
`accountServiceHomepage` idiom.

### gmeow:AccountStatus · gmeow:accountStatus

The holder's usage status of an account — an **open value vocabulary** (active /
dormant / historical). A retired account is `accountStatusHistorical` with
`validUntil` in the past, retained for the record (P10), never deleted.

## Account identity over time

### gmeow:accountDid · gmeow:accountServiceEndpoint

The DID names the account and survives every change below it. A **DID-preserving
migration keeps the same account**: the hosting change adds one
`gmeow:accountServiceEndpoint` statement and ends the earlier one, while the functional
`gmeow:accountService` keeps naming the network. `accountServiceEndpoint` is deliberately
not functional, because successive endpoints of one account coexist.

The handle (`gmeow:accountName`), the hosting endpoint, the repository signing key
(`gmeow:boundToKey`, with `gmeow:keyPurpose` on the key) and each controlling agent
(`gmeow:holdsAccount`) change on their own timelines. Each is a separate claim scoped by
`gmeow:validFrom` and `gmeow:validUntil` on its statement or on its reifier. A controller
is a separate agent from the account, and a custodian and an original holder can overlap.
Rotated keys stay on record; a key is current only while its binding period contains the
instant of interest. A signature made with a key after its binding ended is *stale* and
has no supporting binding at the time it was made.

```turtle
ex:acctA gmeow:accountDid "did:plc:examplealpha000000000001" .
ex:handleA1 rdf:reifies <<( ex:acctA gmeow:accountName "alice.example.test" )>> ;
    gmeow:validFrom "2026-01-01T00:00:00Z"^^xsd:dateTime ;
    gmeow:validUntil "2026-04-01T00:00:00Z"^^xsd:dateTime .
```

A handle that moves to another account is a new claim on that account; it carries no
earlier post, grant or external identity association (OIDC subject, WebID, wallet
presenter) from the previous holder. Each such binding keeps its own evidence, and equal
handles or display names never entail `owl:sameAs`.

A resolver's reciprocal check of a handle is a `gmeow:HandleResolution` in the
observations slice. It keeps the resolver (`gmeow:vantage`), the reified handle claim
(`gmeow:observedFeature`), the observation time (`gmeow:observedAt`), the documents read
(`gmeow:resolvedDocument`, each with `gmeow:versionLabel` and `gmeow:contentDigest`) and
one `gmeow:HandleCheckOutcome`: reciprocal, resolves-only, document-lists-only or
unreachable. A one-sided result is not a confirmation, and an unreachable resolver is not
evidence either way.

A verified repository signature supports a statement about the signed bytes only. It
does not show that an individual authored or endorsed the signed text, and it grants
nothing: the relying policy checks the binding that applied at signing time. The worked
example is `examples/atproto-identity.ttl`; its competency questions give the current and
the historical answers for the handle, endpoint, key and signer.

## Payment method vocabulary

### gmeow:PaymentMethod

The method or instrument used to make a payment — an **open value vocabulary**
(cash, cheque, credit card, bank transfer, cryptocurrency), a VALUE never a
subclass (Principle 9). Domain-general enough that both `finance` (`Payment` ⊑
`FinancialTransaction`, via `gmeow:paymentMethod`) and `organization`
(`gmeow:acceptsPaymentMethod`, a business's accepted methods) reuse the same
individuals rather than each minting its own; `accounts` is its core home
because it is a payment-instrument identity fact independent of any one
transaction or organization.
