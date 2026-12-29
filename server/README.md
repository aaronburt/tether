# Tether relay

Passes encrypted frames between a phone and a desktop. It cannot read them and
keeps none of them.

## Install

You need Docker with Compose, a domain name and a reverse proxy that handles
HTTPS, such as Caddy or Traefik. No proxy is included.

```
git clone https://github.com/aaronburt/tether
cd tether/server
echo "TETHER_PUBLIC_URL=wss://relay.example.com" > .env
docker compose up -d
docker compose exec relay tether-relay setup
```

The last command prints the setup string to paste into the desktop app. Treat it
like a password: anyone who has it can register channels on your relay.

The relay listens on `127.0.0.1:8080`, so the proxy must run on the same machine.

## Managing devices in a browser

Add a password of at least 16 characters to `server/.env`, then run
`docker compose up -d`:

```
TETHER_ADMIN_PASSWORD=a-long-random-password-from-your-password-manager
```

Open `https://relay.example.com/admin`. The page shows the setup string for a
new device and lets you rename or remove paired ones. Only use it over HTTPS.
Existing installs need the new `compose.yaml`, so run `git pull` first.

## Reverse proxy

The proxy must pass WebSocket upgrades and allow connections to stay open for a
long time. The relay pings every 20 seconds, so keep idle timeouts above that.

With Caddy this is enough:

```
relay.example.com {
    reverse_proxy 127.0.0.1:8080
}
```

`https://relay.example.com/health` answers `ok` when everything is connected.

## Settings

Put these in `server/.env`.

| Name | Meaning |
| --- | --- |
| `TETHER_PUBLIC_URL` | Address your devices use. Required. |
| `TETHER_PORT` | Port on this machine. Default 8080. |
| `TETHER_ADMIN_PASSWORD` | Turns on the page at `/admin`. At least 16 characters. |
| `TETHER_RELAY_KEY` | Your own relay key: 32 random bytes in unpadded base64url. Left empty, the relay makes one on first start and keeps it in the `data` volume. |

## Update

```
docker compose pull
docker compose up -d
```

Each relay release publishes `ghcr.io/aaronburt/tether-relay:latest` and a
numbered tag such as `:0.3`.

## Limits

256 connections, 1000 channels, one phone and one desktop per channel, 65,535
bytes per frame, and 100 frames a second per connection after a burst of 500.
