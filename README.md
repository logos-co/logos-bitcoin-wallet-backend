# logos-bitcoin-wallet-backend

`bitcoin_wallet_backend`: the coordinator between the Bitcoin wallet surfaces (the app, the
CLI, any module that asks for a payment) and `bitcoin_wallet_core_module`. It keeps the
custodian role, a registry of wallets opened before, and every send from request to
settlement, and it relays the source settings of `bitcoin_node_module`. It holds no wallet
key material and takes no password: the person opens a wallet in the keys app and approves a
send in the signer app. Of `signer_manager_module` it asks only its own keys for its files
([Wallet data](#wallet-data)), and it never calls `keystore_module`; the wallet core is the
requester and keeps the receipts, and this module sees only handles.

## Roles

One role, the custodian set, defaults to the Bitcoin wallet app's backend, the core module
`bitcoin_wallet_ui_backend`; the app's view is refused like any other caller. There is no approver
role.

| Who | Methods |
|---|---|
| custodian | `configure`, `set_active_network`, `open_wallet`, `close_wallet`, `descriptors`, `set_birthday`, `set_gap_limit`, `receive_addresses`, `set_address_label`, `set_sources`, `set_source`, `set_proxy`, `set_tor_use`, `set_local_sends`, `set_own_peers`, `peer_list`, `clear_suspect`, `rebroadcast`, `abandon_send` |
| any named module | `request_send`, `request_fee_bump`, and `cancel_send` for its own request |
| anyone | every read: `caller_identity`, `list_networks`, `list_wallets`, `job_status`, `wallet_status`, `balances`, `history`, `receive_address`, `current_address`, `fee_rates`, `address_valid`, `format_btc`, `parse_btc`, `sources`, `source_health`, `probe`, `exposure`, `send_status`, `list_sends` |

`configure({ custodians })` replaces the set. It is total (`{}` leaves nobody), refuses
unknown keys, and is saved to `roles.json` in the instance's persistence directory. Only a
custodian may call it, and `logosctl` is the host anchor, never a custodian. To enrol the
headless CLI, write the file named by `caller_identity`'s `rolesFile`, then run
`logosctl module reload bitcoin_wallet_backend`:

```json
{"custodians": ["bitcoin_wallet_ui_backend", "bitcoin_wallet_cli"]}
```

A refused call answers exactly `{"ok":false,"error":"not authorized"}`.

`bitcoin_wallet_ui`, the app's view, is never a custodian: `configure` refuses a document naming
it, and a `roles.json` naming it is read without it.

### The app is refused after upgrading from 0.2.0

The app answers `not authorized` when it opens a wallet, switches networks or changes the
sources, and the log at load says:

```
bitcoin_wallet_backend: <dir>/roles.json: bitcoin_wallet_ui is the Bitcoin wallet app's view and holds no role: …
```

Up to 0.2.0 the app's backend ran in ui-host as `bitcoin_wallet_ui`, and 0.2.0's enrolment wrote
that name to `roles.json`. It now runs as the core module `bitcoin_wallet_ui_backend`, and the old
name is not read as the new one. Only a device whose `roles.json` was written, to enrol the CLI
for one, has this; with no file the app's backend is the custodian. In `roles.json`, at
`caller_identity`'s `rolesFile`, replace `bitcoin_wallet_ui` with `bitcoin_wallet_ui_backend`,
then run `logosctl module reload bitcoin_wallet_backend`. Deleting the file instead leaves the app
the only custodian.

## Opening a wallet

`open_wallet({ network?, group?, family?, birthday?, label?, gapLimit? })` runs on the active network.
A `group` reopens a wallet; a `family` (`bitcoin` for native segwit, `bitcoin_taproot`) lets
the person pick, create or restore one. It answers `{ ok, jobId }`. While the person decides,
`wallet_status` carries the core's `openHandle`, which the app passes to the
`keystore.accounts.open` intent. Once open, the wallet is recorded in the registry with its
group, its `seed` (the signer manager's wallet, from the core's open result), family, network,
label, birthday and gap limit, and nothing secret. `wallet_status` passes the core's `seed` on.

`list_wallets` answers `{ ok, active, wallets, locked }`: the wallets opened before whose seed is
unlocked in the Signer app, newest first, each with its `seed`, and `locked`, the core's count of
the active network's seeds whose wallets it can't list (0 when the core doesn't answer). Wallets
the core lists that the registry never saw are added to it.

`set_birthday({ date: "YYYY-MM-DD" } | { height })` gives the open wallet a birthday later, for a
restore that had none: `{ ok, jobId }`, and the job's result is `{ birthday: { height, source },
rescanFrom }`. The core refuses a birthday after the wallet's first transaction, or a day still to
come, and its code stays on the job. The registry keeps the new birthday. While the rescan runs,
`wallet_status.rescanFrom` holds the height; `syncPercent` then counts Kyoto's share done from
there, and is absent under a history server's full scan, which reports no height.

The gap limit is how many unused addresses the core watches past the last used one, per
keychain: 20 to 1000. `open_wallet`'s `gapLimit` sets it; left out, the core keeps the wallet's
stored one, or 20. `set_gap_limit({ gapLimit })` changes it for the open wallet, as a wallet
setting rather than a source one, so an open wallet doesn't stop it: `{ ok, jobId }`, and the
job's result is `{ gapLimit, rescanFrom }`; a raise scans again from the birthday. A value out of
range is refused here with `code: "invalid"`, a closed wallet with `no_wallet`, and the core's
own codes (`invalid`, `busy`) pass through. `wallet_status.gapLimit` is the core's, and the
registry follows it. Coins found past the limit stay spendable but are listed apart:
`balances.beyondGap { count, sat, confirmedSat }` with `beyondGapBtc` and `beyondGapConfirmedBtc`
(all of them, and the confirmed part), left out of `confirmed`, `waiting`, `pending` and `sent`,
and `beyondGap` on every history row, true when the wallet's part is only through such
addresses. A send that spends them carries the core's `beyond_gap_inputs` warning in its summary.

From the moment an open starts until the wallet closes, the backend tells the node module
(`set_wallet_open`), which then refuses source changes on that network. It checks the node
module every 9 s and says so again after a restart. `set_sources`, `set_source`, `set_proxy`
and `set_tor_use` are refused here too while a wallet is open. `clear_suspect` is not: the core
marks a source suspect while it syncs, so the mark is cleared in the node module and, with a
wallet open, in the core.

## Sends

1. Any named module calls `request_send({ recipients: [{ address, amountSat | amountBtc }],
   feeRate? | target?, sendMax?, smallChangeToFee? })`, or `request_fee_bump({ txid, feeRate })`
   to replace an unconfirmed send with RBF. It gets a `requestId`. One send is open per wallet.
   With `smallChangeToFee`, change too small to spend at the rate goes to the fee; the summary's
   `warnings` carry the core's `change_to_fee` or `change_too_small` as given.
2. `preparing`: the core builds an unsigned PSBT and locks its inputs, and the backend asks it
   to sign and broadcast.
3. `awaiting_approval`: `send_status` carries the core's `approvalHandle` (`smh_…`), which the
   app passes to the `evm.signing.approve` intent, and the summary the app shows: recipients,
   change, fee, total and warnings.
4. `committing`: approved; the core collects the signed PSBT, checks it is the transaction it
   built, and broadcasts it.
5. `sent`, or `failed`, `cancelled` or `unknown`. These four are final.

- An offer nobody acknowledges within 60 s expires in the keystore. The send fails with a
  reason that says so and its inputs are unlocked; the app must request it again. Once the
  signer shows it, the person has no timeout.
- If an input leaves the wallet's confirmed coins while the send waits, the backend withdraws
  it and fails it.
- `unknown` means the transaction may have left. `send_status` offers `rebroadcast`,
  `request_fee_bump` and `abandon_send`; never a new send from other coins while it could still
  confirm. A rebroadcast the network has seen moves it to `sent`, and so does the core's history
  showing the transaction confirmed on the authority's chain, abandoned or not. `abandon_send({ txid })`
  (custodian, `unknown` only) has the core free its coins and marks the send `abandoned`: if the
  original still confirms, a later send from those coins fails, or replaces it if it confirms first.
- A failed or cancelled send carries `errorCode`: the core's `rejected`, `expired`, `cancelled`,
  `insufficient_funds`, `dust`, `no_route`, `not_sent`, `busy`, `refused`, `no_wallet`, `signer_unavailable`,
  `invalid` or `failed`, or the backend's `coins_changed`, `core_lost` or `backend_restarted`. A
  core that sends no code is read by its error text. `dust` is an amount below the recipient's
  dust limit, which `address_valid` gives as `dustSat`.
- Sends are kept per seed in `sends.sealed.json` ([Wallet data](#wallet-data)), which holds no
  receipt, key or password. After a restart, once its seed's sends open, an open send is
  reconciled with the core: a preview still awaiting approval is followed, one built
  but never signed is signed, and one the core no longer has is settled from the wallet's history.
  The core's own send record comes first, as its answer would have: a row's `broadcast` `seen` or
  `requested` is `sent`, with `broadcast` and `via` filled in, at once (Kyoto reports no mempool to
  wait for); `unknown` stays `unknown`, with its offer. A core whose rows name no outcome is
  believed on `sendState` `sent` or `replaced`. Then a block or a source vouching for it is `sent`;
  a core without send records waits 30 s for a source, then `unknown`; one seen broadcasting that
  the history lacks is `unknown`; otherwise `failed` with `backend_restarted`.
- An `unknown` send, or one a restart settled, moves to `sent` once the history shows it confirmed
  on the authority's chain. The record or a source does that too, unless the core said `unknown`
  or the send was abandoned.
- `cancel_send` (the requester or a custodian) withdraws the approval request and unlocks the
  inputs. It is refused once the transaction is going out, and `close_wallet` withdraws open
  sends first.

## Wallet data

Each wallet, a seed, is unlocked once per session in the Signer app. The registry and the sends
are kept per seed, each seed's document sealed under this module's own key for it from the signer
manager (`data_key({ seed, scope })` of [logos.wallets/1](https://github.com/logos-co/logos-signer-interface/blob/main/docs/wallets.md),
scopes `wallets` and `sends`), in `wallets.sealed.json` and `sends.sealed.json` at 0600. The
files name only the seeds: group ids, labels, addresses, amounts and txids are inside the boxes.

- The keys are asked from a thread of this module's own, never while answering a call: at load,
  on the manager's `wallets_changed`, and after each open. A document sealed under an earlier
  generation opens with that generation's key and is sealed again under the current one.
- Only unlocked seeds' wallets and sends are listed and read. A seed's document that has no key
  yet waits in memory and is written once one comes; an open recorded while its seed's list is
  still sealed here is added once it opens. A send of a seed whose sends are still sealed here is
  refused with `code: "locked"`, since one of them could be open.
- On the manager's `wallets_locked` both files lock, after the sends are written, and the keys are
  asked again, so the seeds still unlocked open again. A locked seed's sends are not read or
  written: its settled ones leave memory at once; one waiting for approval is withdrawn as
  `close_wallet` withdraws it (`no_wallet`), and the core closes its wallet; one going out keeps
  going until it settles, then leaves memory. What happened to those meanwhile isn't written, so
  once the seed unlocks their stored copies are reconciled with the core, as after a restart.
- `wallets_changed(locked)` is the core's event relayed, and is also emitted when this module's own
  documents open or lock: `list_wallets` shows other wallets. `locked` is `list_wallets`' count.
- Request ids start above the clock, in thousandths of a second, at each load, so a new send never
  takes the id of a locked seed's send.
- The plain `wallets.json` and `sends.json` of earlier versions are removed unread: no migration.
  A sealed file that doesn't read is set aside as `*.unreadable`.

## Switching networks

`set_active_network` refuses while a wallet is open (`code: "wallet_open"`), a send is open
(`send_open`) or a wallet is opening (`busy`). While a close settles it queues the switch:
`{ ok, active, pending }`, also shown by `list_networks`. The switch applies once the close has
settled, and until then `open_wallet` answers `code: "busy"`, so an open never uses the old
network.

## Sources

`set_proxy` takes `tor`, the Tor that comes with Logos and the node module's default, or a
`socks5h://host:port` Tor of the person's own; `source_health` passes the node module's `tor`
through (the built-in Tor's `{ state, progress, detail, socks, answered }`, null for one's own
and in `none`). `set_tor_use(mode)` relays what Tor carries on the active network: `all`,
`identifying` (Kyoto's headers and filters direct, matched blocks and sends over Tor) or `none`;
it answers `{ ok, network, torUse, torUseChosen }`, and `sources` and `source_health` carry both
for that network, so the app asks once per network, before an account there, while
`torUseChosen` is false.
`set_local_sends(via)` relays where the active network's payments go with your own node:
`servers` (public Electrum servers over Tor) or `node`; it answers `{ ok, network, localSends,
localSendsChosen, localSendsRecommended, sendServers }`, and `sources` and `source_health` carry
that as `sends` (`localSends` null without your own node).
On a network that lists the node in Logos (a source of kind `local`), `source_health` also
carries `localNode`, the node module's `local_node` reply: `{ ok, network, enabled, available,
status?, error? }`. It is in the call's reply only, not in `source_health_changed` events.
`sources`, `source_health` and `probe({ network?, source })` pass the node module's rows through:
`certSha256`, `certificate { certSha256, subject, issuer, notBefore, notAfter, trusted }`, `encrypted`
and `userAdded`. `set_source` and `set_sources` take `certSha256` to pin a TLS server's certificate,
and null or `""` clears it; like every source change they need the custodian and a closed wallet.
On regtest the wallet core takes its sources from its own `regtest.json`, so pins there are seen
by the node module's probes only. `set_own_peers({ network, peers })` sets Kyoto's own peers, at
most 64 (`[]` returns to the curated list), and `peer_list({ network? })` reads them with the
list; both are custodian only, and the change is refused while a wallet is open.

When the wallet core or the node module stops answering, the reactor asks again after 100 ms,
doubling to 5 s, and stops once unload begins.

## Everything else

Reads pass through with display amounts (`…Btc`, eight decimals) and `syncPercent`, counted
from the wallet's birthday and absent while a height is unknown or the chain's headers are still
coming in. Everything else the core says passes as it is: `lastReorg`, `rescanFrom`,
`birthdaySource`, `node`, `kyoto` and the authority's `kind`, `base`, `asked` (false until the
open's first round of asking the chain's sources ends, or a server's first headers are taken) and
`headers` (`{ have, target }` during a header download, `target` null for Kyoto; null otherwise) in
`wallet_status`, and `headers` in `sync_progress` too; `blockHash`, `sendState`, `confirmedVia` and the `unchecked`
state on history rows; `authority_suspect` and `unchecked_anchor` alerts. `balances` gives
`unchecked` its `uncheckedBtc` twin like every other amount, and `beyondGap` its `beyondGapBtc`. A busy core answers empty
amounts, never zero. `receive_address` is the core's `next_address`: a fresh address, or, once
`unused` unused addresses reach the gap limit, the first of them with `fresh` false.
`current_address` is the first unused one, revealed only when none is: what the app shows when a
wallet opens. `receive_addresses` (custodian: the labels are the person's notes) lists the core's
revealed receive addresses by index, `{ index, address, used, receivedSat, receivedBtc, label }`,
never a change address, with `unused` (the rows not used, as `receive_address` counts them) and the
core's `gapLimit` when its status answers; a busy core answers `{ ok, busy }`.
`set_address_label({ index, label })` (custodian) has the core keep a label for a revealed receive
address in the wallet's encrypted database: trimmed, at most 64 characters, `""` removes it; a
malformed request is refused with code `invalid`, and the core's own refusals pass through, such as
`no receive address #N yet`. `fee_rates` is an estimate (`estimated`, with the `sources` it came from), or `{ ok:
false, error: "no fee estimate yet" }`, never the floor in its place. Signet, which runs without a
fee server, is the exception: there the core answers the relay floor, as `basis: floor`. `format_btc` and `parse_btc` are exact; more than eight decimals is
refused. Long operations answer a backend job id (`job_status`); the core's receipts never
leave this module. Events: `wallet_state_changed`, `sync_progress`, `balance_changed`,
`send_status_changed`, `job_finished`, `source_alert`, `wallets_changed`.

Networks: `mainnet`, `testnet4`, `signet`, and `regtest` when the persistence directory holds
`regtest.json`; the wallet core and the node module need the same file in theirs. Persists
`roles.json`, `settings.json` (the active network), `wallets.sealed.json` and `sends.sealed.json`.

## Contracts

The wallet core's and the node module's contracts are committed under `contracts/` and named
by `dependency_overrides` in `metadata.json`, so the module builds without their sources.
Regenerate them from each module's `glue.rs` with `logos-lidl-gen --from-rust` when either
changes. Both are generated from the glue of logos-co/logos-bitcoin-node-module#5 and
logos-co/logos-bitcoin-wallet-core-module#26. The signer manager is reached through
`wallets.lidl` of logos-signer-interface, the `logos-signer-interface` flake input, named by
`interface_dependencies` and bound to `signer_manager_module` at runtime.

```bash
cd rust-lib && cargo test --no-default-features
nix build .#lgx
```
