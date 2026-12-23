# Set it up with an AI agent

If you use an AI coding agent that can run commands on your server (e.g. Claude Code), you can let it do the full setup. Start it in the
folder where Gefuel should live and paste this prompt. It asks you for everything that depends on your environment before
changing anything:

> Set up "Gefuel" (a self-hosted fuel log) on this machine with Docker Compose, following the pages Installation, Settings,
> Users-and-Administration, Single-Sign-On and Backups in the folder `docs/wiki` of `https://github.com/madotha/gefuel` (at the tag of the
> latest release) and the comments in its `deploy/compose.yaml` and `deploy/.env.example`. Read them completely and follow them; don't
> invent steps or settings that aren't in them. Use the files of the latest release
> (`https://github.com/madotha/gefuel/releases/latest/download/compose.yaml` and `.../env.example`).
>
> Before you change anything, check the system (operating system, architecture, free disk space, Docker and
> Docker Compose versions, which ports are in use, which containers and reverse proxy already run), then ask me,
> one topic at a time:
>
> 1. The folder for the install, and the public address (domain) users will open, e.g. `https://gefuel.example.com`.
> 2. My reverse proxy (e.g. Caddy, Traefik, nginx, Nginx Proxy Manager): whether it runs on this host, in a
>    container or on another machine. Propose the proxy configuration for Gefuel and how the proxy reaches the app
>    (`GEFUEL_BIND`, `GEFUEL_PORT`, the `web` network, `TRUSTED_PROXIES`), and show me the change before you make it.
> 3. Single sign-on: whether I use an OpenID Connect provider (e.g. Pocket ID, Authelia, Authentik, Keycloak).
>    If yes, tell me how to register Gefuel there (confidential client, redirect URL `PUBLIC_URL` +
>    `/api/v1/auth/oidc/callback`) and let me put the client secret into `.env` myself; and ask whether sign-up
>    through the provider should need an invitation (`OIDC_SIGNUP`).
> 4. Backups: whether to start the nightly backup, where the dumps should go (`BACKUP_PATH`, e.g. a mounted
>    share), and how they get to another machine. Remind me that `secrets/` must be backed up together with the
>    dumps.
>
> Then write `.env` with my answers. Never invent secret values into files: leave `SECRET_KEY` and `DB_PASSWORD`
> unset so Gefuel generates them into `secrets/`, and never print, log or repeat a secret or a password. If the
> folder is a git repository, make sure `.env`, `secrets/`, `postgres/` and `backup/` are ignored and never
> committed. Start Gefuel with `docker compose up -d` (with `--profile backup` if I want backups), and verify it:
> all containers are running and healthy, the public address answers `/api/v1/health` over HTTPS, and the log
> says where `SECRET_KEY` came from. Show me the command that prints the first admin password, but let me run it
> and log in myself. Finish with a short summary: what you set up, where the files are, what to back up, and how
> to update, stop and remove the install.
