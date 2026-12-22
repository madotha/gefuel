# Security and privacy

Requirements from the first line of code.

## Application

- Every endpoint checks who may see which vehicle; deny by default.
- All input is validated; database queries are parameterised.
- No secrets in code or logs.

## Containers

- Read-only filesystem, all capabilities dropped, no-new-privileges, non-root user.

## Cookies and third parties

- Only strictly necessary cookies (the login session).
- No analytics or third-party scripts.

## API tokens

- Scoped (e.g. read-only for dashboards), expiring, stored only as hashes.

## Supply chain

- Dependabot alerts on from the start; GitHub Actions pinned; image rebuilt regularly.

## Privacy

- Only the locations of fuel stops are stored (needed for station prices and fuel-stop habits); no other location data.
- Legal pages (privacy policy, imprint) are required as soon as open sign-up exists.
