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
echo "TETHER_ADMIN_PASSWORD=a-long-random-password-from-your-password-manager" >> .env
docker compose up -d
```

Use your own password of at least 16 characters.

The relay listens on `127.0.0.1:8080`, so the proxy must run on the same machine.

## Adding and removing devices

Open `https://relay.example.com/admin` and sign in with the password. Name a new
PC or Home Assistant and choose **Create setup key**, then paste the key into
that device. A key works once, for one device, and is shown only when you create
it. The same page renames and removes devices. It cannot see what they send.
Only use it over HTTPS.

This page is the only way to add a device. Without `TETHER_ADMIN_PASSWORD`,
paired devices keep working and nothing new can be added.

Upgrading from a relay that printed a setup string: run `git pull` for the new
`compose.yaml`, set the password, then update the relay and your apps. Paired
devices stay paired. An app that has not been updated cannot unpair itself, so
remove it on this page.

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
| `TETHER_ADMIN_PASSWORD` | Password for `/admin`, needed to add devices. At least 16 characters. |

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
