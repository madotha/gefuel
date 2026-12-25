# Single sign-on

Gefuel can sign people in through an OpenID Connect provider such as Pocket ID, Authelia, Authentik or Keycloak. Without it, everyone
signs in with a password. Both can be on at the same time.

## Set it up

1. At the provider, register Gefuel as a **confidential client** with the redirect URL

   ```
   https://gefuel.example.com/api/v1/auth/oidc/callback
   ```

   that is your `PUBLIC_URL` followed by `/api/v1/auth/oidc/callback`. Gefuel asks for the scopes `openid profile email` and uses the
   authorization code flow with PKCE (S256).

2. Put what the provider gives you into `.env`:

   ```
   OIDC_ISSUER=https://id.example.com
   OIDC_CLIENT_ID=...
   OIDC_CLIENT_SECRET=...
   OIDC_NAME=Pocket ID
   ```

   The first three go together: with only some of them the app does not start and says which are missing. The issuer must be written
   exactly as the provider names itself, including a slash at the end if it has one.

3. `docker compose up -d`. The sign-in page now has a button for the provider.

The app must be able to reach the provider's address from inside its container. It starts also while the provider is down.

## Who gets an account

- **You already have an account**: sign in with your password and connect the provider under "Settings", "Single sign-on", or in the
  setup wizard. Accounts are never matched by email address.
- **New people** open an [invitation](Users-and-Administration.md#invite-people) and choose the provider there.
- **Everyone the provider knows** gets an account at the first sign-in if you set `OIDC_SIGNUP=open`. The default is `invited`.

The provider only says who someone is. Admin rights and access to vehicles are managed in Gefuel.

## Two-factor sign-in

A sign-in through the provider does not ask for Gefuel's own code: the provider protects it.

## Password form for admins only

An admin can limit the password form under "More", "Administration", "Access", "Sign-in with password": "Admins only". Everyone else then
signs in through the provider, and admins keep their password for the day the provider is down. Gefuel says how many users have not
connected the provider yet before it does that, and at least one admin always needs a password.

To open the password form to everyone again from the host:

```
docker compose exec app /app/gefuel admin enable-password-login
```

An account made through the provider has no password. It can set one under "Settings", "Password".
