# OOTRR race lobbies

A page where racers host or join a lobby, ready up, start on a shared countdown
and see each other's progress during the race. It runs alongside racetime.gg,
which stays the place for official timing, chat and results.

- No accounts. You pick a name, and the browser remembers your place in each
  lobby, so a reload puts you back.
- Lobbies have a 5-character code (letters and digits, without 0/O, 1/I/L).
  Public lobbies are listed. Unlisted ones need the code. Private ones need the
  code and a password.
- The host chooses what racers share: checks, items, dungeon rewards (each on
  or off). A category that is off is never sent to anyone. Each viewer can also
  hide other racers' progress on their own screen. Finish times always show.
- Progress comes from a tracker (see [docs/tracker-protocol.md](docs/tracker-protocol.md))
  or from counters on the page.
- The host can upload the race seed's `Seed.ootrr` (a seed made with "Generate a race
  seed"). It holds the seed text, the settings string (starting items and
  excluded locations included) and the seed's hash, but no item locations, so
  everyone in the lobby can download it. The lobby shows its five title-screen
  icons and the app version that made it. Ordinary seed files, which list every
  item, are refused, and race seeds can't use plando.
- When a tracker reports the seed hash, a racer on a different seed is flagged.

## Layout

- `page/`: the lobby page, static files (no build step). `config.js` holds the
  relay's address.
- `relay/src/lobby.js`: the lobby rules (joining, ready, countdown, finishing,
  what is shared). This is the only place they live.
- `relay/src/directory.js`: lobby codes and the public list.
- `relay/src/routes.js`: the HTTP API.
- `relay/src/worker.js`: the Cloudflare host. One Durable Object per lobby and
  one for the list. Websockets use hibernation, so idle lobbies cost nothing.
- `relay/dev.mjs`: the same relay on your own computer, with no packages.
- `relay/test.mjs`: tests for the lobby rules and the API (`node race/relay/test.mjs`).

## Try it locally

```
node race/relay/dev.mjs
```

Then open http://localhost:8787/race/ in two browser windows (one private, so they
get different names). Add `--lan` to open it to your network, for a LAN race.

## Deploy the relay (Cloudflare, free plan)

1. Create a Cloudflare account. Workers and SQLite-backed Durable Objects are
   on the free plan.
2. Create an API token with the **Edit Cloudflare Workers** template.
3. In the GitHub repository, add the secrets `CLOUDFLARE_API_TOKEN` and
   `CLOUDFLARE_ACCOUNT_ID` (Settings > Secrets and variables > Actions).
4. In the Cloudflare dashboard, open **Workers & Pages** once and pick a
   workers.dev subdomain. Deploys fail until there is one.
5. Push a change under `race/relay/` to `main` or `nightly`, or run the
   **race relay** workflow by hand (Actions > race relay > Run workflow; GitHub
   offers that only once the workflow is on `main`). It tests, then deploys
   with `wrangler deploy`. The log shows the address, like
   `https://ootrr-race.<your-subdomain>.workers.dev`.
6. Add that address as the repository **variable** `RACE_RELAY_URL`. The pages
   workflow writes it into `config.js`, and the page appears at `/race/` (and
   `/nightly/race/`) on the GitHub Pages site.

To deploy by hand instead: `cd race/relay && npx wrangler deploy`.

## Self-hosting

Fork the repository and follow the steps above with your own Cloudflare
account. To point the official page at another relay without building
anything, open it with `?relay=https://your-relay.example`. Invite links keep
that setting.

## Limits

- 64 racers and 200 people per lobby. Messages are 8 KB at most.
- A lobby nobody is connected to is deleted after two hours.
- Private lobby passwords are salted and hashed. After 5 wrong tries from one
  address, joining is locked for a minute.
- Progress is self-reported. Like any community race, this runs on trust.
