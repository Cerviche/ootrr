# Reporting progress to a race lobby

A race lobby shows each racer's progress next to the others. A tracker that
already knows a player's progress can report it, so the player doesn't have to
count by hand. All a tracker needs is one HTTP request whenever the numbers change.

## What the player gives the tracker

In the lobby, each racer has a **tracker link** under *Your progress*. It looks
like this:

```
https://ootrr-race.example.workers.dev/api/lobbies/K7MPQ/progress#Zq3x...Hk
```

- Everything before `#` is the address to POST to. It already contains the
  relay (official or self-hosted) and the lobby code, so treat it as one opaque
  URL.
- Everything after `#` is the player's **feed key**. Send it as a bearer token.
  It only lets you report progress for that one player in that one lobby. It
  can't read anything or act as the player. Still, don't show it on stream.

A tracker only needs a text box ("Race lobby link") and a way to stop reporting.

## The request

```
POST <address>
Authorization: Bearer <feed key>
Content-Type: application/json

{
  "checks":  { "done": 123, "total": 412 },
  "items":   { "done": 31,  "total": 58 },
  "rewards": { "done": 4,   "total": 9 },
  "hash":    "70dd198fb10fa8a21bfef86cd3090f69eae732379c95ae11036d725e0316866c"
}
```

- Every field is optional. Leave out anything you don't track. Fields you send
  replace the earlier value, and fields you leave out stay as they were.
- `done` and `total` are whole numbers from 0 to 9999. `total` is optional
  (without it the lobby shows only the count). A plain number (`"checks": 123`)
  also works.
- What the categories mean:
  - `checks`: locations the player has checked.
  - `items`: progression items found. Use your tracker's own definition, but
    keep it the same during a race.
  - `rewards`: Spiritual Stones and Medallions (total 9).
- `hash`: the hash of the seed the player loaded, as 64 hex characters. In a
  race file (`"format": "ootrr-race"`) it is the `hash` field. For an ordinary
  seed file it is the same checksum the app prints as the seed hash. When the
  host uploaded the seed to the lobby, a racer whose hash differs is marked
  "different seed". Without a seed file, the lobby compares racers with each
  other. The hash reveals nothing about where items are.

Answers:

| Status | Meaning |
|---|---|
| 204 | Taken. |
| 400 | The body wasn't small valid JSON (8 KB max). |
| 403 | Unknown feed key: the player left or was removed. Stop sending and tell the player. |
| 404 | No such lobby (lobbies are deleted after two idle hours). Stop sending. |
| 429 | Too fast. Send at most one report every 200 ms. |

CORS is open (`Access-Control-Allow-Origin: *`), so a tracker page on any site
can call it with `fetch`.

## When to send

- When a number changes. If several change together, send one report.
- Optionally again every minute or so while the race is on. The lobby shows a
  "tracker" tag next to a racer whose tracker reported in the last two minutes.
- Don't send on a timer when nothing changed. Lobbies run on a free tier.

## What others see

The lobby host chooses which categories are shared (checks, items, rewards).
A category the host doesn't share is never sent to other players, so a tracker
can always report everything it has. Each viewer can also hide progress on
their own screen. Finish times always show.

## A minimal example

```js
function parseLobbyLink(link) {
  const [address, key] = link.trim().split("#");
  if (!address || !key) throw new Error("That isn't a lobby tracker link.");
  return { address, key };
}

async function report(lobby, progress) {
  const r = await fetch(lobby.address, {
    method: "POST",
    headers: { Authorization: `Bearer ${lobby.key}`, "Content-Type": "application/json" },
    body: JSON.stringify(progress),
  });
  if (r.status === 403 || r.status === 404) throw new Error("The lobby no longer takes reports from this link.");
}
```

## Later

- Reading the lobby (other racers' progress, the race clock) inside the
  tracker, for a broadcast view that shows the whole race.
- Finishing from the tracker (for example when Ganon falls), instead of the
  racer pressing *Done!*.
